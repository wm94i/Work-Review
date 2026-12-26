//! 远程截图补传、自动日报/洞察调度、后台语义增量索引与周期存储清理任务。

use crate::bootstrap::should_run_startup_cleanup;
use crate::{commands, remote_upload, AppState, StorageManager};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use work_review_core::config::{AppConfig, StorageConfig};
use work_review_core::database::Database;
use work_review_core::error::AppError;
/// 根据配置计算每日自动日报与工作洞察触发时刻（自当天 00:00 起的分钟数）。
/// 优先使用 `daily_report_auto_generate_time`，其次取 `effective_work_segments()` 中最晚结束时间。
pub(crate) fn resolve_auto_report_work_end_minutes(config: &AppConfig) -> u32 {
    if let Some(custom) = config.daily_report_auto_generate_time.as_deref() {
        let mut parts = custom.trim().split(':');
        if let (Some(h_str), Some(m_str)) = (parts.next(), parts.next()) {
            if let (Ok(h), Ok(m)) = (h_str.trim().parse::<u32>(), m_str.trim().parse::<u32>()) {
                return h.min(23) * 60 + m.min(59);
            }
        }
    }

    let segments = config.effective_work_segments();
    segments
        .iter()
        .map(|seg| u32::from(seg.end_hour.min(23)) * 60 + u32::from(seg.end_minute.min(59)))
        .max()
        .unwrap_or_else(|| {
            u32::from(config.work_end_hour.min(23)) * 60 + u32::from(config.work_end_minute.min(59))
        })
}

// 解析旧 Windows 分隔符后再检查实际文件，避免误清有效引用。
fn prepare_backfill_screenshot(
    database: &Database,
    data_dir: &Path,
    activity_id: i64,
    relative_path: &str,
) -> Result<Option<(PathBuf, String)>, AppError> {
    let root = data_dir.canonicalize()?;
    match crate::screenshot::checked_screenshot_path(&root, relative_path)
        .and_then(|path| path.canonicalize())
    {
        Ok(path) if path.starts_with(root.join("screenshots")) && path.is_file() => {
            return Ok(Some((path, relative_path.replace('\\', "/"))));
        }
        Err(e)
            if !matches!(
                e.kind(),
                std::io::ErrorKind::InvalidInput | std::io::ErrorKind::NotFound
            ) =>
        {
            return Err(e.into())
        }
        _ => {}
    }
    database.clear_activity_screenshot_path(activity_id)?;
    Ok(None)
}

fn with_backfill_state<T>(
    state: &Arc<Mutex<AppState>>,
    expected_epoch: Option<u64>,
    operation: impl FnOnce(&AppState) -> Result<T, AppError>,
) -> Result<Option<T>, AppError> {
    let Ok(_maintenance_guard) = commands::try_acquire_data_maintenance_lock() else {
        return Ok(None);
    };
    let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
    if expected_epoch.is_some_and(|epoch| epoch != guard.data_epoch) {
        return Ok(None);
    }
    operation(&guard).map(Some)
}

