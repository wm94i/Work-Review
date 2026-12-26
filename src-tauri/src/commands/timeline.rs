//! Auto-extracted from the historical `commands.rs`. Behavior unchanged.

use crate::AppState;
use std::sync::{Arc, Mutex};
use tauri::State;
use work_review_core::database::{Activity, TimelineEntry};
use work_review_core::error::AppError;

use super::shared::{collect_privacy_filters, filter_activities_by_privacy};

/// 获取指定日期的时间线 —— 内部复用版（供 Tauri 命令与 localhost API 共用，释放全局锁后查询）
pub(crate) fn get_timeline_inner(
    date: String,
    limit: Option<u32>,
    offset: Option<u32>,
    state: &Arc<Mutex<AppState>>,
) -> Result<Vec<Activity>, AppError> {
    Ok(timeline_page(&date, limit, offset, None, None, state)?
        .into_iter()
        .map(|entry| entry.activity)
        .collect())
}

fn timeline_page(
    date: &str,
    limit: Option<u32>,
    offset: Option<u32>,
    query: Option<&str>,
    category: Option<&str>,
    state: &Mutex<AppState>,
) -> Result<Vec<TimelineEntry>, AppError> {
    let (database, ignored_apps, excluded_domains) = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        let (ignored_apps, excluded_domains) = collect_privacy_filters(&guard);
        (guard.database.clone(), ignored_apps, excluded_domains)
    };
    let query = query.unwrap_or_default().trim().to_lowercase();
    database.get_timeline_page(
        date,
        limit.unwrap_or(1000).clamp(1, 50_000),
        offset.unwrap_or(0),
        |item| {
            let key = if item.category.is_empty() {
                "other"
            } else {
                &item.category
            };
            super::shared::activity_visible(item, &ignored_apps, &excluded_domains)
                && category.is_none_or(|c| c == key)
                && (query.is_empty()
                    || [
                        item.app_name.as_str(),
                        item.window_title.as_str(),
                        item.browser_url.as_deref().unwrap_or_default(),
                    ]
                    .iter()
                    .any(|field| field.to_lowercase().contains(&query)))
        },
    )
}

/// 获取指定日期的时间线
#[tauri::command]
pub async fn get_timeline(
    date: String,
    limit: Option<u32>,
    offset: Option<u32>,
    query: Option<String>,
    category: Option<String>,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<Vec<TimelineEntry>, AppError> {
    let state_arc = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        timeline_page(
            &date,
            limit,
            offset,
            query.as_deref(),
            category.as_deref(),
            &state_arc,
        )
    })
    .await
    .map_err(|e| AppError::Unknown(format!("时间线查询任务异常: {e}")))?
}

/// 获取单个活动（用于刷新详情页，获取最新 OCR 结果）
#[tauri::command]
pub async fn get_activity(
    id: i64,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<Option<Activity>, AppError> {
    let (database, ignored_apps, excluded_domains) = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        let (ignored_apps, excluded_domains) = collect_privacy_filters(&guard);
        (guard.database.clone(), ignored_apps, excluded_domains)
    };
    tokio::task::spawn_blocking(move || {
        let activity = database.get_activity_by_id(id)?;
        Ok(filter_activities_by_privacy(
            activity.into_iter().collect(),
            &ignored_apps,
            &excluded_domains,
        )
        .into_iter()
        .next())
    })
    .await
    .map_err(|e| AppError::Unknown(format!("活动详情查询任务异常: {e}")))?
}

