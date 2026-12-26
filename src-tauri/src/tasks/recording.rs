//! 后台活动采样、截图归档、OCR 与浮窗追踪主循环。

use crate::recording::*;
use crate::window::{should_skip_system_window, should_skip_transient_window};
use crate::{
    activity_clock, commands, idle_detector, monitor, ocr, remote_upload, screen_lock, screenshot,
    AppState, ScreenshotResult, ScreenshotService, MAIN_WINDOW_LABEL,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
#[derive(Debug)]
pub(crate) enum RecordingCaptureError {
    Cancelled,
    Failed(work_review_core::error::AppError),
}

fn recording_generation_is_current(state: &AppState, generation: u64) -> bool {
    state.is_recording
        && !state.is_paused
        && !state.is_data_maintenance
        && state.screenshot_service.is_capture_current(generation)
}

fn recording_data_is_current(state: &AppState, data_epoch: u64) -> bool {
    !state.is_data_maintenance && state.data_epoch == data_epoch
}

/// 必须在 blocking 线程内调用：维护锁覆盖代次检查和文件读取，网络等待只持有字节快照。
fn read_recording_screenshot_bytes(
    state: &Arc<Mutex<AppState>>,
    data_epoch: u64,
    local_path: &std::path::Path,
) -> work_review_core::error::Result<Option<Vec<u8>>> {
    let Ok(_maintenance_guard) = commands::try_acquire_data_maintenance_lock() else {
        return Ok(None);
    };
    let guard = state
        .lock()
        .map_err(|e| work_review_core::error::AppError::Unknown(e.to_string()))?;
    if !recording_data_is_current(&guard, data_epoch) {
        return Ok(None);
    }
    let relative = local_path
        .strip_prefix(&guard.data_dir)
        .ok()
        .and_then(|p| p.to_str())
        .ok_or_else(|| work_review_core::error::AppError::Screenshot("无效的截图路径".into()))?;
    let path = screenshot::checked_screenshot_path(&guard.data_dir, relative)?;
    std::fs::read(path).map(Some).map_err(|e| {
        work_review_core::error::AppError::Screenshot(format!("读取截图文件失败: {e}"))
    })
}

fn append_recording_ocr(
    state: &AppState,
    data_epoch: u64,
    activity_id: i64,
    text: &str,
) -> work_review_core::error::Result<bool> {
    if !recording_data_is_current(state, data_epoch) {
        return Ok(false);
    }
    let text = ocr::redact_ocr_for_storage(text, &state.privacy_filter);
    state
        .database
        .append_activity_ocr(activity_id, &text, &state.config.website_semantic_rules)?;
    Ok(true)
}

fn save_recording_screenshot_url(
    state: &AppState,
    data_epoch: u64,
    activity_id: i64,
    url: &str,
) -> work_review_core::error::Result<bool> {
    if !recording_data_is_current(state, data_epoch) {
        return Ok(false);
    }
    state
        .database
        .update_activity_screenshot_url(activity_id, url)?;
    Ok(true)
}

fn insert_recording_activity(
    state: &AppState,
    activity: &work_review_core::database::Activity,
    sample: activity_clock::Sample,
) -> work_review_core::error::Result<i64> {
    let scope = if activity.screenshot_path.is_empty() {
        None
    } else {
        remote_upload::screenshot_upload_scope(&state.config)
    };
    let id = state
        .database
        .insert_activity_with_upload_scope(activity, scope.as_deref())?;
    account_active_recording_session(state, sample.instant);
    Ok(id)
}

fn merge_recording_activity(
    state: &AppState,
    activity_id: i64,
    duration: i64,
    screenshot_path: &str,
    sample: activity_clock::Sample,
    browser_url: Option<&str>,
) -> work_review_core::error::Result<()> {
    state.database.merge_activity(
        activity_id,
        duration,
        None,
        screenshot_path,
        sample.timestamp(),
        browser_url,
    )?;
    account_active_recording_session(state, sample.instant);
    Ok(())
}

fn recording_sample_is_current(
    state: &AppState,
    generation: u64,
    sample: activity_clock::Sample,
) -> bool {
    recording_generation_is_current(state, generation)
        && activity_clock::Sample::now().follows(sample)
}

fn discard_screenshot(result: &ScreenshotResult) {
    if let Some(path) = result
        .ocr_source_path
        .as_ref()
        .filter(|path| *path != &result.path)
    {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_file(&result.path);
    let thumb = ScreenshotService::thumbnail_cache_path(&result.path);
    if thumb != result.path {
        let _ = std::fs::remove_file(thumb);
    }
}

fn discard_merge_capture(result: &screenshot::MergeCaptureResult) {
    if let Some(path) = result.ocr_source_path.as_ref() {
        let _ = std::fs::remove_file(path);
    }
}

// 即使底层返回错误，也先判断连续性：暂停/电源中断不能降级为普通的无截图活动。
fn finish_recording_capture<T>(
    result: work_review_core::error::Result<Option<T>>,
    current: bool,
    discard: impl FnOnce(&T),
) -> Result<T, RecordingCaptureError> {
    if !current {
        if let Ok(Some(ref captured)) = result {
            discard(captured);
        }
        return Err(RecordingCaptureError::Cancelled);
    }
    match result {
        Ok(Some(result)) => Ok(result),
        Ok(None) => Err(RecordingCaptureError::Cancelled),
        Err(error) => Err(RecordingCaptureError::Failed(error)),
    }
}

pub(crate) async fn capture_screenshot_for_window_with_options(
    state: &Arc<Mutex<AppState>>,
    active_window: &monitor::ActiveWindow,
    sample: activity_clock::Sample,
    generation: u64,
    need_ocr_source: bool,
) -> Result<ScreenshotResult, RecordingCaptureError> {
    let screenshot_service = {
        let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
        if !recording_sample_is_current(&state_guard, generation, sample) {
            return Err(RecordingCaptureError::Cancelled);
        }
        state_guard.screenshot_service.clone()
    };
    let active_window = active_window.clone();
    let result = tokio::task::spawn_blocking(move || {
        screenshot_service.capture_for_window_at_generation(
            Some(&active_window),
            need_ocr_source,
            generation,
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(work_review_core::error::AppError::Unknown(format!(
            "截图任务异常: {error}"
        )))
    });
    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
    finish_recording_capture(
        result,
        recording_sample_is_current(&state_guard, generation, sample),
        discard_screenshot,
    )
}

pub(crate) async fn capture_merge_ocr_for_window(
    state: &Arc<Mutex<AppState>>,
    active_window: &monitor::ActiveWindow,
    sample: activity_clock::Sample,
    generation: u64,
    last_hash: u64,
    need_ocr: bool,
) -> Result<screenshot::MergeCaptureResult, RecordingCaptureError> {
    let screenshot_service = {
        let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
        if !recording_sample_is_current(&state_guard, generation, sample) {
            return Err(RecordingCaptureError::Cancelled);
        }
        state_guard.screenshot_service.clone()
    };
    let active_window = active_window.clone();
    let result = tokio::task::spawn_blocking(move || {
        screenshot_service.capture_for_merge_at_generation(
            Some(&active_window),
            last_hash,
            need_ocr,
            generation,
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(work_review_core::error::AppError::Unknown(format!(
            "合并截图任务异常: {error}"
        )))
    });
    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
    finish_recording_capture(
        result,
        recording_sample_is_current(&state_guard, generation, sample),
        discard_merge_capture,
    )
}

#[allow(clippy::too_many_arguments)]
fn backfill_current_sample(
    state: &Arc<Mutex<AppState>>,
    generation: u64,
    sample: activity_clock::Sample,
    last_capture_time: &mut std::time::Instant,
    previous_activity: Option<&work_review_core::database::Activity>,
    previous_app_name: Option<&str>,
    previous_window_title: Option<&str>,
    previous_browser_url: Option<&str>,
    duration_delta: i64,
    current_timestamp: i64,
    current_app_name: &str,
) -> bool {
    let guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if !recording_sample_is_current(&guard, generation, sample) {
        return false;
    }
    if duration_delta <= 0 {
        return true;
    }
    if previous_app_name.is_some_and(|name| {
        guard.privacy_filter.check_privacy_full(
            name,
            previous_window_title.unwrap_or(""),
            previous_browser_url,
        ) == work_review_core::privacy::PrivacyAction::Skip
    }) {
        account_active_recording_session(&guard, sample.instant);
        *last_capture_time = sample.instant;
        return true;
    }
    let persisted = persist_previous_activity_backfill(
        &guard.database,
        &guard.config,
        &guard.privacy_filter,
        previous_activity,
        previous_app_name,
        previous_window_title,
        previous_browser_url,
        duration_delta,
        current_timestamp,
        current_app_name,
    )
    .is_some();
    if persisted {
        account_active_recording_session(&guard, sample.instant);
        *last_capture_time = sample.instant;
    }
    persisted
}

/// 后台截屏任务
/// 使用 Arc<Mutex<AppState>> 而非 tauri::State，因为 State 无法在 async move 块中手动构造
pub(crate) async fn background_screenshot_task(state: Arc<Mutex<AppState>>, app: AppHandle) {
    // ===== 状态变量 =====
    let mut last_app_name: Option<String> = None;
    let mut last_app_window_title: Option<String> = None;
    let mut last_browser_url: Option<String> = None;
    let mut last_generation = None;
    let mut last_data_epoch = None;
    let mut last_tail_eligible = false;

    let _power_monitor = activity_clock::PowerMonitor::new();
    let mut activity_clock = activity_clock::ActivityClock::new();
    let mut last_capture_time = std::time::Instant::now();
    let mut overlay_sessions = std::collections::HashMap::new();
    let mut warned_missing_screen_capture_permission = false;

    // ===== 空闲检测器与初始轮询间隔 =====
    // 先以输入空闲进入”疑似空闲”，再结合前台变化做短时保留。
    // 使用用户配置的空闲阈值与轮询间隔，每轮从配置热同步，修改后即时生效。
    let (mut idle_threshold_minutes, mut last_logged_screenshot_interval) = {
        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
        (
            (guard.config.idle_threshold_minutes as u64).max(1),
            guard.config.screenshot_interval,
        )
    };
    let idle_detector = idle_detector::IdleDetector::new(idle_threshold_minutes);
    let mut last_idle_log_time = std::time::Instant::now();
    let mut is_currently_idle = false; // 当前是否处于空闲状态

    let poll_interval_ms = monitoring_poll_interval_ms(); // 桌宠状态和窗口切换检测优先更快反馈
    log::info!(
        "活动监控任务启动: 定时轮询间隔={last_logged_screenshot_interval}秒, 窗口检测节拍={poll_interval_ms}ms, 空闲阈值={idle_threshold_minutes}分钟"
    );

    // OCR 并发限制：最多 2 个 OCR 任务同时运行，防止任务堆积消耗内存
    let ocr_semaphore = Arc::new(tokio::sync::Semaphore::new(2));

    // 合并路径的截图哈希去重：用 Arc 共享给异步任务，避免 static 跨活动污染
    let merge_screenshot_hash = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut last_ocr_time: Option<std::time::Instant> = None;

    // 锁屏检测器（无内部状态，复用同一实例避免重复分配）
    let screen_lock_monitor = screen_lock::ScreenLockMonitor::new();
    let mut last_screen_lock_check = std::time::Instant::now()
        .checked_sub(Duration::from_millis(screen_lock_check_interval_ms()))
        .unwrap_or_else(std::time::Instant::now);
    let mut cached_screen_locked = false;
    let mut last_tray_status_refresh = std::time::Instant::now();
    let mut last_tray_countdown_refresh = std::time::Instant::now();

    'recording: loop {
        if crate::tray::check_timed_pause_expiry(&state, chrono::Utc::now().timestamp()) {
            log::info!("定时暂停已到期，自动恢复录制");
            crate::emit_recording_state_changed(&app);
        }

        // 首先检查录制状态并热同步配置（包含截图间隔与空闲阈值）
        let (decision, configured_idle_minutes, generation, data_epoch) = {
            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
            (
                recording_loop_decision(
                    state_guard.is_recording,
                    state_guard.is_paused || state_guard.is_data_maintenance,
                    state_guard.config.screenshot_interval,
                ),
                (state_guard.config.idle_threshold_minutes as u64).max(1),
                state_guard.screenshot_service.capture_generation(),
                state_guard.data_epoch,
            )
        };
        // 暂停后立即恢复也必须切断旧会话，不能把取消的样本或暂停空档回补入库。
        let generation_changed = last_generation
            .replace(generation)
            .is_some_and(|old| old != generation);
        let epoch_changed = last_data_epoch
            .replace(data_epoch)
            .is_some_and(|old| old != data_epoch);
        if generation_changed || epoch_changed {
            flush_observed_tail_and_reset(
                &state,
                &mut last_app_name,
                &mut last_app_window_title,
                &mut last_browser_url,
                &mut last_capture_time,
                &mut overlay_sessions,
                "采集代次变更",
                std::time::Instant::now(),
            );
            update_active_recording_session_snapshot(None);
            merge_screenshot_hash.store(0, std::sync::atomic::Ordering::Relaxed);
            last_ocr_time = None;
            idle_detector.reset();
            is_currently_idle = false;
        }
        if configured_idle_minutes != idle_threshold_minutes {
            idle_threshold_minutes = configured_idle_minutes;
            idle_detector.set_threshold_minutes(idle_threshold_minutes);
            log::info!("空闲阈值配置已热更新为 {idle_threshold_minutes} 分钟");
        }
        if decision.should_continue
            && decision.screenshot_interval != last_logged_screenshot_interval
        {
            last_logged_screenshot_interval = decision.screenshot_interval;
            log::info!("活动轮询间隔配置已热更新为 {last_logged_screenshot_interval} 秒");
        }

        if decision.reset_capture_clock {
            flush_observed_tail_and_reset(
                &state,
                &mut last_app_name,
                &mut last_app_window_title,
                &mut last_browser_url,
                &mut last_capture_time,
                &mut overlay_sessions,
                "录制暂停",
                std::time::Instant::now(),
            );
        }

        if !decision.should_continue {
            ocr::reap_idle_ocr_workers();
            if last_tray_countdown_refresh.elapsed() >= Duration::from_secs(30) {
                last_tray_countdown_refresh = std::time::Instant::now();
                crate::tray::refresh_tray_menu(&app);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }

        if last_tray_status_refresh.elapsed() >= Duration::from_secs(60) {
            last_tray_status_refresh = std::time::Instant::now();
            crate::tray::spawn_refresh_tray_today_duration(app.clone(), state.clone());
        }

        if last_screen_lock_check.elapsed()
            >= Duration::from_millis(screen_lock_check_interval_ms())
        {
            cached_screen_locked = screen_lock_monitor.is_locked();
            last_screen_lock_check = std::time::Instant::now();
            ocr::reap_idle_ocr_workers();
        }

        // 检测屏幕锁定状态，锁屏前先回补已观察到的尾段再停止统计
        if cached_screen_locked {
            log::info!("🔒 屏幕已锁定，暂停活动统计");
            ocr::shutdown_ocr_workers();
            flush_observed_tail_and_reset(
                &state,
                &mut last_app_name,
                &mut last_app_window_title,
                &mut last_browser_url,
                &mut last_capture_time,
                &mut overlay_sessions,
                "屏幕锁定",
                std::time::Instant::now(),
            );
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }

        let screenshot_interval = decision.screenshot_interval;

        // 按平台节拍检测活动窗口切换（定时采样间隔由 screenshot_interval 控制）
        tokio::time::sleep(Duration::from_millis(poll_interval_ms)).await;

        let Some(poll_sample) = activity_clock.sample() else {
            // 仅结算最后一次连续采样前已观察到的尾段，绝不结算随后未知的空档。
            flush_observed_tail_and_reset(
                &state,
                &mut last_app_name,
                &mut last_app_window_title,
                &mut last_browser_url,
                &mut last_capture_time,
                &mut overlay_sessions,
                "采样中断",
                std::time::Instant::now(),
            );
            idle_detector.reset();
            is_currently_idle = false;
            cached_screen_locked = false;
            last_screen_lock_check = std::time::Instant::now()
                .checked_sub(Duration::from_millis(screen_lock_check_interval_ms()))
                .unwrap_or_else(std::time::Instant::now);
            state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cached_active_window = None;
            log::debug!("电源状态变化或采样不连续，已切断活动会话");
            continue;
        };

        // 获取当前活动窗口（放入 spawn_blocking，避免 UIA/进程 Win32 调用阻塞 tokio worker）
        // 失败原因：Windows 睡眠/待机/UAC 时无前台窗口、macOS 权限不足等
        // 此时先回补已观察尾段再重置计时器，避免时长丢失或错归下一个应用
        let active_window_now = std::time::Instant::now();
        let cached_active_window = {
            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
            reusable_cached_active_window(
                state_guard.cached_active_window.as_ref(),
                active_window_now,
            )
        };
        let (mut active_window, used_full_window_lookup) =
            if let Some(window) = cached_active_window {
                // 头像循环缓存不含浏览器 URL；浏览器窗口需要走完整采集路径。
                if work_review_core::categorize::is_browser_app(&window.app_name)
                    && window.browser_url.is_none()
                {
                    match tokio::task::spawn_blocking(monitor::get_active_window).await {
                        Ok(Ok(window)) => (window, true),
                        _ => (window, false),
                    }
                } else {
                    (window, false)
                }
            } else {
                (
                    match tokio::task::spawn_blocking(monitor::get_active_window).await {
                        Ok(Ok(w)) => w,
                        _ => {
                            flush_observed_tail_and_reset(
                                &state,
                                &mut last_app_name,
                                &mut last_app_window_title,
                                &mut last_browser_url,
                                &mut last_capture_time,
                                &mut overlay_sessions,
                                "窗口查询失败",
                                std::time::Instant::now(),
                            );
                            continue;
                        }
                    },
                    true,
                )
            };
        let mut browser_url_probe_attempted = browser_url_probe_attempted_after_full_lookup(
            used_full_window_lookup,
            work_review_core::categorize::is_browser_app(&active_window.app_name),
        );

        // 再次检查状态
        let should_capture = {
            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
            recording_sample_is_current(&state_guard, generation, poll_sample)
        };

        if !should_capture {
            overlay_sessions.clear();
            continue;
        }

        // macOS 系统进程在用户切换应用、点击 Dock 时会短暂成为前台应用
        // 重置前先回补已观察尾段，再切断会话
        {
            if should_skip_transient_window(&active_window) {
                log::debug!("跳过系统瞬态进程");
                flush_observed_tail_and_reset(
                    &state,
                    &mut last_app_name,
                    &mut last_app_window_title,
                    &mut last_browser_url,
                    &mut last_capture_time,
                    &mut overlay_sessions,
                    "瞬态系统窗口",
                    std::time::Instant::now(),
                );
                continue;
            }
        }

        // 跳过系统 shell / 锁屏 / 桌面进程，避免睡眠/唤醒时累积虚假时长
        // 注意 explorer 特殊处理：有窗口标题时是文件管理器，应该记录
        {
            if should_skip_system_window(&active_window) {
                log::debug!(
                    "跳过系统/桌面窗口 (minimized={})",
                    active_window.is_minimized
                );
                flush_observed_tail_and_reset(
                    &state,
                    &mut last_app_name,
                    &mut last_app_window_title,
                    &mut last_browser_url,
                    &mut last_capture_time,
                    &mut overlay_sessions,
                    "系统桌面窗口",
                    std::time::Instant::now(),
                );
                continue;
            }
        }

        let should_probe_browser_url = should_probe_browser_url_before_change_detection(
            &active_window.app_name,
            &active_window.window_title,
            last_app_name.as_deref(),
            last_app_window_title.as_deref(),
            active_window.browser_url.as_deref(),
        );
        if claim_browser_url_probe(&mut browser_url_probe_attempted, should_probe_browser_url) {
            let app_for_probe = active_window.app_name.clone();
            let title_for_probe = active_window.window_title.clone();
            if let Ok(Some(resolved_url)) = tokio::task::spawn_blocking(move || {
                monitor::resolve_browser_url_for_window(&app_for_probe, &title_for_probe)
            })
            .await
            {
                if last_browser_url.as_deref() != Some(resolved_url.as_str()) {
                    log::debug!("浏览器 URL 预探测命中");
                }
                active_window.browser_url = Some(resolved_url);
            }
        }

        let name_changed = last_app_name.as_deref() != Some(active_window.app_name.as_str());
        let title_changed =
            last_app_window_title.as_deref() != Some(active_window.window_title.as_str());

        // 历史值用于判断统计是否连续，落库前按届时的隐私设置重新确认。
        let recovered_browser_url = if active_window.browser_url.is_none()
            && work_review_core::categorize::is_browser_app(&active_window.app_name)
            && !active_window.window_title.is_empty()
        {
            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
            recover_browser_url_if_allowed(&state_guard.config.privacy, || {
                if !name_changed && !title_changed {
                    last_browser_url.clone()
                } else {
                    recover_recent_browser_url(
                        &state_guard.database,
                        &active_window.app_name,
                        &active_window.window_title,
                        chrono::Local::now().timestamp(),
                    )
                }
            })
        } else {
            None
        };

        // ===== 检测应用切换 =====
        let previous_window_title = last_app_window_title.clone();
        let previous_browser_url = last_browser_url.clone();
        let candidate_url = active_window
            .browser_url
            .as_ref()
            .or(recovered_browser_url.as_ref());
        let url_changed = last_browser_url.as_ref() != candidate_url;
        let app_changed = name_changed || title_changed || url_changed;
        let capture_min_interval_ms = browser_change_capture_min_interval_ms(
            &active_window.app_name,
            title_changed,
            url_changed,
        );

        // 窗口/URL 查询也可能跨越待机；使用同一采样时刻计算时长与落库终点。
        let accounting_sample = activity_clock::Sample::now();
        if !accounting_sample.follows(poll_sample) {
            continue;
        }
        let elapsed_since_capture = accounting_sample
            .instant
            .saturating_duration_since(last_capture_time);
        let elapsed_secs = elapsed_since_capture.as_secs();

        // ===== 应用切换日志 =====
        if app_changed && last_app_name.is_some() {
            log::debug!("前台窗口已切换");
        }

        // ===== 空闲检测第一阶段：键鼠活动检查 =====
        let input_idle_seconds = idle_detector.get_idle_seconds();
        let input_idle = input_idle_seconds >= idle_threshold_minutes * 60;

        let was_input_idle = is_currently_idle;
        // 每 30 秒打印一次空闲状态日志（避免刷屏）；状态切换本身每轮都要处理
        let should_log_idle = last_idle_log_time.elapsed() >= Duration::from_secs(30);
        if input_idle != is_currently_idle {
            if input_idle {
                if should_log_idle {
                    log::info!("⏸️  键鼠超时，等待截图确认空闲状态...");
                }
            } else {
                if should_log_idle {
                    log::info!("▶️  检测到用户活动，恢复正常记录");
                }
                idle_detector.reset();
            }
        }
        if should_log_idle {
            last_idle_log_time = std::time::Instant::now();
        }
        is_currently_idle = input_idle;

        // ===== 判断是否截图 =====
        // 1. 定时触发：到达配置的间隔时间（键鼠空闲期间放宽采样周期以降低 CPU/磁盘消耗）
        // 2. 应用切换触发：满足最小间隔
        let effective_interval =
            effective_screenshot_interval_secs(screenshot_interval, input_idle);
        let should_take_screenshot = if elapsed_secs >= effective_interval {
            log::debug!("定时截图触发");
            true
        } else if app_changed && elapsed_since_capture.as_millis() >= capture_min_interval_ms {
            if capture_min_interval_ms < MIN_CAPTURE_INTERVAL_MS {
                log::debug!("浏览器导航截图触发");
            } else {
                log::debug!("应用切换截图触发");
            }
            true
        } else {
            false
        };

        // 快照保留已观察但未结算的旧尾段，不能随截图请求提前推进游标。
        let observed_duration = {
            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
            if !recording_sample_is_current(&guard, generation, accounting_sample) {
                continue;
            }
            let awaiting_first_commit = last_app_name.is_none();
            let eligible = if awaiting_first_commit {
                guard.privacy_filter.check_privacy_with_private(
                    &active_window.app_name,
                    &active_window.window_title,
                    active_window.browser_url.as_deref(),
                    active_window.is_private,
                ) != work_review_core::privacy::PrivacyAction::Skip
            } else {
                last_tail_eligible
            };
            observe_active_recording_session(
                &guard,
                ActiveRecordingSession {
                    data_epoch,
                    app_name: last_app_name
                        .clone()
                        .unwrap_or_else(|| active_window.app_name.clone()),
                    window_title: last_app_window_title
                        .clone()
                        .unwrap_or_else(|| active_window.window_title.clone()),
                    browser_url: if awaiting_first_commit {
                        active_window.browser_url.clone()
                    } else {
                        last_browser_url.clone()
                    },
                    last_capture_time: if awaiting_first_commit {
                        accounting_sample.instant
                    } else {
                        last_capture_time
                    },
                    last_observed_instant: accounting_sample.instant,
                    last_observed_timestamp: accounting_sample.timestamp(),
                    is_idle: input_idle || !eligible,
                },
                awaiting_first_commit,
            )
        };

        // 保存 app_name 副本供浮动窗口检测使用（在 move 之前）
        let frontmost_app_name = active_window.app_name.clone();

        if !should_take_screenshot {
            // 冷却期间保留上次已记录的活动，下一轮仍能检测到本次切换。
            continue;
        }

        let should_refresh_browser_url = should_refresh_browser_url_before_record(
            &active_window.app_name,
            &active_window.window_title,
        );
        if claim_browser_url_probe(&mut browser_url_probe_attempted, should_refresh_browser_url) {
            let app_for_refresh = active_window.app_name.clone();
            let title_for_refresh = active_window.window_title.clone();
            if let Ok(Some(resolved_url)) = tokio::task::spawn_blocking(move || {
                monitor::resolve_browser_url_for_window(&app_for_refresh, &title_for_refresh)
            })
            .await
            {
                if active_window.browser_url.as_deref() != Some(resolved_url.as_str()) {
                    log::debug!("浏览器 URL 落库前已刷新");
                }
                active_window.browser_url = Some(resolved_url);
            }
        }

        let (privacy_action, filtered_title) = {
            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
            if active_window.browser_url.is_none() && recovered_browser_url.is_some() {
                active_window.browser_url =
                    recover_browser_url_if_allowed(&state_guard.config.privacy, || {
                        recovered_browser_url
                    });
            }
            (
                state_guard.privacy_filter.check_privacy_with_private(
                    &active_window.app_name,
                    &active_window.window_title,
                    active_window.browser_url.as_deref(),
                    active_window.is_private,
                ),
                state_guard
                    .privacy_filter
                    .filter_text(&active_window.window_title),
            )
        };

        let app_changed =
            name_changed || title_changed || last_browser_url != active_window.browser_url;
        let previous_app_name = if app_changed {
            last_app_name.clone()
        } else {
            None
        };
        let current_app_name = active_window.app_name.clone();
        let current_window_title =
            std::mem::replace(&mut active_window.window_title, filtered_title);
        let current_browser_url = active_window.browser_url.clone();

        let duration_to_record = elapsed_secs.max(1) as i64;
        let current_timestamp = accounting_sample.timestamp();
        let previous_activity_to_backfill = if app_changed {
            resolve_previous_activity_to_backfill(
                &state,
                previous_app_name.as_deref(),
                previous_browser_url.as_deref(),
                previous_window_title.as_deref(),
            )
        } else {
            None
        };
        let adjusted_duration = if last_app_name.is_none() {
            observed_duration
        } else if app_changed || !last_tail_eligible {
            0i64
        } else {
            duration_to_record
        };

        use work_review_core::privacy::PrivacyAction;
        let result: Option<work_review_core::database::Activity> = match privacy_action {
            PrivacyAction::Skip => {
                log::debug!("隐私规则：完全跳过");
                // 切到忽略应用不应吞掉上一应用的最后一段经过时间：
                // 与 Anonymize/Record 路径一致,先回补给上一活动再跳过本条
                let skip_is_confirmed_idle =
                    should_confirm_idle(input_idle, input_idle_seconds, false, false);
                let previous_effective_duration = previous_app_backfill_duration(
                    app_changed,
                    duration_to_record,
                    was_input_idle || !last_tail_eligible,
                    skip_is_confirmed_idle,
                );
                backfill_current_sample(
                    &state,
                    generation,
                    accounting_sample,
                    &mut last_capture_time,
                    previous_activity_to_backfill.as_ref(),
                    previous_app_name.as_deref(),
                    previous_window_title.as_deref(),
                    previous_browser_url.as_deref(),
                    previous_effective_duration,
                    current_timestamp,
                    &active_window.app_name,
                );
                None
            }
            PrivacyAction::Anonymize => {
                log::debug!("隐私规则：内容脱敏");
                let classification = {
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    crate::resolve_activity_classification(
                        &state_guard.config,
                        &active_window.app_name,
                        &active_window.window_title,
                        active_window.browser_url.as_deref(),
                    )
                };
                let anonymized_is_confirmed_idle =
                    should_confirm_idle(input_idle, input_idle_seconds, false, false);
                let previous_effective_duration = previous_app_backfill_duration(
                    app_changed,
                    duration_to_record,
                    was_input_idle || !last_tail_eligible,
                    anonymized_is_confirmed_idle,
                );
                let previous_backfill_succeeded = backfill_current_sample(
                    &state,
                    generation,
                    accounting_sample,
                    &mut last_capture_time,
                    previous_activity_to_backfill.as_ref(),
                    previous_app_name.as_deref(),
                    previous_window_title.as_deref(),
                    previous_browser_url.as_deref(),
                    previous_effective_duration,
                    current_timestamp,
                    &active_window.app_name,
                );
                let effective_duration = if anonymized_is_confirmed_idle {
                    log::debug!("空闲确认: 脱敏活动跳过时长记录");
                    0
                } else if app_changed
                    && previous_effective_duration > 0
                    && !previous_backfill_succeeded
                {
                    log::warn!("上一应用回补失败，改为把切换间隔记入脱敏活动");
                    duration_to_record
                } else {
                    adjusted_duration
                };

                if effective_duration <= 0 && !app_changed {
                    None
                } else {
                    let activity = work_review_core::database::Activity {
                        id: None,
                        timestamp: current_timestamp,
                        app_name: active_window.app_name,
                        window_title: "[内容已脱敏]".to_string(),
                        screenshot_path: String::new(),
                        ocr_text: None,
                        category: classification.base_category,
                        duration: effective_duration,
                        browser_url: None,
                        executable_path: active_window.executable_path,
                        semantic_category: Some(classification.semantic_category),
                        semantic_confidence: Some(i32::from(classification.confidence)),
                        screenshot_url: None,
                    };

                    // 短暂获取锁写入数据库
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    if !recording_sample_is_current(&state_guard, generation, accounting_sample) {
                        continue;
                    }
                    match insert_recording_activity(&state_guard, &activity, accounting_sample) {
                        Ok(id) => Some(work_review_core::database::Activity {
                            id: Some(id),
                            ..activity
                        }),
                        Err(e) => {
                            log::error!("保存活动记录失败: {e}");
                            None
                        }
                    }
                }
            }
            PrivacyAction::Record => {
                let (classification, config_screenshots_enabled) = {
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        crate::resolve_activity_classification(
                            &state_guard.config,
                            &active_window.app_name,
                            &active_window.window_title,
                            active_window.browser_url.as_deref(),
                        ),
                        state_guard.config.storage.screenshots_enabled,
                    )
                };
                // macOS 缺少屏幕录制权限时，仅暂停截屏但仍正常记录应用与时长，
                // 彻底避免后台循环反复触发系统“允许录制屏幕”弹窗与刷屏报错。
                let has_screen_capture_permission = screenshot::has_screen_capture_permission();
                if config_screenshots_enabled && !has_screen_capture_permission {
                    if !warned_missing_screen_capture_permission {
                        log::warn!(
                            "⚠️  屏幕录制权限尚未生效，已暂停后台截屏以避免反复弹出系统提示（仍正常记录活动时长）"
                        );
                        warned_missing_screen_capture_permission = true;
                    }
                } else if has_screen_capture_permission {
                    warned_missing_screen_capture_permission = false;
                }
                let screenshots_enabled =
                    config_screenshots_enabled && has_screen_capture_permission;
                let category = classification.base_category.clone();

                // 先检查是否有可合并的记录（在截屏之前判断，避免不必要的截图保存）
                let latest_activity = {
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(url) = active_window
                        .browser_url
                        .as_deref()
                        .filter(|url| !url.is_empty())
                    {
                        state_guard
                            .database
                            .get_latest_activity_by_app_url(&active_window.app_name, url)
                            .ok()
                            .flatten()
                    } else if work_review_core::categorize::is_browser_app(&active_window.app_name)
                        && !active_window.window_title.is_empty()
                    {
                        state_guard
                            .database
                            .get_latest_activity_by_app_title(
                                &active_window.app_name,
                                &active_window.window_title,
                            )
                            .ok()
                            .flatten()
                    } else {
                        state_guard
                            .database
                            .get_latest_activity_by_app(&active_window.app_name)
                            .ok()
                            .flatten()
                    }
                };

                // 只合并当前连续会话。切回此前使用过的应用/页面必须新建记录，
                // 否则累计 duration 配合新 timestamp 会把中间会话覆盖成重叠区间。
                let is_merge = if let Some(ref latest) = latest_activity {
                    let mut merge = should_merge_contiguous_activity(
                        app_changed,
                        &active_window.app_name,
                        current_timestamp,
                        latest.timestamp,
                    ) && should_merge_observed_tail(
                        latest.timestamp,
                        current_timestamp,
                        adjusted_duration,
                    );

                    // 如果由于某种原因 browser_url 获取失败，但它确实是一个浏览器
                    // 我们必须更严格地判断合并条件，否则不同标签页的切换会被错误合并。
                    if merge
                        && active_window.browser_url.is_none()
                        && work_review_core::categorize::is_browser_app(&active_window.app_name)
                        && (latest.window_title != active_window.window_title
                            || latest.browser_url.is_some())
                    {
                        merge = false;
                    }

                    merge
                } else {
                    false
                };

                // 新建与合并共用 OCR 冷却，窗口切换仍保留截图。
                // ponytail: 冷却期内的短活动可能没有 OCR；需要逐条索引时再加有界后台队列。
                let should_run_ocr = screenshots_enabled
                    && should_run_ocr(
                        last_ocr_time.map(|last| last.elapsed()),
                        screenshot_interval,
                    );

                if is_merge {
                    // === 合并路径：内存中先算 dHash 判重复，不写删归档 JPEG；仅画面变化且需 OCR 时写 PNG ===
                    let latest = latest_activity.unwrap();
                    let latest_id = match latest.id {
                        Some(id) => id,
                        None => {
                            log::error!("合并活动记录缺少 id，跳过");
                            continue;
                        }
                    };
                    let previous_screenshot_path = latest.screenshot_path.clone();

                    // 只有开启截图且（需要做空闲画面确认 OR 需要 OCR）时才抓屏
                    let last_merge_hash =
                        merge_screenshot_hash.load(std::sync::atomic::Ordering::Relaxed);
                    let merge_capture = if screenshots_enabled && (input_idle || should_run_ocr) {
                        match capture_merge_ocr_for_window(
                            &state,
                            &active_window,
                            accounting_sample,
                            generation,
                            last_merge_hash,
                            should_run_ocr,
                        )
                        .await
                        {
                            Ok(result) => Some(result),
                            Err(RecordingCaptureError::Cancelled) => continue,
                            Err(RecordingCaptureError::Failed(error)) => {
                                log::warn!("合并截图失败，仅记录活动时长: {error}");
                                None
                            }
                        }
                    } else {
                        None
                    };

                    // ===== 空闲检测第二阶段：复用内存 dHash（零磁盘重解码） =====
                    let screenshot_idle = if input_idle {
                        if let Some(ref captured) = merge_capture {
                            idle_detector.confirm_idle_with_hash(captured.image_hash)
                        } else {
                            false
                        }
                    } else {
                        idle_detector.reset();
                        false
                    };
                    if input_idle && screenshot_idle && screenshots_enabled {
                        log::debug!(
                            "键鼠超时且画面静止，但未到硬超时，保留时长等待键鼠恢复 (idle_secs={input_idle_seconds})"
                        );
                    }
                    let is_confirmed_idle = should_confirm_idle(
                        input_idle,
                        input_idle_seconds,
                        screenshots_enabled && merge_capture.is_some(),
                        screenshot_idle,
                    );
                    let previous_effective_duration = previous_app_backfill_duration(
                        app_changed,
                        duration_to_record,
                        was_input_idle || !last_tail_eligible,
                        is_confirmed_idle,
                    );
                    backfill_current_sample(
                        &state,
                        generation,
                        accounting_sample,
                        &mut last_capture_time,
                        previous_activity_to_backfill.as_ref(),
                        previous_app_name.as_deref(),
                        previous_window_title.as_deref(),
                        previous_browser_url.as_deref(),
                        previous_effective_duration,
                        current_timestamp,
                        &active_window.app_name,
                    );

                    let effective_duration = if is_confirmed_idle {
                        log::debug!("空闲确认: 跳过本次时长记录");
                        0
                    } else {
                        adjusted_duration
                    };

                    let persisted_screenshot_path = previous_screenshot_path.clone();
                    let mut persisted_duration = latest.duration;

                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    if !recording_sample_is_current(&state_guard, generation, accounting_sample) {
                        if let Some(ref captured) = merge_capture {
                            discard_merge_capture(captured);
                        }
                        continue;
                    }
                    if should_persist_merge_update(effective_duration) {
                        match merge_recording_activity(
                            &state_guard,
                            latest_id,
                            effective_duration,
                            &previous_screenshot_path,
                            accounting_sample,
                            active_window.browser_url.as_deref(),
                        ) {
                            Ok(_) => {
                                persisted_duration += effective_duration;
                                log::info!(
                                    "合并成功: id={latest_id}, 新时长={}s",
                                    latest.duration + effective_duration
                                );
                            }
                            Err(e) => {
                                log::error!("合并活动记录失败: {e}");
                                if let Some(ref captured) = merge_capture {
                                    discard_merge_capture(captured);
                                }
                                continue;
                            }
                        }
                    }

                    let data_epoch = state_guard.data_epoch;
                    let data_dir_clone = state_guard.data_dir.clone();
                    drop(state_guard);

                    // 仅在内存 dHash 判定画面确实变化并写出 OCR 源图时，才触发异步 OCR
                    if let Some(captured) = merge_capture {
                        merge_screenshot_hash
                            .store(captured.image_hash, std::sync::atomic::Ordering::Relaxed);
                        if let Some(ocr_temp_path) = captured.ocr_source_path {
                            last_ocr_time = Some(std::time::Instant::now());
                            let state_clone = state.clone();
                            let ocr_sem = ocr_semaphore.clone();

                            tokio::spawn(async move {
                                let _permit = match ocr_sem.try_acquire_owned() {
                                    Ok(p) => p,
                                    Err(_) => {
                                        log::debug!("OCR 并发已满，跳过合并路径 OCR");
                                        let _ = std::fs::remove_file(&ocr_temp_path);
                                        return;
                                    }
                                };

                                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                                if !recording_data_is_current(
                                    &state_clone.lock().unwrap_or_else(|e| e.into_inner()),
                                    data_epoch,
                                ) {
                                    let _ = std::fs::remove_file(&ocr_temp_path);
                                    return;
                                }

                                let data_dir_for_ocr = data_dir_clone.clone();
                                let ocr_source_path = ocr_temp_path.clone();
                                let ocr_outcome = tokio::task::spawn_blocking(move || {
                                    let ocr_service = ocr::OcrService::new(&data_dir_for_ocr);
                                    ocr_service.extract_text(&ocr_source_path)
                                })
                                .await;
                                match ocr_outcome {
                                    Ok(Ok(Some(ocr_result))) => {
                                        if !ocr_result.text.is_empty() {
                                            if let Ok(state_guard) = state_clone.lock() {
                                                if !recording_data_is_current(
                                                    &state_guard,
                                                    data_epoch,
                                                ) {
                                                    let _ = std::fs::remove_file(&ocr_temp_path);
                                                    return;
                                                }
                                                if let Err(error) = append_recording_ocr(
                                                    &state_guard,
                                                    data_epoch,
                                                    latest_id,
                                                    &ocr_result.text,
                                                ) {
                                                    log::warn!(
                                                        "保存 OCR 与网站分类失败(合并): {error}"
                                                    );
                                                }
                                                log::info!(
                                                    "OCR 完成(合并): 活动 {} 识别到 {} 个字符",
                                                    latest_id,
                                                    ocr_result.text.len()
                                                );
                                            }
                                        }
                                    }
                                    Ok(_) => {}
                                    Err(e) => {
                                        log::warn!("OCR 后台任务执行失败(合并): {e}");
                                    }
                                }

                                let _ = std::fs::remove_file(&ocr_temp_path);
                            });
                        }
                    }

                    Some(work_review_core::database::Activity {
                        id: Some(latest_id),
                        timestamp: current_timestamp,
                        app_name: active_window.app_name.clone(),
                        window_title: active_window.window_title,
                        screenshot_path: persisted_screenshot_path,
                        ocr_text: None,
                        category,
                        duration: persisted_duration,
                        browser_url: active_window.browser_url,
                        executable_path: active_window.executable_path,
                        semantic_category: Some(classification.semantic_category.clone()),
                        semantic_confidence: Some(i32::from(classification.confidence)),
                        screenshot_url: None,
                    })
                } else {
                    // === 新建路径：正常截屏并保存（仅在需要 OCR 时编码 PNG，内存复用 dHash） ===
                    let screenshot_result = if screenshots_enabled {
                        match capture_screenshot_for_window_with_options(
                            &state,
                            &active_window,
                            accounting_sample,
                            generation,
                            should_run_ocr,
                        )
                        .await
                        {
                            Ok(result) => Some(result),
                            Err(RecordingCaptureError::Cancelled) => continue,
                            Err(RecordingCaptureError::Failed(error)) => {
                                log::warn!("截图失败，降级为无截图活动: {error}");
                                None
                            }
                        }
                    } else {
                        None
                    };
                    if let Some(screenshot_result) = screenshot_result {
                        // ===== 空闲检测第二阶段：直接复用采集阶段计算的 dHash =====
                        let screenshot_idle = if input_idle {
                            let hash = screenshot_result.image_hash.unwrap_or_else(|| {
                                screenshot::ScreenshotService::calculate_image_hash(
                                    &screenshot_result.path,
                                )
                                .unwrap_or(0)
                            });
                            idle_detector.confirm_idle_with_hash(hash)
                        } else {
                            idle_detector.reset();
                            false
                        };
                        let is_confirmed_idle = should_confirm_idle(
                            input_idle,
                            input_idle_seconds,
                            screenshots_enabled,
                            screenshot_idle,
                        );
                        let previous_effective_duration = previous_app_backfill_duration(
                            app_changed,
                            duration_to_record,
                            was_input_idle || !last_tail_eligible,
                            is_confirmed_idle,
                        );
                        let previous_backfill_succeeded = backfill_current_sample(
                            &state,
                            generation,
                            accounting_sample,
                            &mut last_capture_time,
                            previous_activity_to_backfill.as_ref(),
                            previous_app_name.as_deref(),
                            previous_window_title.as_deref(),
                            previous_browser_url.as_deref(),
                            previous_effective_duration,
                            current_timestamp,
                            &active_window.app_name,
                        );

                        // 如果确认空闲，跳过时长记录（但仍创建活动记录以保持截图）
                        let effective_duration = if is_confirmed_idle {
                            log::debug!("空闲确认: 新活动时长设为 0");
                            0
                        } else if app_changed
                            && previous_effective_duration > 0
                            && !previous_backfill_succeeded
                        {
                            log::warn!("上一应用回补失败，改为把切换间隔记入当前活动");
                            duration_to_record
                        } else {
                            adjusted_duration
                        };

                        let (
                            relative_path,
                            archive_path,
                            ocr_input_path,
                            temporary_ocr_source_path,
                        ) = {
                            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            (
                                state_guard
                                    .screenshot_service
                                    .get_relative_path(&screenshot_result.path),
                                screenshot_result.path.clone(),
                                screenshot_result
                                    .ocr_source_path
                                    .clone()
                                    .unwrap_or_else(|| screenshot_result.path.clone()),
                                screenshot_result
                                    .ocr_source_path
                                    .clone()
                                    .filter(|path| path != &screenshot_result.path),
                            )
                        };

                        let activity = work_review_core::database::Activity {
                            id: None,
                            timestamp: current_timestamp,
                            app_name: active_window.app_name.clone(),
                            window_title: active_window.window_title,
                            screenshot_path: relative_path.clone(),
                            ocr_text: None,
                            category,
                            duration: effective_duration,
                            browser_url: active_window.browser_url,
                            executable_path: active_window.executable_path,
                            semantic_category: Some(classification.semantic_category.clone()),
                            semantic_confidence: Some(i32::from(classification.confidence)),
                            screenshot_url: None,
                        };

                        let inserted = {
                            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            if !recording_sample_is_current(
                                &state_guard,
                                generation,
                                accounting_sample,
                            ) {
                                discard_screenshot(&screenshot_result);
                                continue;
                            }
                            insert_recording_activity(&state_guard, &activity, accounting_sample)
                                .map(|id| {
                                    (
                                        id,
                                        state_guard.data_epoch,
                                        state_guard.data_dir.clone(),
                                        state_guard.config.remote_storage.clone(),
                                    )
                                })
                        };

                        match inserted {
                            Ok((activity_id, data_epoch, data_dir_clone, remote_cfg)) => {
                                log::info!("新建活动: id={activity_id}");

                                // 异步 OCR（新建活动的截图已保存，不删除）
                                if should_run_ocr {
                                    last_ocr_time = Some(std::time::Instant::now());
                                }
                                let state_clone = state.clone();
                                let ocr_sem = ocr_semaphore.clone();
                                tokio::spawn(async move {
                                    if !should_run_ocr {
                                        if let Some(temp_path) = temporary_ocr_source_path {
                                            let _ = std::fs::remove_file(temp_path);
                                        }
                                        return;
                                    }

                                    // 非阻塞获取 permit，满载时跳过 OCR
                                    let _permit = match ocr_sem.try_acquire_owned() {
                                        Ok(p) => p,
                                        Err(_) => {
                                            log::debug!("OCR 并发已满，跳过新建路径 OCR");
                                            if let Some(temp_path) =
                                                temporary_ocr_source_path.clone()
                                            {
                                                let _ = std::fs::remove_file(&temp_path);
                                            }
                                            return;
                                        }
                                    };

                                    tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;

                                    if !recording_data_is_current(
                                        &state_clone.lock().unwrap_or_else(|e| e.into_inner()),
                                        data_epoch,
                                    ) {
                                        if let Some(ref temp_path) = temporary_ocr_source_path {
                                            let _ = std::fs::remove_file(temp_path);
                                        }
                                        return;
                                    }

                                    // OCR 是阻塞调用，放入 spawn_blocking 避免阻塞异步运行时
                                    let data_dir_for_ocr = data_dir_clone.clone();
                                    let ocr_source_path = ocr_input_path.clone();
                                    let ocr_outcome = tokio::task::spawn_blocking(move || {
                                        let ocr_service = ocr::OcrService::new(&data_dir_for_ocr);
                                        ocr_service.extract_text(&ocr_source_path)
                                    })
                                    .await;

                                    match ocr_outcome {
                                        Ok(Ok(Some(ocr_result))) => {
                                            if !ocr_result.text.is_empty() {
                                                if let Ok(state_guard) = state_clone.lock() {
                                                    if !recording_data_is_current(
                                                        &state_guard,
                                                        data_epoch,
                                                    ) {
                                                        if let Some(ref temp_path) =
                                                            temporary_ocr_source_path
                                                        {
                                                            let _ = std::fs::remove_file(temp_path);
                                                        }
                                                        return;
                                                    }
                                                    if let Err(error) = append_recording_ocr(
                                                        &state_guard,
                                                        data_epoch,
                                                        activity_id,
                                                        &ocr_result.text,
                                                    ) {
                                                        log::warn!("保存 OCR 与网站分类失败(新建): {error}");
                                                    }
                                                    log::info!(
                                                        "OCR 完成(新建): 活动 {} 识别到 {} 个字符",
                                                        activity_id,
                                                        ocr_result.text.len()
                                                    );
                                                }
                                            }
                                        }
                                        Ok(_) => {}
                                        Err(e) => {
                                            log::warn!("OCR 后台任务执行失败(新建): {e}");
                                        }
                                    }

                                    if let Some(temp_path) = temporary_ocr_source_path {
                                        let _ = std::fs::remove_file(&temp_path);
                                    }
                                });

                                // 异步远程上传截图
                                {
                                    if remote_cfg.provider
                                        != work_review_core::config::RemoteStorageProvider::None
                                    {
                                        let st = state.clone();
                                        let ap = archive_path.clone();
                                        let rp = relative_path.clone();
                                        tokio::spawn(async move {
                                            let snapshot_state = st.clone();
                                            let snapshot = tokio::task::spawn_blocking(move || {
                                                read_recording_screenshot_bytes(
                                                    &snapshot_state,
                                                    data_epoch,
                                                    &ap,
                                                )
                                            })
                                            .await;
                                            let file_bytes = match snapshot {
                                                Ok(Ok(Some(bytes))) => bytes,
                                                Ok(Ok(None)) => return,
                                                Ok(Err(e)) => {
                                                    log::warn!("读取实时上传截图失败: {e}");
                                                    return;
                                                }
                                                Err(e) => {
                                                    log::warn!("读取实时上传截图任务异常: {e}");
                                                    return;
                                                }
                                            };
                                            match remote_upload::upload_screenshot_bytes(
                                                &st,
                                                data_epoch,
                                                activity_id,
                                                &remote_cfg,
                                                &file_bytes,
                                                &rp,
                                            )
                                            .await
                                            {
                                                Ok(url) => {
                                                    if let Ok(g) = st.lock() {
                                                        if remote_upload::check_screenshot_upload(
                                                            &g,
                                                            data_epoch,
                                                            activity_id,
                                                            &remote_cfg,
                                                            &rp.replace('\\', "/"),
                                                        )
                                                        .is_ok()
                                                        {
                                                            let _ = save_recording_screenshot_url(
                                                                &g,
                                                                data_epoch,
                                                                activity_id,
                                                                &url,
                                                            );
                                                        }
                                                    }
                                                }
                                                Err(e) => log::warn!("远程上传失败: {e}"),
                                            }
                                        });
                                    }
                                }

                                Some(work_review_core::database::Activity {
                                    id: Some(activity_id),
                                    ..activity
                                })
                            }
                            Err(e) => {
                                log::error!("保存活动记录失败: {e}");
                                discard_screenshot(&screenshot_result);
                                None
                            }
                        }
                    } else {
                        let is_confirmed_idle =
                            should_confirm_idle(input_idle, input_idle_seconds, false, false);
                        let previous_effective_duration = previous_app_backfill_duration(
                            app_changed,
                            duration_to_record,
                            was_input_idle || !last_tail_eligible,
                            is_confirmed_idle,
                        );
                        let previous_backfill_succeeded = backfill_current_sample(
                            &state,
                            generation,
                            accounting_sample,
                            &mut last_capture_time,
                            previous_activity_to_backfill.as_ref(),
                            previous_app_name.as_deref(),
                            previous_window_title.as_deref(),
                            previous_browser_url.as_deref(),
                            previous_effective_duration,
                            current_timestamp,
                            &active_window.app_name,
                        );
                        let effective_duration = if is_confirmed_idle {
                            log::debug!("关闭截图后按输入空闲判定，新活动时长设为 0");
                            0
                        } else if app_changed
                            && previous_effective_duration > 0
                            && !previous_backfill_succeeded
                        {
                            log::warn!("上一应用回补失败，改为把切换间隔记入当前活动");
                            duration_to_record
                        } else {
                            adjusted_duration
                        };

                        let activity = work_review_core::database::Activity {
                            id: None,
                            timestamp: current_timestamp,
                            app_name: active_window.app_name.clone(),
                            window_title: active_window.window_title,
                            screenshot_path: String::new(),
                            ocr_text: None,
                            category,
                            duration: effective_duration,
                            browser_url: active_window.browser_url,
                            executable_path: active_window.executable_path,
                            semantic_category: Some(classification.semantic_category.clone()),
                            semantic_confidence: Some(i32::from(classification.confidence)),
                            screenshot_url: None,
                        };

                        let inserted = {
                            let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            if !recording_sample_is_current(
                                &state_guard,
                                generation,
                                accounting_sample,
                            ) {
                                continue;
                            }
                            insert_recording_activity(&state_guard, &activity, accounting_sample)
                        };

                        match inserted {
                            Ok(activity_id) => {
                                log::info!("新建无截图活动: id={activity_id}");
                                Some(work_review_core::database::Activity {
                                    id: Some(activity_id),
                                    ..activity
                                })
                            }
                            Err(e) => {
                                log::error!("保存无截图活动记录失败: {e}");
                                None
                            }
                        }
                    }
                }
            }
        };

        if result.is_some() || privacy_action == PrivacyAction::Skip || input_idle {
            last_app_name = Some(current_app_name);
            last_app_window_title = Some(current_window_title);
            last_browser_url = current_browser_url;
            last_capture_time = accounting_sample.instant;
            last_tail_eligible = privacy_action != PrivacyAction::Skip;
        }

        // 发送事件到前端
        if let Some(activity) = result {
            if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
                let _ = window.emit("screenshot-taken", &activity);
            }
        }

        if !activity_clock::Sample::now().follows(accounting_sample) {
            overlay_sessions.clear();
            continue;
        }

        // ===== 浮动窗口（PiP 画中画）检测 =====
        // 检测 layer > 0 的浮动窗口（如视频小窗），为它们记录使用时长
        // 浮动窗口不截图（截图已由主活动管理），仅记录时长
        // ponytail: 按截图周期采样，短于一个周期的浮窗不估算时长；需要精确计时再独立高频采样。
        let overlay_windows = monitor::get_overlay_windows(&frontmost_app_name);
        let observed_at = std::time::Instant::now();
        let mut next_overlay_sessions = std::collections::HashMap::new();
        for ow in &overlay_windows {
            // 同一应用可能有多个不相邻的浮窗，每轮只能计时一次。
            if next_overlay_sessions.contains_key(&ow.app_name) {
                continue;
            }
            // 隐私检查
            let ow_privacy = {
                let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                state_guard
                    .privacy_filter
                    .check_privacy(&ow.app_name, &ow.window_title)
            };

            if ow_privacy == work_review_core::privacy::PrivacyAction::Skip {
                log::debug!("浮动窗口跳过(隐私)");
                continue;
            }

            let overlay_is_confirmed_idle =
                should_confirm_idle(input_idle, input_idle_seconds, false, false);
            if overlay_is_confirmed_idle {
                log::debug!("浮动窗口空闲确认，跳过时长记录");
                continue;
            }

            let classification = {
                let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                crate::resolve_activity_classification(
                    &state_guard.config,
                    &ow.app_name,
                    &ow.window_title,
                    ow.browser_url.as_deref(),
                )
            };
            let ow_category = classification.base_category.clone();
            let current_ts = chrono::Local::now().timestamp();

            // 查找该应用的最近活动记录，尝试合并
            let latest = {
                let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                state_guard
                    .database
                    .get_latest_activity_by_app(&ow.app_name)
                    .ok()
                    .flatten()
            };

            let increment = latest.as_ref().and_then(|activity| {
                overlay_session_increment(
                    overlay_sessions.get(&ow.app_name).copied(),
                    activity,
                    observed_at,
                    current_ts,
                )
            });

            if let Some((ow_duration, accounted_at)) = increment {
                let act = latest.unwrap();
                if let Some(act_id) = act.id {
                    if ow_duration == 0 {
                        next_overlay_sessions.insert(ow.app_name.clone(), (act_id, accounted_at));
                        continue;
                    }
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    if !recording_sample_is_current(&state_guard, generation, accounting_sample) {
                        continue 'recording;
                    }
                    match state_guard.database.merge_activity(
                        act_id,
                        ow_duration,
                        None,
                        &act.screenshot_path,
                        current_ts,
                        None,
                    ) {
                        Ok(_) => {
                            next_overlay_sessions
                                .insert(ow.app_name.clone(), (act_id, accounted_at));
                            log::info!(
                                "浮动窗口合并: id={act_id}, +{ow_duration}s, 总{}s",
                                act.duration + ow_duration
                            );
                        }
                        Err(e) => log::error!("浮动窗口合并失败: {e}"),
                    }
                }
            } else {
                // 首次观察不能反推浮窗何时出现，先以 0 秒创建连续会话。
                let ow_duration = 0;
                let ow_title = if ow_privacy == work_review_core::privacy::PrivacyAction::Anonymize
                {
                    "[内容已脱敏]".to_string()
                } else {
                    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    state_guard.privacy_filter.filter_text(&ow.window_title)
                };

                let activity = work_review_core::database::Activity {
                    id: None,
                    timestamp: current_ts,
                    app_name: ow.app_name.clone(),
                    window_title: ow_title,
                    screenshot_path: String::new(),
                    ocr_text: None,
                    category: ow_category,
                    duration: ow_duration,
                    browser_url: None,
                    executable_path: ow.executable_path.clone(),
                    semantic_category: Some(classification.semantic_category),
                    semantic_confidence: Some(i32::from(classification.confidence)),
                    screenshot_url: None,
                };

                let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if !recording_sample_is_current(&state_guard, generation, accounting_sample) {
                    continue 'recording;
                }
                match state_guard.database.insert_activity(&activity) {
                    Ok(id) => {
                        next_overlay_sessions.insert(ow.app_name.clone(), (id, observed_at));
                        log::info!("浮动窗口新建: id={id}, {ow_duration}s");
                    }
                    Err(e) => log::error!("浮动窗口记录失败: {e}"),
                }
            }
        }
        overlay_sessions = next_overlay_sessions;
    }
}

#[cfg(test)]
pub(crate) mod recording_continuity_tests {
    use super::*;
    use std::path::Path;
    use std::sync::mpsc;
    use work_review_core::config::{AppConfig, AppPrivacyRule, ConfigLoadStatus, PrivacyLevel};
    use work_review_core::database::{Activity, Database};
    use work_review_core::privacy::PrivacyFilter;

    static SESSION_TEST_LOCK: Mutex<()> = Mutex::new(());

    pub(crate) fn test_state() -> Arc<Mutex<AppState>> {
        let config = AppConfig::default();
        let data_dir =
            std::env::temp_dir().join(format!("recording-continuity-{}", uuid::Uuid::new_v4()));
        Arc::new(Mutex::new(AppState {
            config_load_status: ConfigLoadStatus::Loaded,
            database: Database::new(Path::new(":memory:")).unwrap(),
            data_epoch: 0,
            privacy_filter: PrivacyFilter::from_config(&config.privacy),
            screenshot_service: ScreenshotService::new(&data_dir, &config.storage),
            storage_manager: crate::storage::StorageManager::new(&data_dir, config.storage.clone()),
            config,
            config_path: data_dir.join("config.json"),
            data_dir,
            is_recording: true,
            is_paused: false,
            is_data_maintenance: false,
            pause_until: None,
            avatar_state: crate::avatar_engine::default_avatar_state(),
            avatar_generating_report: false,
            generating_report: false,
            localhost_api_runtime: Default::default(),
            telegram_bot_runtime: Default::default(),
            wecom_bot_runtime: Default::default(),
            cached_active_window: None,
        }))
    }

    fn activity(timestamp: i64) -> Activity {
        Activity {
            id: None,
            timestamp,
            app_name: "SyntheticEditor".into(),
            window_title: "synthetic work".into(),
            screenshot_path: String::new(),
            ocr_text: None,
            category: "development".into(),
            duration: 10,
            browser_url: None,
            executable_path: None,
            semantic_category: None,
            semantic_confidence: None,
            screenshot_url: None,
        }
    }

    fn seed_tail(
        state: &Arc<Mutex<AppState>>,
        seconds: u64,
    ) -> (i64, activity_clock::Sample, ActiveRecordingSession) {
        let sample = activity_clock::Sample::now();
        let guard = state.lock().unwrap();
        let row = activity(sample.timestamp() - seconds as i64);
        let id = guard.database.insert_activity(&row).unwrap();
        let session = ActiveRecordingSession {
            data_epoch: guard.data_epoch,
            app_name: row.app_name,
            window_title: row.window_title,
            browser_url: None,
            last_capture_time: sample.instant - Duration::from_secs(seconds),
            last_observed_instant: sample.instant,
            last_observed_timestamp: sample.timestamp(),
            is_idle: false,
        };
        (id, sample, session)
    }

    fn pause(state: &Arc<Mutex<AppState>>, resume: bool) {
        let mut guard = state.lock().unwrap();
        guard.is_paused = true;
        guard.screenshot_service.cancel_pending_captures();
        if resume {
            guard.is_paused = false;
        }
    }

    fn reset_tail(
        state: &Arc<Mutex<AppState>>,
        session: &ActiveRecordingSession,
        now: std::time::Instant,
    ) {
        let mut name = Some(session.app_name.clone());
        let mut title = Some(session.window_title.clone());
        let mut url = session.browser_url.clone();
        let mut cursor = session.last_capture_time;
        let mut overlays =
            std::collections::HashMap::from([("SyntheticOverlay".into(), (1, cursor))]);
        flush_observed_tail_and_reset(
            state,
            &mut name,
            &mut title,
            &mut url,
            &mut cursor,
            &mut overlays,
            "synthetic boundary",
            now,
        );
        assert!(name.is_none() && title.is_none() && url.is_none() && overlays.is_empty());
        assert_eq!(cursor, now);
    }

    #[test]
    fn cancelled_capture_preserves_observed_tail_and_fast_resume_settles_it_once() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        for resume in [false, true] {
            let state = test_state();
            let (id, sample, session) = seed_tail(&state, 20);
            update_active_recording_session_snapshot(Some(session.clone()));
            let generation = state
                .lock()
                .unwrap()
                .screenshot_service
                .capture_generation();
            pause(&state, resume);
            let current = recording_sample_is_current(&state.lock().unwrap(), generation, sample);
            assert!(matches!(
                finish_recording_capture::<()>(Ok(Some(())), current, |_| {}),
                Err(RecordingCaptureError::Cancelled)
            ));
            reset_tail(&state, &session, sample.instant + Duration::from_secs(3600));
            reset_tail(&state, &session, sample.instant + Duration::from_secs(7200));
            flush_active_recording_session_on_exit(&state);
            let row = state
                .lock()
                .unwrap()
                .database
                .get_activity_by_id(id)
                .unwrap()
                .unwrap();
            assert_eq!((row.duration, row.timestamp), (30, sample.timestamp()));
        }
    }

    #[test]
    fn first_inflight_capture_keeps_only_continuously_observed_time() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let sample = activity_clock::Sample::now();
        let mut session = ActiveRecordingSession {
            data_epoch: 0,
            app_name: "SyntheticFirstApp".into(),
            window_title: "synthetic first window".into(),
            browser_url: None,
            last_capture_time: sample.instant - Duration::from_secs(3),
            last_observed_instant: sample.instant - Duration::from_secs(3),
            last_observed_timestamp: sample.timestamp() - 3,
            is_idle: false,
        };
        update_active_recording_session_snapshot(None);
        {
            let guard = state.lock().unwrap();
            assert_eq!(
                observe_active_recording_session(&guard, session.clone(), true),
                0
            );
            session.last_capture_time = sample.instant;
            session.last_observed_instant = sample.instant;
            session.last_observed_timestamp = sample.timestamp();
            assert_eq!(
                observe_active_recording_session(&guard, session.clone(), true),
                3
            );
        }
        pause(&state, true);
        reset_tail(&state, &session, sample.instant + Duration::from_secs(3600));
        let row = state
            .lock()
            .unwrap()
            .database
            .get_latest_activity_by_app("SyntheticFirstApp")
            .unwrap()
            .unwrap();
        assert_eq!((row.duration, row.timestamp), (3, sample.timestamp()));
        assert!(row.screenshot_path.is_empty());
    }

    #[test]
    fn newly_ignored_history_is_consumed_without_fallback_to_the_next_app() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let (id, sample, session) = seed_tail(&state, 20);
        update_active_recording_session_snapshot(Some(session.clone()));
        let generation = {
            let mut guard = state.lock().unwrap();
            guard.config.privacy.app_rules.push(AppPrivacyRule {
                app_name: session.app_name.clone(),
                level: PrivacyLevel::Ignored,
            });
            guard.privacy_filter = PrivacyFilter::from_config(&guard.config.privacy);
            guard.screenshot_service.capture_generation()
        };
        let mut cursor = session.last_capture_time;
        assert!(backfill_current_sample(
            &state,
            generation,
            sample,
            &mut cursor,
            None,
            Some(&session.app_name),
            Some(&session.window_title),
            None,
            20,
            sample.timestamp(),
            "NextSyntheticApp"
        ));
        pause(&state, false);
        reset_tail(&state, &session, sample.instant);
        assert_eq!(
            state
                .lock()
                .unwrap()
                .database
                .get_activity_by_id(id)
                .unwrap()
                .unwrap()
                .duration,
            10
        );
    }

    #[test]
    fn 回补不能移走已清理时段之前的记录或把上日截图合并到今天() {
        use chrono::TimeZone;
        let midnight = chrono::Local
            .with_ymd_and_hms(2026, 8, 5, 0, 0, 0)
            .earliest()
            .unwrap()
            .timestamp();
        assert!(!should_merge_contiguous_activity(
            false,
            "Code",
            midnight + 10,
            midnight - 10
        ));
        for (previous, now) in [
            (midnight - 10, midnight + 10),
            (midnight + 100, midnight + 300),
        ] {
            let state = test_state();
            let guard = state.lock().unwrap();
            let mut row = activity(previous);
            row.screenshot_path = "screenshots/2026-08-04/235950_000.jpg".into();
            let id = guard.database.insert_activity(&row).unwrap();
            row.id = Some(id);
            let next = persist_previous_activity_backfill(
                &guard.database,
                &guard.config,
                &guard.privacy_filter,
                Some(&row),
                Some(&row.app_name),
                Some(&row.window_title),
                None,
                20,
                now,
                "Next",
            )
            .unwrap();
            assert_ne!(next, id);
            assert_eq!(
                guard
                    .database
                    .get_activity_by_id(id)
                    .unwrap()
                    .unwrap()
                    .timestamp,
                previous
            );
            let tail = guard.database.get_activity_by_id(next).unwrap().unwrap();
            assert_eq!((tail.timestamp, tail.duration), (now, 20));
            assert!(tail.screenshot_path.is_empty());
        }
    }

    #[test]
    fn zero_idle_and_ignored_tails_are_not_persisted() {
        for mode in ["zero", "idle", "ignored"] {
            let state = test_state();
            let (id, _, mut session) = seed_tail(&state, if mode == "zero" { 0 } else { 20 });
            let mut guard = state.lock().unwrap();
            if mode == "idle" {
                session.is_idle = true;
            }
            if mode == "ignored" {
                guard.config.privacy.app_rules.push(AppPrivacyRule {
                    app_name: session.app_name.clone(),
                    level: PrivacyLevel::Ignored,
                });
                guard.privacy_filter = PrivacyFilter::from_config(&guard.config.privacy);
            }
            assert_eq!(persist_observed_tail(&guard, &session, "pause"), None);
            assert_eq!(
                guard
                    .database
                    .get_activity_by_id(id)
                    .unwrap()
                    .unwrap()
                    .duration,
                10
            );
        }
    }

    #[test]
    fn power_gap_settles_only_previously_observed_time() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let (id, sample, session) = seed_tail(&state, 20);
        update_active_recording_session_snapshot(Some(session.clone()));
        let mut resumed = sample;
        resumed.instant += Duration::from_secs(8 * 3600);
        assert!(!resumed.follows(sample));
        reset_tail(&state, &session, resumed.instant);
        let row = state
            .lock()
            .unwrap()
            .database
            .get_activity_by_id(id)
            .unwrap()
            .unwrap();
        assert_eq!((row.duration, row.timestamp), (30, sample.timestamp()));
    }

    #[test]
    fn successful_backfill_or_merge_is_not_settled_again_after_cancellation() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        for merge in [false, true] {
            let state = test_state();
            let (id, sample, session) = seed_tail(&state, 20);
            update_active_recording_session_snapshot(Some(session.clone()));
            if merge {
                let guard = state.lock().unwrap();
                merge_recording_activity(&guard, id, 20, "", sample, None).unwrap();
            } else {
                let previous = state
                    .lock()
                    .unwrap()
                    .database
                    .get_activity_by_id(id)
                    .unwrap()
                    .unwrap();
                let generation = state
                    .lock()
                    .unwrap()
                    .screenshot_service
                    .capture_generation();
                let mut cursor = session.last_capture_time;
                assert!(backfill_current_sample(
                    &state,
                    generation,
                    sample,
                    &mut cursor,
                    Some(&previous),
                    Some(&session.app_name),
                    Some(&session.window_title),
                    None,
                    20,
                    sample.timestamp(),
                    "NextSyntheticApp"
                ));
                assert_eq!(cursor, sample.instant);
            }
            pause(&state, true);
            reset_tail(&state, &session, sample.instant + Duration::from_secs(60));
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .database
                    .get_activity_by_id(id)
                    .unwrap()
                    .unwrap()
                    .duration,
                30
            );
        }
    }

    #[test]
    fn maintenance_discards_old_tail_even_when_replacement_database_reuses_id() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let (old_id, sample, session) = seed_tail(&state, 20);
        update_active_recording_session_snapshot(Some(session.clone()));
        let old_db = {
            let mut guard = state.lock().unwrap();
            guard.data_epoch += 1;
            guard.is_paused = true;
            guard.screenshot_service.cancel_pending_captures();
            let old = std::mem::replace(
                &mut guard.database,
                Database::new(Path::new(":memory:")).unwrap(),
            );
            assert_eq!(
                guard
                    .database
                    .insert_activity(&activity(sample.timestamp() - 20))
                    .unwrap(),
                old_id
            );
            old
        };
        reset_tail(&state, &session, sample.instant);
        assert_eq!(
            state
                .lock()
                .unwrap()
                .database
                .get_activity_by_id(old_id)
                .unwrap()
                .unwrap()
                .duration,
            10
        );
        assert_eq!(
            old_db.get_activity_by_id(old_id).unwrap().unwrap().duration,
            10
        );
    }

    #[test]
    fn committed_ocr_and_url_survive_pause_but_never_cross_data_epoch() {
        for maintenance in [false, true] {
            let state = test_state();
            let (id, _, _) = seed_tail(&state, 0);
            let (generation, epoch) = {
                let guard = state.lock().unwrap();
                (
                    guard.screenshot_service.capture_generation(),
                    guard.data_epoch,
                )
            };
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let task_state = state.clone();
            let worker = std::thread::spawn(move || {
                assert!(recording_data_is_current(
                    &task_state.lock().unwrap(),
                    epoch
                ));
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                let guard = task_state.lock().unwrap();
                let ocr = append_recording_ocr(&guard, epoch, id, "SYNTHETIC_OCR").unwrap();
                let url = save_recording_screenshot_url(
                    &guard,
                    epoch,
                    id,
                    "https://example.test/synthetic.jpg",
                )
                .unwrap();
                (ocr, url)
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            pause(&state, false);
            {
                let mut guard = state.lock().unwrap();
                assert!(!recording_generation_is_current(&guard, generation));
                assert!(
                    recording_data_is_current(&guard, epoch),
                    "a committed job may also start while paused"
                );
                if maintenance {
                    guard.data_epoch += 1;
                    guard.database = Database::new(Path::new(":memory:")).unwrap();
                    assert_eq!(guard.database.insert_activity(&activity(1000)).unwrap(), id);
                    assert!(!recording_data_is_current(&guard, epoch));
                }
            }
            release_tx.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), (!maintenance, !maintenance));
            let row = state
                .lock()
                .unwrap()
                .database
                .get_activity_by_id(id)
                .unwrap()
                .unwrap();
            assert_eq!(row.ocr_text.is_some(), !maintenance);
            assert_eq!(row.screenshot_url.is_some(), !maintenance);
        }
    }

    #[test]
    fn maintenance_blocks_capture_commit_ocr_and_url_after_resume_or_timed_expiry() {
        let _serial = SESSION_TEST_LOCK.lock().unwrap();
        for timed_expiry in [false, true] {
            let state = test_state();
            let (id, _, session) = seed_tail(&state, 20);
            let (old_generation, old_epoch) = {
                let guard = state.lock().unwrap();
                (
                    guard.screenshot_service.capture_generation(),
                    guard.data_epoch,
                )
            };
            assert!(crate::tray::apply_timed_pause(&state, 1, 1000));
            {
                let mut guard = state.lock().unwrap();
                guard.is_data_maintenance = true;
                guard.data_epoch += 1;
                guard.screenshot_service.cancel_pending_captures();
            }
            if timed_expiry {
                assert!(crate::tray::check_timed_pause_expiry(&state, 1060));
            } else {
                let mut guard = state.lock().unwrap();
                guard.is_paused = false;
                guard.pause_until = None;
            }

            let sample = activity_clock::Sample::now();
            let generation = {
                let guard = state.lock().unwrap();
                assert!(!guard.is_paused);
                assert!(guard.is_data_maintenance);
                assert!(guard.pause_until.is_none());
                let decision = recording_loop_decision(
                    guard.is_recording,
                    guard.is_paused || guard.is_data_maintenance,
                    guard.config.screenshot_interval,
                );
                assert!(!decision.should_continue);
                assert!(decision.reset_capture_clock);
                let generation = guard.screenshot_service.capture_generation();
                // 新代次也不能绕过维护位：不能仅依赖 cancel_pending_captures。
                for generation in [old_generation, generation] {
                    assert!(!recording_generation_is_current(&guard, generation));
                    let current = recording_sample_is_current(&guard, generation, sample);
                    assert!(!current, "capture and commit share this sample gate");
                    let mut discarded = false;
                    assert!(matches!(
                        finish_recording_capture(Ok(Some(())), current, |_| discarded = true),
                        Err(RecordingCaptureError::Cancelled)
                    ));
                    assert!(discarded);
                }
                for epoch in [old_epoch, guard.data_epoch] {
                    assert!(!recording_data_is_current(&guard, epoch));
                    assert!(!append_recording_ocr(&guard, epoch, id, "MAINTENANCE_OCR").unwrap());
                    assert!(!save_recording_screenshot_url(
                        &guard,
                        epoch,
                        id,
                        "https://example.test/maintenance.jpg",
                    )
                    .unwrap());
                }
                generation
            };
            let mut cursor = session.last_capture_time;
            assert!(!backfill_current_sample(
                &state,
                generation,
                sample,
                &mut cursor,
                None,
                Some(&session.app_name),
                Some(&session.window_title),
                None,
                20,
                sample.timestamp(),
                "NextSyntheticApp",
            ));
            assert_eq!(cursor, session.last_capture_time);
            let mut guard = state.lock().unwrap();
            let row = guard.database.get_activity_by_id(id).unwrap().unwrap();
            assert_eq!(row.duration, 10);
            assert!(row.ocr_text.is_none());
            assert!(row.screenshot_url.is_none());
            guard.is_data_maintenance = false;
            assert!(recording_generation_is_current(&guard, generation));
            assert!(recording_data_is_current(&guard, guard.data_epoch));
        }
    }

    #[test]
    fn realtime_upload_snapshot_skips_maintenance_and_old_epoch_after_same_path_restore() {
        let _serial = commands::DATA_MAINTENANCE_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let root = state.lock().unwrap().data_dir.clone();
        std::fs::create_dir_all(root.join("screenshots")).unwrap();
        let path = root.join("screenshots/synthetic.jpg");
        std::fs::write(&path, b"old screenshot").unwrap();
        let old_epoch = state.lock().unwrap().data_epoch;
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let task_state = state.clone();
        let task_path = path.clone();
        let pending_snapshot = runtime.spawn_blocking(move || {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            read_recording_screenshot_bytes(&task_state, old_epoch, &task_path)
        });
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();

        let maintenance = commands::try_acquire_data_maintenance_lock().unwrap();
        // 锁忙时，即使 epoch 尚未改变也不读取文件。
        assert!(read_recording_screenshot_bytes(&state, old_epoch, &path)
            .unwrap()
            .is_none());
        let new_epoch = {
            let mut guard = state.lock().unwrap();
            guard.is_data_maintenance = true;
            guard.data_epoch += 1;
            guard.screenshot_service.cancel_pending_captures();
            guard.data_epoch
        };
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, b"restored screenshot").unwrap();
        drop(maintenance);
        // 维护位独立于短锁，当前 epoch 在维护期间也必须拒绝。
        assert!(read_recording_screenshot_bytes(&state, new_epoch, &path)
            .unwrap()
            .is_none());
        state.lock().unwrap().is_data_maintenance = false;
        release_tx.send(()).unwrap();
        assert!(runtime
            .block_on(pending_snapshot)
            .unwrap()
            .unwrap()
            .is_none());
        assert!(
            read_recording_screenshot_bytes(&state, old_epoch, &root.join("missing.jpg"))
                .unwrap()
                .is_none(),
            "stale epoch must be rejected before file access"
        );
        assert_eq!(
            read_recording_screenshot_bytes(&state, new_epoch, &path)
                .unwrap()
                .unwrap(),
            b"restored screenshot"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn realtime_upload_snapshot_allows_pause_and_keeps_bytes_without_locks_or_file_handles() {
        let _serial = commands::DATA_MAINTENANCE_TEST_LOCK.lock().unwrap();
        let state = test_state();
        let root = state.lock().unwrap().data_dir.clone();
        std::fs::create_dir_all(root.join("screenshots")).unwrap();
        let path = root.join("screenshots/synthetic.jpg");
        std::fs::write(&path, b"old screenshot").unwrap();
        let epoch = state.lock().unwrap().data_epoch;
        pause(&state, false);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let task_state = state.clone();
        let task_path = path.clone();
        let snapshot = runtime
            .block_on(runtime.spawn_blocking(move || {
                read_recording_screenshot_bytes(&task_state, epoch, &task_path)
            }))
            .unwrap()
            .unwrap()
            .unwrap();

        // 模拟已读取字节后等待上传 permit：期间恢复可以获得所有锁并替换同名文件。
        let _maintenance = commands::try_acquire_data_maintenance_lock().unwrap();
        {
            let mut guard = state.try_lock().expect("snapshot must release AppState");
            assert!(guard.is_paused);
            guard.is_data_maintenance = true;
            guard.data_epoch += 1;
            guard.screenshot_service.cancel_pending_captures();
        }
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, b"restored screenshot").unwrap();
        assert_eq!(snapshot, b"old screenshot");
        assert_eq!(std::fs::read(&path).unwrap(), b"restored screenshot");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_success_removes_archive_source_and_thumbnail_and_failure_stays_cancelled() {
        let state = test_state();
        let dir = state.lock().unwrap().data_dir.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let result = ScreenshotResult {
            path: dir.join("synthetic.jpg"),
            ocr_source_path: Some(dir.join("synthetic.png")),
            image_hash: Some(1),
            timestamp: 0,
            width: 1,
            height: 1,
        };
        let thumb = ScreenshotService::thumbnail_cache_path(&result.path);
        std::fs::create_dir_all(thumb.parent().unwrap()).unwrap();
        for path in [
            &result.path,
            result.ocr_source_path.as_ref().unwrap(),
            &thumb,
        ] {
            std::fs::write(path, b"synthetic pixels").unwrap();
        }
        assert!(matches!(
            finish_recording_capture(Ok(Some(result.clone())), false, discard_screenshot),
            Err(RecordingCaptureError::Cancelled)
        ));
        for path in [
            &result.path,
            result.ocr_source_path.as_ref().unwrap(),
            &thumb,
        ] {
            assert!(!path.exists());
        }
        let failure = || work_review_core::error::AppError::Screenshot("synthetic failure".into());
        assert!(matches!(
            finish_recording_capture::<()>(Err(failure()), false, |_| {}),
            Err(RecordingCaptureError::Cancelled)
        ));
        assert!(matches!(
            finish_recording_capture::<()>(Err(failure()), true, |_| {}),
            Err(RecordingCaptureError::Failed(_))
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