/// 远程存储补传任务：仅重试采集时已有同一目标上传授权的近期截图。
/// 实时上传失败只有一次轻量重试（见 remote_upload），断网/服务不可用超过该窗口的
/// 截图会永久缺失——本任务作为兜底，每 10 分钟补传一批。
pub(crate) async fn remote_upload_backfill_task(state: Arc<Mutex<AppState>>) {
    const INITIAL_DELAY_SECS: u64 = 60;
    const SWEEP_INTERVAL_SECS: u64 = 10 * 60;
    const BACKFILL_WINDOW_SECS: i64 = 72 * 60 * 60;
    const BATCH_LIMIT: u32 = 20;

    tokio::time::sleep(tokio::time::Duration::from_secs(INITIAL_DELAY_SECS)).await;

    loop {
        let state_for_query = state.clone();
        let batch = tokio::task::spawn_blocking(move || {
            with_backfill_state(&state_for_query, None, |guard| {
                let remote_cfg = guard.config.remote_storage.clone();
                let pending =
                    if let Some(scope) = remote_upload::screenshot_upload_scope(&guard.config) {
                        let since = chrono::Local::now().timestamp() - BACKFILL_WINDOW_SECS;
                        guard.database.get_activities_missing_screenshot_url(
                            since,
                            BATCH_LIMIT,
                            &scope,
                        )?
                    } else {
                        Vec::new()
                    };
                Ok((remote_cfg, guard.data_epoch, pending))
            })
        })
        .await;
        let (remote_cfg, data_epoch, pending) = match batch {
            Ok(Ok(Some(batch))) => batch,
            result => {
                match result {
                    Ok(Err(e)) => log::warn!("查询待补传截图失败: {e}"),
                    Err(e) => log::warn!("查询待补传截图任务异常: {e}"),
                    _ => {}
                }
                tokio::time::sleep(Duration::from_secs(SWEEP_INTERVAL_SECS)).await;
                continue;
            }
        };

        let mut uploaded = 0u32;
        let mut pruned_missing = 0u32;
        for (activity_id, relative_path) in pending {
            let state_for_check = state.clone();
            let expected_config = remote_cfg.clone();
            let prepared = tokio::task::spawn_blocking(move || {
                with_backfill_state(&state_for_check, Some(data_epoch), |guard| {
                    if guard.config.remote_storage != expected_config {
                        return Err(AppError::Config("远程配置已更改".into()));
                    }
                    let Some((local_path, relative_path)) = prepare_backfill_screenshot(
                        &guard.database,
                        &guard.data_dir,
                        activity_id,
                        &relative_path,
                    )?
                    else {
                        return Ok(None);
                    };
                    // 网络等待只保留当前库的截图字节，不持有文件或数据库句柄。
                    Ok(Some((std::fs::read(local_path)?, relative_path)))
                })
            })
            .await;
            let (file_bytes, relative_path) = match prepared {
                Ok(Ok(Some(Some(file)))) => file,
                Ok(Ok(None)) => break,
                Ok(Ok(Some(None))) => {
                    pruned_missing += 1;
                    continue;
                }
                Ok(Err(e)) => {
                    log::warn!("检查补传截图失败（活动 {activity_id}）: {e}");
                    continue;
                }
                Err(e) => {
                    log::warn!("检查补传截图任务异常（活动 {activity_id}）: {e}");
                    continue;
                }
            };
            match remote_upload::upload_screenshot_bytes(
                &state,
                data_epoch,
                activity_id,
                &remote_cfg,
                &file_bytes,
                &relative_path,
            )
            .await
            {
                Ok(url) => {
                    let state_for_update = state.clone();
                    let expected_config = remote_cfg.clone();
                    let updated = tokio::task::spawn_blocking(move || {
                        with_backfill_state(&state_for_update, Some(data_epoch), |guard| {
                            remote_upload::check_screenshot_upload(
                                guard,
                                data_epoch,
                                activity_id,
                                &expected_config,
                                &relative_path,
                            )?;
                            guard
                                .database
                                .update_activity_screenshot_url(activity_id, &url)
                        })
                    })
                    .await;
                    match updated {
                        Ok(Ok(Some(()))) => uploaded += 1,
                        Ok(Ok(None)) => break,
                        Ok(Err(e)) => {
                            log::warn!("补传后写回 screenshot_url 失败（活动 {activity_id}）: {e}")
                        }
                        Err(e) => {
                            log::warn!("补传写回任务异常（活动 {activity_id}）: {e}")
                        }
                    }
                }
                Err(e) => log::warn!("补传截图失败（活动 {activity_id}）: {e}"),
            }
            // 温和限速，避免补传批次挤占正常上传与前台网络
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        }
        if uploaded > 0 || pruned_missing > 0 {
            log::info!(
                "截图补传完成：本轮补传 {uploaded} 张，清理失效本地路径标记 {pruned_missing} 条"
            );
        }

        tokio::time::sleep(tokio::time::Duration::from_secs(SWEEP_INTERVAL_SECS)).await;
    }
}