/// 导出指定日期的时间线为 JSON 文件
///
/// - 复用 `get_timeline_inner` 的隐私过滤（忽略应用 / 排除域名）
/// - `include_ocr = false` 时，OCR 文本会被清空，避免泄露屏幕内容
/// - 写入路径为用户选择的 `target_path`，必须以 `.json` 结尾
pub(crate) fn export_timeline_json_inner(
    date: String,
    target_path: String,
    include_ocr: bool,
    state: &Arc<Mutex<AppState>>,
) -> Result<String, AppError> {
    let target = target_path.trim();
    if target.is_empty() {
        return Err(AppError::Config("请先选择导出文件路径".to_string()));
    }
    let date = date.trim().to_string();
    if !super::shared::is_iso_date(&date) {
        return Err(AppError::Config("日期格式应为 YYYY-MM-DD".to_string()));
    }
    // 校验扩展名、拒绝隐藏 / 敏感目录，父目录不存在时创建
    let target_path_buf =
        super::report::prepare_export_file_target(std::path::Path::new(target), &["json"])?;

    // 走完整时间线（不按默认 1000 条截断），并按当前隐私规则过滤与脱敏
    let activities = get_timeline_inner(date.clone(), Some(50_000), None, state)?;
    let activities = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        super::shared::sanitize_activities_for_external(
            activities,
            &guard.privacy_filter,
            include_ocr,
        )
    };

    #[derive(serde::Serialize)]
    struct ExportTimelinePayload<'a> {
        version: u8,
        date: &'a str,
        exported_at: String,
        include_ocr: bool,
        count: usize,
        activities: &'a [Activity],
    }

    let payload = ExportTimelinePayload {
        version: 1,
        date: &date,
        exported_at: chrono::Local::now().to_rfc3339(),
        include_ocr,
        count: activities.len(),
        activities: &activities,
    };
    // 流式写入同目录临时文件后原子替换目标路径，既避免整份 JSON 字符串驻留内存，
    // 又保证序列化或写盘中途失败时不会在目标路径留下半截损坏文件。
    let unique_suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_name = format!(
        ".{}.export-{}-{}.tmp",
        target_path_buf
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("timeline"),
        std::process::id(),
        unique_suffix
    );
    let temp_path = target_path_buf.with_file_name(temp_name);
    let write_res = (|| -> Result<(), AppError> {
        let file = std::fs::File::create(&temp_path)?;
        let mut writer = std::io::BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, &payload)
            .map_err(|e| AppError::Unknown(format!("序列化时间线失败: {e}")))?;
        std::io::Write::flush(&mut writer)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&temp_path, &target_path_buf) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err.into());
    }
    Ok(super::config::path_for_display(&target_path_buf))
}

#[tauri::command]
pub async fn export_timeline_json(
    date: String,
    target_path: String,
    include_ocr: Option<bool>,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, AppError> {
    let state_arc = state.inner().clone();
    let include_ocr = include_ocr.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        export_timeline_json_inner(date, target_path, include_ocr, &state_arc)
    })
    .await
    .map_err(|e| AppError::Unknown(format!("时间线导出任务异常: {e}")))?
}

/// 获取截图缩略图（释放全局锁并在阻塞线程池执行，命中磁盘 400px 缩略图缓存时免重解码）
#[tauri::command]
pub async fn get_screenshot_thumbnail(
    path: String,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, AppError> {
    let (data_dir, screenshot_service) = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (guard.data_dir.clone(), guard.screenshot_service.clone())
    };
    tokio::task::spawn_blocking(move || {
        let full_path = crate::screenshot::checked_screenshot_path(&data_dir, &path)?;
        screenshot_service.generate_thumbnail_base64(&full_path, 400)
    })
    .await
    .map_err(|e| AppError::Unknown(format!("缩略图加载任务异常: {e}")))?
}

/// 获取高分辨率截图（用于详情弹窗，1200px；释放全局锁并在阻塞线程池读取）
#[tauri::command]
pub async fn get_screenshot_full(
    path: String,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, AppError> {
    let (data_dir, screenshot_service) = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (guard.data_dir.clone(), guard.screenshot_service.clone())
    };
    tokio::task::spawn_blocking(move || {
        let full_path = crate::screenshot::checked_screenshot_path(&data_dir, &path)?;
        screenshot_service.generate_full_image_base64(&full_path)
    })
    .await
    .map_err(|e| AppError::Unknown(format!("原图加载任务异常: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use work_review_core::config::{AppConfig, AppPrivacyRule, PrivacyLevel};

    #[test]
    fn 隐私过滤应在时间线分页切片之前执行避免提前截断() {
        let mut config = AppConfig::default();
        config.privacy.app_rules.push(AppPrivacyRule {
            app_name: "SecretApp".to_string(),
            level: PrivacyLevel::Ignored,
        });
        let data_dir =
            std::env::temp_dir().join(format!("timeline-paging-test-{}", uuid::Uuid::new_v4()));
        let cleanup_dir = data_dir.clone();
        let database = work_review_core::database::Database::new(std::path::Path::new(":memory:"))
            .expect("创建内存数据库失败");
        let base_ts = chrono::Local
            .with_ymd_and_hms(2026, 6, 22, 10, 0, 0)
            .earliest()
            .expect("构造本地时间失败")
            .timestamp();

        // 写入 15 条正常活动 + 5 条位于最新位置的忽略应用活动（共 20 条）
        for idx in 0..20 {
            let app_name = if idx >= 15 {
                "SecretApp".to_string()
            } else {
                format!("NormalApp{idx}")
            };
            database
                .insert_activity(&Activity {
                    id: None,
                    timestamp: base_ts + idx * 60,
                    app_name,
                    window_title: format!("Window {idx}"),
                    screenshot_path: String::new(),
                    ocr_text: None,
                    category: "development".to_string(),
                    duration: 60,
                    browser_url: None,
                    executable_path: None,
                    semantic_category: None,
                    semantic_confidence: None,
                    screenshot_url: None,
                })
                .expect("写入测试活动失败");
        }

        let state = Arc::new(Mutex::new(AppState {
            config_load_status: work_review_core::config::ConfigLoadStatus::Loaded,
            data_epoch: 0,
            is_data_maintenance: false,
            database,
            privacy_filter: work_review_core::privacy::PrivacyFilter::from_config(&config.privacy),
            screenshot_service: crate::screenshot::ScreenshotService::new(
                &data_dir,
                &config.storage,
            ),
            storage_manager: crate::storage::StorageManager::new(&data_dir, config.storage.clone()),
            config,
            config_path: data_dir.join("config.json"),
            data_dir,
            is_recording: false,
            is_paused: false,
            pause_until: None,
            avatar_state: crate::avatar_engine::default_avatar_state(),
            avatar_generating_report: false,
            generating_report: false,
            localhost_api_runtime: Default::default(),
            telegram_bot_runtime: Default::default(),
            wecom_bot_runtime: Default::default(),
            cached_active_window: None,
        }));

        let page1 =
            get_timeline_inner("2026-06-22".to_string(), Some(12), Some(0), &state).unwrap();
        let page2 =
            get_timeline_inner("2026-06-22".to_string(), Some(12), Some(12), &state).unwrap();

        assert_eq!(page1.len(), 12, "第一页应填满 12 条正常记录，不能提前截断");
        assert_eq!(page2.len(), 3, "第二页应无遗漏返回剩余 3 条记录");
        assert!(page1.iter().all(|a| a.app_name != "SecretApp"));
        assert!(page2.iter().all(|a| a.app_name != "SecretApp"));
        let all_names: std::collections::HashSet<&str> = page1
            .iter()
            .chain(page2.iter())
            .map(|a| a.app_name.as_str())
            .collect();
        assert_eq!(
            all_names.len(),
            15,
            "两页合计应覆盖全部 15 条正常记录且无重复"
        );
        let page = timeline_page(
            "2026-06-22",
            Some(1),
            Some(0),
            Some("wInDoW 0"),
            Some("development"),
            &state,
        )
        .unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].activity.window_title, "Window 0");
        let json = serde_json::to_value(&page[0]).unwrap();
        assert_eq!(json["latest_duration"], 60);
        assert_eq!(json["duration"], 60);
        for (query, category) in [("SecretApp", None), ("Window 0", Some("other"))] {
            assert!(
                timeline_page("2026-06-22", Some(12), None, Some(query), category, &state)
                    .unwrap()
                    .is_empty()
            );
        }
        let _ = std::fs::remove_dir_all(&cleanup_dir);
    }
}