/// 自动日报与每日工作记忆洞察调度任务（从前端迁入 Rust，轻量模式无主窗口时同样执行）。
/// 失败按指数退避（2m → 4m → ... → 60m），避免离线或模型异常时每分钟高频重试。
pub(crate) async fn auto_report_and_insight_task(state: Arc<Mutex<AppState>>, app: AppHandle) {
    use chrono::Timelike;

    const INITIAL_DELAY_SECS: u64 = 45;
    const CHECK_INTERVAL_SECS: u64 = 60;
    const BASE_BACKOFF_SECS: u64 = 120;
    const MAX_BACKOFF_SECS: u64 = 3600;

    tokio::time::sleep(Duration::from_secs(INITIAL_DELAY_SECS)).await;

    let mut last_report_done_date: Option<String> = None;
    let mut report_backoff_secs = BASE_BACKOFF_SECS;
    let mut report_next_retry_at: Option<std::time::Instant> = None;
    let mut insight_backoff_secs = BASE_BACKOFF_SECS;
    let mut insight_next_retry_at: Option<std::time::Instant> = None;
    let mut last_observed_date = String::new();

    loop {
        let now = chrono::Local::now();
        let today = now.format("%Y-%m-%d").to_string();
        if today != last_observed_date {
            last_observed_date = today.clone();
            report_backoff_secs = BASE_BACKOFF_SECS;
            report_next_retry_at = None;
            insight_backoff_secs = BASE_BACKOFF_SECS;
            insight_next_retry_at = None;
        }

        let current_minutes = now.hour() * 60 + now.minute();
        let (
            database,
            target_minutes,
            locale,
            memory_enabled,
            memory_last_synthesis_date,
            config_allows_save,
        ) = {
            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.database.clone(),
                resolve_auto_report_work_end_minutes(&guard.config),
                guard.config.locale.clone(),
                guard.config.memory_enabled,
                guard.config.memory_last_synthesis_date.clone(),
                guard.config_load_status.allows_automatic_save(),
            )
        };

        if current_minutes >= target_minutes {
            // 1. 自动生成今日日报
            let report_ready = last_report_done_date.as_deref() != Some(today.as_str())
                && report_next_retry_at
                    .map(|at| std::time::Instant::now() >= at)
                    .unwrap_or(true);
            if report_ready {
                let db_check = database.clone();
                let date_check = today.clone();
                let locale_check = locale.clone();
                let existing = tokio::task::spawn_blocking(move || {
                    db_check.get_report(&date_check, Some(&locale_check))
                })
                .await;

                match existing {
                    Ok(Ok(Some(_))) => {
                        last_report_done_date = Some(today.clone());
                        report_backoff_secs = BASE_BACKOFF_SECS;
                        report_next_retry_at = None;
                    }
                    Ok(Ok(None)) => {
                        log::info!("工作结束时间到达，后端开始自动生成 {today} 日报...");
                        match commands::generate_report_inner(
                            today.clone(),
                            Some(false),
                            Some(locale.clone()),
                            &app,
                            &state,
                        )
                        .await
                        {
                            Ok(_) => {
                                log::info!("后端自动日报生成完成: {today}");
                                last_report_done_date = Some(today.clone());
                                report_backoff_secs = BASE_BACKOFF_SECS;
                                report_next_retry_at = None;
                                let _ = app.emit(
                                    "auto-report-generated",
                                    serde_json::json!({ "date": today, "locale": locale }),
                                );
                            }
                            Err(error) => {
                                log::warn!(
                                    "后端自动日报生成失败（{report_backoff_secs}s 后重试）: {error}"
                                );
                                report_next_retry_at = Some(
                                    std::time::Instant::now()
                                        + Duration::from_secs(report_backoff_secs),
                                );
                                report_backoff_secs =
                                    (report_backoff_secs.saturating_mul(2)).min(MAX_BACKOFF_SECS);
                            }
                        }
                    }
                    Ok(Err(error)) => {
                        log::warn!("检查今日日报是否存在失败: {error}");
                    }
                    Err(error) => {
                        log::warn!("检查今日日报任务异常: {error}");
                    }
                }
            }

            // 2. 自动合成今日工作记忆洞察
            let insight_ready = memory_enabled
                && memory_last_synthesis_date.as_deref() != Some(today.as_str())
                && insight_next_retry_at
                    .map(|at| std::time::Instant::now() >= at)
                    .unwrap_or(true);
            if insight_ready {
                let state_for_synth = state.clone();
                let date_for_synth = today.clone();
                let synth_res = tokio::task::spawn_blocking(move || {
                    commands::synthesize_insights_inner(&date_for_synth, &state_for_synth)
                })
                .await;
                match synth_res {
                    Ok(Ok(_)) => {
                        log::info!("后端工作记忆每日洞察合成完成: {today}");
                        insight_backoff_secs = BASE_BACKOFF_SECS;
                        insight_next_retry_at = None;
                        if config_allows_save {
                            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            guard.config.memory_last_synthesis_date = Some(today.clone());
                            if let Err(e) = guard.config.save(&guard.config_path) {
                                log::warn!("保存工作记忆合成日期失败: {e}");
                            }
                        }
                    }
                    Ok(Err(error)) => {
                        log::warn!(
                            "后端工作记忆合成失败（{insight_backoff_secs}s 后重试）: {error}"
                        );
                        insight_next_retry_at = Some(
                            std::time::Instant::now() + Duration::from_secs(insight_backoff_secs),
                        );
                        insight_backoff_secs =
                            (insight_backoff_secs.saturating_mul(2)).min(MAX_BACKOFF_SECS);
                    }
                    Err(error) => {
                        log::warn!("后端工作记忆合成任务异常: {error}");
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_secs(CHECK_INTERVAL_SECS)).await;
    }
}

/// 可选的语义记忆后台增量索引任务（默认关闭，`semantic_auto_index = false`）。
/// 开启后每 30 分钟按游标追平新增活动与脏日期，单次调用受单飞行互斥保护。
pub(crate) async fn semantic_auto_index_task(state: Arc<Mutex<AppState>>) {
    const INITIAL_DELAY_SECS: u64 = 120;
    const SWEEP_INTERVAL_SECS: u64 = 30 * 60;

    tokio::time::sleep(Duration::from_secs(INITIAL_DELAY_SECS)).await;

    loop {
        commands::run_background_semantic_auto_index(&state).await;
        tokio::time::sleep(Duration::from_secs(SWEEP_INTERVAL_SECS)).await;
    }
}

// blocking 工作持有守卫，避免异步任务取消后提前解锁。
fn prepare_storage_cleanup(
    snapshot: impl FnOnce() -> Option<(PathBuf, Database, StorageConfig)>,
) -> Option<impl FnOnce() -> Result<crate::storage::CleanupResult, AppError> + Send + 'static> {
    let maintenance_guard = match commands::try_acquire_data_maintenance_lock() {
        Ok(guard) => guard,
        Err(_) => {
            log::debug!("数据目录维护忙，跳过本轮存储清理");
            return None;
        }
    };
    let (data_dir, database, storage_config) = snapshot()?;
    let manager = StorageManager::new(&data_dir, storage_config);
    Some(move || {
        let res = manager.cleanup(&database, &maintenance_guard);
        if let Err(err) = database.shrink_memory_and_checkpoint() {
            log::debug!("存储清理后 SQLite 内存收缩/WAL checkpoint 未完成: {err}");
        }
        res
    })
}

/// 存储清理周期任务：窗口出现后首轮立即延迟 10 秒执行（不再阻塞 main() 启动路径），
/// 之后每 6 小时周期执行一次。配置损坏(fail-safe)时跳过清理以保护历史数据。
pub(crate) async fn storage_cleanup_task(state: Arc<Mutex<AppState>>) {
    const INITIAL_DELAY_SECS: u64 = 10;
    const SWEEP_INTERVAL_SECS: u64 = 6 * 60 * 60;

    tokio::time::sleep(tokio::time::Duration::from_secs(INITIAL_DELAY_SECS)).await;

    loop {
        let cleanup = prepare_storage_cleanup(|| {
            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
            if !should_run_startup_cleanup(guard.config_load_status) {
                log::warn!("配置损坏，已跳过存储清理以保护历史数据");
                return None;
            }
            Some((
                guard.data_dir.clone(),
                guard.database.clone(),
                guard.config.storage.clone(),
            ))
        });
        if let Some(cleanup) = cleanup {
            // 文件与 DB 变更全程持有维护锁，但不占用 AppState 锁。
            match tokio::task::spawn_blocking(cleanup).await {
                Ok(Ok(result)) => log::debug!(
                    "周期存储清理完成: 删除 {} 个截图目录，当前占用 {:.1} MB",
                    result.screenshots_deleted,
                    result.total_size_mb
                ),
                Ok(Err(e)) => log::warn!("周期存储清理失败: {e}"),
                Err(e) => log::warn!("周期存储清理任务异常: {e}"),
            }
        }

        tokio::time::sleep(tokio::time::Duration::from_secs(SWEEP_INTERVAL_SECS)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use work_review_core::database::Activity;

    fn activity(path: &str, timestamp: i64) -> Activity {
        Activity {
            id: None,
            timestamp,
            app_name: "Editor".into(),
            window_title: "synthetic screenshot".into(),
            screenshot_path: path.into(),
            ocr_text: None,
            category: "development".into(),
            duration: 30,
            browser_url: None,
            executable_path: None,
            semantic_category: None,
            semantic_confidence: None,
            screenshot_url: None,
        }
    }

    #[test]
    fn 清理与维护双向互斥且忙时不读状态不清理() {
        let _serial = commands::DATA_MAINTENANCE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("cleanup-lock-{}", uuid::Uuid::new_v4()));
        let date = chrono::Local::now().date_naive() - chrono::Duration::days(3);
        let relative = format!("screenshots/{date}/shot.jpg");
        let shot = root.join(&relative);
        std::fs::create_dir_all(shot.parent().unwrap()).unwrap();
        std::fs::write(&shot, b"synthetic shot").unwrap();
        let db = Database::new(Path::new(":memory:")).unwrap();
        let timestamp = chrono::Local
            .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .timestamp();
        let id = db.insert_activity(&activity(&relative, timestamp)).unwrap();
        let config = StorageConfig {
            screenshot_retention_days: 1,
            ..StorageConfig::default()
        };

        // 与备份/恢复/迁移使用同一个锁。维护先进入时，连 AppState 快照都不能读取。
        let maintenance = commands::try_acquire_data_maintenance_lock().unwrap();
        assert!(prepare_storage_cleanup(|| panic!("busy must not read AppState")).is_none());
        assert!(shot.is_file());
        assert_eq!(
            db.get_activity_by_id(id).unwrap().unwrap().screenshot_path,
            relative
        );
        drop(maintenance);

        let cleanup = prepare_storage_cleanup(|| {
            assert!(
                commands::try_acquire_data_maintenance_lock().is_err(),
                "lock before snapshot"
            );
            Some((root.clone(), db.clone(), config.clone()))
        })
        .unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (continue_tx, continue_rx) = std::sync::mpsc::channel();
        let worker = runtime.spawn_blocking(move || {
            entered_tx.send(()).unwrap();
            continue_rx.recv().unwrap();
            cleanup()
        });
        // 确定性阻塞 blocking 工作，不靠 sleep。即使 abort，已开始的清理仍须持锁。
        entered_rx.recv().unwrap();
        worker.abort();
        assert!(commands::try_acquire_data_maintenance_lock().is_err());
        assert!(
            prepare_storage_cleanup(|| panic!("cleanup already owns maintenance lock")).is_none()
        );
        assert!(shot.is_file());
        continue_tx.send(()).unwrap();
        let result = runtime.block_on(worker).unwrap().unwrap();
        assert_eq!(result.screenshots_deleted, 1);
        assert_eq!(result.total_size_mb, 0.0);
        assert!(!shot.exists());
        assert!(db
            .get_activity_by_id(id)
            .unwrap()
            .unwrap()
            .screenshot_path
            .is_empty());
        drop(commands::try_acquire_data_maintenance_lock().unwrap());

        // 配置 fail-safe（无快照）和清理错误两条提前退出路径均释放锁。
        assert!(prepare_storage_cleanup(|| None).is_none());
        let mut invalid_config = config;
        invalid_config.metadata_cleanup_enabled = true;
        invalid_config.metadata_retention_days = u32::MAX;
        let failing =
            prepare_storage_cleanup(|| Some((root.clone(), db.clone(), invalid_config))).unwrap();
        assert!(failing().is_err());
        drop(commands::try_acquire_data_maintenance_lock().unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn 补传普通暂停可写回而维护或换库必须拒绝旧批次() {
        let _serial = commands::DATA_MAINTENANCE_TEST_LOCK.lock().unwrap();
        let root = std::env::temp_dir().join(format!("backfill-epoch-{}", uuid::Uuid::new_v4()));
        let state = commands::data_maintenance_test_state(&root.join("old"));
        let id = state
            .lock()
            .unwrap()
            .database
            .insert_activity(&activity("screenshots/a.jpg", 1))
            .unwrap();
        let epoch = state.lock().unwrap().data_epoch;
        {
            let mut guard = state.lock().unwrap();
            guard.is_paused = true;
            guard.screenshot_service.cancel_pending_captures();
        }
        assert_eq!(
            with_backfill_state(&state, Some(epoch), |guard| {
                guard
                    .database
                    .update_activity_screenshot_url(id, "https://example.test/old.jpg")
            })
            .unwrap(),
            Some(())
        );
        let maintenance = commands::try_acquire_data_maintenance_lock().unwrap();
        assert!(
            with_backfill_state(&state, None, |_| -> Result<(), AppError> {
                panic!("maintenance must prevent snapshot and file access")
            })
            .unwrap()
            .is_none()
        );
        {
            let mut guard = state.lock().unwrap();
            let old_clone = guard.database.clone();
            guard.data_epoch += 1;
            guard.database.release_file_handles().unwrap();
            std::fs::rename(root.join("old/workreview.db"), root.join("old/released.db")).unwrap();
            assert!(old_clone.get_activity_by_id(id).is_err());
            guard.database = Database::new(&root.join("new/workreview.db")).unwrap();
            let replacement_id = guard
                .database
                .insert_activity(&activity("screenshots/new.jpg", 2))
                .unwrap();
            assert_eq!(replacement_id, id);
        }
        drop(maintenance);
        assert!(with_backfill_state(&state, Some(epoch), |_| -> Result<(), AppError> {
            panic!("an old batch must neither prune paths nor write a URL in the replacement database")
        }).unwrap().is_none());
        let guard = state.lock().unwrap();
        let replacement = guard.database.get_activity_by_id(id).unwrap().unwrap();
        assert!(replacement.screenshot_url.is_none());
        assert_eq!(replacement.screenshot_path, "screenshots/new.jpg");
        guard.database.release_file_handles().unwrap();
        drop(guard);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn 截图发送必须复核采集授权目标隐私和活动状态() {
        use work_review_core::config::RemoteStorageProvider;
        let root = std::env::temp_dir().join(format!("upload-scope-{}", uuid::Uuid::new_v4()));
        let state = commands::data_maintenance_test_state(&root);
        let mut guard = state.lock().unwrap();
        let shot = activity("screenshots/shot.jpg", 10);
        let local = guard.database.insert_activity(&shot).unwrap();
        assert!(remote_upload::screenshot_upload_scope(&guard.config).is_none());
        guard.config.remote_storage.provider = RemoteStorageProvider::S3;
        guard.config.remote_storage.s3.endpoint = "https://example.test".into();
        let remote = guard.config.remote_storage.clone();
        let scope = remote_upload::screenshot_upload_scope(&guard.config).unwrap();
        let id = guard
            .database
            .insert_activity_with_upload_scope(&shot, Some(&scope))
            .unwrap();
        let allowed = |g: &AppState, id| {
            remote_upload::check_screenshot_upload(g, 0, id, &remote, &shot.screenshot_path).is_ok()
        };
        assert!(!allowed(&guard, local));
        assert!(allowed(&guard, id));
        guard.config.remote_storage.s3.bucket = "other".into();
        assert!(!allowed(&guard, id));
        guard.config.remote_storage = remote.clone();
        guard.config.privacy.excluded_apps.push("Editor".into());
        let privacy = guard.config.privacy.clone();
        guard.privacy_filter.update_config(&privacy);
        assert!(!allowed(&guard, id));
        guard.config.privacy.excluded_apps.pop();
        let privacy = guard.config.privacy.clone();
        guard.privacy_filter.update_config(&privacy);
        guard.data_epoch += 1;
        assert!(!allowed(&guard, id));
        guard.data_epoch = 0;
        assert!(allowed(&guard, id));
        guard.database.delete_activity_by_id(id).unwrap();
        assert!(!allowed(&guard, id));
        drop(guard);
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn 补传不能通过截图目录下的链接读取其他本地文件() {
        let root = std::env::temp_dir().join(format!("upload-link-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("screenshots")).unwrap();
        std::fs::write(root.join("private.jpg"), b"private").unwrap();
        let relative = "screenshots/synthetic.jpg";
        std::os::unix::fs::symlink(root.join("private.jpg"), root.join(relative)).unwrap();
        let db = Database::new(Path::new(":memory:")).unwrap();
        let id = db.insert_activity(&activity(relative, 10)).unwrap();
        let prepared = prepare_backfill_screenshot(&db, &root, id, relative).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(prepared.is_none());
    }

    #[test]
    fn 补传应保留实际存在的反斜杠截图引用并拒绝不安全路径() {
        let root = std::env::temp_dir().join(format!("backfill-path-{}", uuid::Uuid::new_v4()));
        let normalized = "screenshots/2026-11-20/shot.jpg";
        let windows = r"screenshots\2026-11-20\shot.jpg";
        let shot = root.join(normalized);
        std::fs::create_dir_all(shot.parent().unwrap()).unwrap();
        std::fs::write(&shot, b"synthetic shot").unwrap();
        std::fs::write(root.join("private.jpg"), b"must not upload").unwrap();
        let db = Database::new(Path::new(":memory:")).unwrap();
        let now = chrono::Local::now().timestamp();
        let valid_ids: Vec<_> = [windows, normalized]
            .into_iter()
            .map(|path| {
                (
                    db.insert_activity_with_upload_scope(&activity(path, now), Some("test"))
                        .unwrap(),
                    path,
                )
            })
            .collect();
        let absolute = shot.to_string_lossy().to_string();
        let invalid = [
            absolute.as_str(),
            r"C:\screenshots\shot.jpg",
            r"\\host\share\shot.jpg",
            r"\screenshots\shot.jpg",
            r"screenshots\..\private.jpg",
            "screenshots/../private.jpg",
            "screenshots/2026-11-20/missing.jpg",
        ];
        let invalid_ids: Vec<_> = invalid
            .into_iter()
            .map(|path| {
                db.insert_activity_with_upload_scope(&activity(path, now), Some("test"))
                    .unwrap()
            })
            .collect();
        let pending = db
            .get_activities_missing_screenshot_url(now - 72 * 60 * 60, 20, "test")
            .unwrap();
        assert_eq!(pending.len(), valid_ids.len() + invalid_ids.len());
        for (id, path) in pending {
            let prepared = prepare_backfill_screenshot(&db, &root, id, &path).unwrap();
            if valid_ids.iter().any(|(valid_id, _)| *valid_id == id) {
                let (local, key) = prepared.expect("existing Windows path must not be pruned");
                assert_eq!(local, shot.canonicalize().unwrap());
                assert_eq!(key, normalized);
                assert_eq!(
                    db.get_activity_by_id(id).unwrap().unwrap().screenshot_path,
                    path
                );
            } else {
                assert!(prepared.is_none());
                assert!(db
                    .get_activity_by_id(id)
                    .unwrap()
                    .unwrap()
                    .screenshot_path
                    .is_empty());
            }
        }
        assert!(shot.is_file());
        assert_eq!(
            std::fs::read(root.join("private.jpg")).unwrap(),
            b"must not upload"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
