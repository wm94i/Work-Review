//! 活动录制合并、尾段回补、会话快照退出落盘与轮询节奏决策。

use crate::{monitor, AppState};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use work_review_core::config::AppConfig;
use work_review_core::database::Database;
use work_review_core::privacy::PrivacyFilter;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordingLoopDecision {
    pub(crate) should_continue: bool,
    pub(crate) screenshot_interval: u64,
    pub(crate) reset_capture_clock: bool,
}

pub(crate) const ACTIVITY_INPUT_IDLE_HARD_STOP_MINUTES: u64 = 10;
pub(crate) const ACTIVITY_INPUT_IDLE_HARD_STOP_SECS: u64 =
    ACTIVITY_INPUT_IDLE_HARD_STOP_MINUTES * 60;

pub(crate) fn should_confirm_idle(
    input_idle: bool,
    input_idle_seconds: u64,
    screenshots_enabled: bool,
    _screenshot_confirmed: bool,
) -> bool {
    if !input_idle {
        return false;
    }

    // 长时间无输入时直接切断时长，避免后台程序或动态页面无限续时。
    if input_idle_seconds >= ACTIVITY_INPUT_IDLE_HARD_STOP_SECS {
        return true;
    }

    // 键鼠超时但未到硬超时：不再因"画面无变化"判空闲。
    // 创意类应用（PS/C4D/Blender）、AI 网页阅读、代码思考等场景下，画面可能长时间
    // 几乎不变但用户确实在工作。哈希相似度对这类场景是反信号，故废弃其"确认空闲"作用。
    // 关闭截图时无法看画面，回退到"键鼠超时即空闲"（保留原行为）。
    !screenshots_enabled
}

pub(crate) fn previous_app_backfill_duration(
    app_changed: bool,
    duration_to_record: i64,
    was_input_idle: bool,
    is_confirmed_idle: bool,
) -> i64 {
    if !app_changed || duration_to_record <= 0 || was_input_idle || is_confirmed_idle {
        0
    } else {
        duration_to_record
    }
}

pub(crate) fn should_persist_merge_update(effective_duration: i64) -> bool {
    effective_duration > 0
}

pub(crate) fn should_merge_observed_tail(
    latest_timestamp: i64,
    observed_timestamp: i64,
    duration: i64,
) -> bool {
    // 两次取整最多相差一秒；旧记录若在更早的空闲前结束，必须新建尾段而非移动旧区间。
    duration > 0
        && latest_timestamp <= observed_timestamp
        && latest_timestamp.abs_diff(observed_timestamp.saturating_sub(duration)) <= 1
}

pub(crate) const ACTIVITY_MERGE_GAP_SECS: i64 = 600;

pub(crate) fn should_merge_contiguous_activity(
    app_changed: bool,
    app_name: &str,
    current_timestamp: i64,
    latest_timestamp: i64,
) -> bool {
    !app_changed
        && app_name != "Unknown"
        && current_timestamp >= latest_timestamp
        && current_timestamp.abs_diff(latest_timestamp) <= ACTIVITY_MERGE_GAP_SECS as u64
        && chrono::DateTime::from_timestamp(current_timestamp, 0)
            .zip(chrono::DateTime::from_timestamp(latest_timestamp, 0))
            .is_some_and(|(current, previous)| {
                current.with_timezone(&chrono::Local).date_naive()
                    == previous.with_timezone(&chrono::Local).date_naive()
            })
}

pub(crate) fn resolve_previous_activity_to_backfill(
    state: &Arc<Mutex<AppState>>,
    previous_app_name: Option<&str>,
    previous_browser_url: Option<&str>,
    previous_window_title: Option<&str>,
) -> Option<work_review_core::database::Activity> {
    let state_guard = state.lock().unwrap_or_else(|e| e.into_inner());
    resolve_previous_activity_in_state(
        &state_guard,
        previous_app_name,
        previous_browser_url,
        previous_window_title,
    )
}

fn resolve_previous_activity_in_state(
    state_guard: &AppState,
    previous_app_name: Option<&str>,
    previous_browser_url: Option<&str>,
    previous_window_title: Option<&str>,
) -> Option<work_review_core::database::Activity> {
    let previous_app_name = previous_app_name?;
    if let Some(previous_url) = previous_browser_url.filter(|url| !url.is_empty()) {
        state_guard
            .database
            .get_latest_activity_by_app_url(previous_app_name, previous_url)
            .ok()
            .flatten()
    } else if work_review_core::categorize::is_browser_app(previous_app_name) {
        previous_window_title
            .filter(|title| !title.is_empty())
            .and_then(|title| {
                state_guard
                    .database
                    .get_latest_activity_by_app_title(previous_app_name, title)
                    .ok()
                    .flatten()
            })
            .or_else(|| {
                state_guard
                    .database
                    .get_latest_activity_by_app(previous_app_name)
                    .ok()
                    .flatten()
            })
    } else {
        state_guard
            .database
            .get_latest_activity_by_app(previous_app_name)
            .ok()
            .flatten()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn persist_previous_activity_backfill(
    database: &Database,
    config: &AppConfig,
    privacy_filter: &PrivacyFilter,
    previous_activity: Option<&work_review_core::database::Activity>,
    previous_app_name: Option<&str>,
    previous_window_title: Option<&str>,
    previous_browser_url: Option<&str>,
    duration_delta: i64,
    current_timestamp: i64,
    _current_app_name: &str,
) -> Option<i64> {
    if duration_delta <= 0 {
        return None;
    }

    let previous_app_name = previous_app_name
        .or_else(|| previous_activity.map(|activity| activity.app_name.as_str()))?
        .trim();
    if previous_app_name.is_empty() {
        return None;
    }
    let previous_window_title = previous_window_title
        .or_else(|| previous_activity.map(|activity| activity.window_title.as_str()))
        .unwrap_or("");
    let previous_browser_url = previous_browser_url
        .or_else(|| previous_activity.and_then(|activity| activity.browser_url.as_deref()))
        .filter(|url| !url.is_empty());
    let privacy_action = privacy_filter.check_privacy_full(
        previous_app_name,
        previous_window_title,
        previous_browser_url,
    );
    if privacy_action == work_review_core::privacy::PrivacyAction::Skip {
        log::debug!("隐私规则：跳过上一活动回补");
        return None;
    }

    // 清理、空闲或跨日后，最近一行未必属于待结算的连续时段。
    if let Some(previous_activity) = previous_activity.filter(|row| {
        should_merge_contiguous_activity(false, previous_app_name, current_timestamp, row.timestamp)
            && should_merge_observed_tail(row.timestamp, current_timestamp, duration_delta)
            && privacy_action == work_review_core::privacy::PrivacyAction::Record
    }) {
        let previous_id = previous_activity.id?;

        return match database.merge_activity(
            previous_id,
            duration_delta,
            None,
            &previous_activity.screenshot_path,
            current_timestamp,
            None,
        ) {
            Ok(()) => {
                log::debug!("时长回补: id={previous_id}, +{duration_delta}s");
                Some(previous_id)
            }
            Err(error) => {
                log::error!("上一应用时长回补失败: {error}");
                None
            }
        };
    }

    let classification = crate::resolve_activity_classification(
        config,
        previous_app_name,
        previous_window_title,
        previous_browser_url,
    );
    let (window_title, browser_url) =
        if privacy_action == work_review_core::privacy::PrivacyAction::Anonymize {
            ("[内容已脱敏]".to_string(), None)
        } else {
            (
                privacy_filter.filter_text(previous_window_title),
                previous_browser_url.map(ToString::to_string),
            )
        };

    let activity = work_review_core::database::Activity {
        id: None,
        timestamp: current_timestamp,
        app_name: previous_app_name.to_string(),
        window_title,
        screenshot_path: String::new(),
        ocr_text: None,
        category: classification.base_category,
        duration: duration_delta,
        browser_url,
        executable_path: None,
        semantic_category: Some(classification.semantic_category),
        semantic_confidence: Some(i32::from(classification.confidence)),
        screenshot_url: None,
    };

    match database.insert_activity(&activity) {
        Ok(activity_id) => {
            log::debug!("新建回补: id={activity_id}, +{duration_delta}s");
            Some(activity_id)
        }
        Err(e) => {
            log::error!("上一应用回补记录失败: {e}");
            None
        }
    }
}

pub(crate) fn recording_loop_decision(
    is_recording: bool,
    is_paused: bool,
    screenshot_interval: u64,
) -> RecordingLoopDecision {
    if !is_recording || is_paused {
        RecordingLoopDecision {
            should_continue: false,
            screenshot_interval: 1,
            reset_capture_clock: true,
        }
    } else {
        RecordingLoopDecision {
            should_continue: true,
            screenshot_interval,
            reset_capture_clock: false,
        }
    }
}

/// 进行中的录制会话快照，用于在应用退出（ExitRequested / Exit）时落盘尚未结算的尾段时长。
#[derive(Debug, Clone)]
pub(crate) struct ActiveRecordingSession {
    pub(crate) data_epoch: u64,
    pub(crate) app_name: String,
    pub(crate) window_title: String,
    pub(crate) browser_url: Option<String>,
    pub(crate) last_capture_time: std::time::Instant,
    pub(crate) last_observed_instant: std::time::Instant,
    pub(crate) last_observed_timestamp: i64,
    pub(crate) is_idle: bool,
}

static ACTIVE_RECORDING_SESSION: once_cell::sync::Lazy<Mutex<Option<ActiveRecordingSession>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(None));

pub(crate) fn update_active_recording_session_snapshot(snapshot: Option<ActiveRecordingSession>) {
    if let Ok(mut guard) = ACTIVE_RECORDING_SESSION.lock() {
        *guard = snapshot;
    }
}

pub(crate) fn observe_active_recording_session(
    state: &AppState,
    mut snapshot: ActiveRecordingSession,
    awaiting_first_commit: bool,
) -> i64 {
    let mut guard = ACTIVE_RECORDING_SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if awaiting_first_commit {
        if let Some(previous) = guard.as_ref() {
            if previous.data_epoch == snapshot.data_epoch
                && previous.app_name == snapshot.app_name
                && previous.window_title == snapshot.window_title
                && previous.browser_url == snapshot.browser_url
                && !previous.is_idle
                && !snapshot.is_idle
            {
                snapshot.last_capture_time = previous.last_capture_time;
            } else {
                persist_observed_tail(state, previous, "首次落库前切换");
            }
        }
    }
    let duration = if snapshot.is_idle {
        0
    } else {
        snapshot
            .last_observed_instant
            .saturating_duration_since(snapshot.last_capture_time)
            .as_secs() as i64
    };
    *guard = Some(snapshot);
    duration
}

// 调用者持有 AppState 锁，使落库与结算游标推进不可被暂停/维护/退出拆开。
pub(crate) fn account_active_recording_session(state: &AppState, accounted_at: std::time::Instant) {
    if let Some(session) = ACTIVE_RECORDING_SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .filter(|session| session.data_epoch == state.data_epoch)
    {
        session.last_capture_time = session.last_capture_time.max(accounted_at);
    }
}

pub(crate) fn persist_observed_tail(
    state: &AppState,
    session: &ActiveRecordingSession,
    reason: &str,
) -> Option<i64> {
    if state.is_data_maintenance || session.data_epoch != state.data_epoch || session.is_idle {
        return None;
    }
    let tail_duration = session
        .last_observed_instant
        .saturating_duration_since(session.last_capture_time)
        .as_secs() as i64;
    if tail_duration <= 0 {
        return None;
    }
    let previous = resolve_previous_activity_in_state(
        state,
        Some(&session.app_name),
        session.browser_url.as_deref(),
        Some(&session.window_title),
    );
    persist_previous_activity_backfill(
        &state.database,
        &state.config,
        &state.privacy_filter,
        previous.as_ref(),
        Some(&session.app_name),
        Some(&session.window_title),
        session.browser_url.as_deref(),
        tail_duration,
        session.last_observed_timestamp,
        reason,
    )
}

pub(crate) fn flush_active_recording_session(state: &Arc<Mutex<AppState>>, reason: &str) {
    let guard = state.lock().unwrap_or_else(|e| e.into_inner());
    let snapshot = ACTIVE_RECORDING_SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(session) = snapshot {
        persist_observed_tail(&guard, &session, reason);
    }
}

pub(crate) fn flush_active_recording_session_on_exit(state: &Arc<Mutex<AppState>>) {
    flush_active_recording_session(state, "应用退出");
}

/// 统一在重置录制会话（暂停、锁屏、采样中断、窗口查询失败、系统/瞬态窗口）前，
/// 先把已连续观察到的尾段时长回补给上一个活动，绝不吞掉已观察尾段，也绝不捏造未知空档。
#[allow(clippy::too_many_arguments)]
pub(crate) fn flush_observed_tail_and_reset(
    state: &Arc<Mutex<AppState>>,
    last_app_name: &mut Option<String>,
    last_window_title: &mut Option<String>,
    last_browser_url: &mut Option<String>,
    last_capture_time: &mut std::time::Instant,
    overlay_sessions: &mut std::collections::HashMap<String, (i64, std::time::Instant)>,
    reason: &str,
    now: std::time::Instant,
) {
    flush_active_recording_session(state, reason);

    reset_recording_session(
        last_app_name,
        last_window_title,
        last_browser_url,
        last_capture_time,
        overlay_sessions,
        now,
    );
    update_active_recording_session_snapshot(None);
}

/// 空闲期间自动放宽截图采样周期（3 倍且不低于 90 秒），降低离席时的无效截屏与 CPU 消耗。
pub(crate) fn effective_screenshot_interval_secs(base_interval: u64, input_idle: bool) -> u64 {
    if input_idle {
        base_interval.saturating_mul(3).max(90)
    } else {
        base_interval
    }
}

pub(crate) fn reset_recording_session(
    last_app_name: &mut Option<String>,
    last_window_title: &mut Option<String>,
    last_browser_url: &mut Option<String>,
    last_capture_time: &mut std::time::Instant,
    overlay_sessions: &mut std::collections::HashMap<String, (i64, std::time::Instant)>,
    now: std::time::Instant,
) {
    *last_app_name = None;
    *last_window_title = None;
    *last_browser_url = None;
    *last_capture_time = now;
    overlay_sessions.clear();
}

pub(crate) fn should_run_ocr(
    elapsed_since_ocr: Option<Duration>,
    screenshot_interval: u64,
) -> bool {
    match elapsed_since_ocr {
        None => true,
        Some(elapsed) => elapsed >= Duration::from_secs(screenshot_interval),
    }
}

/// 浮窗只合并连续观察到的同一条记录，并保留不足一秒的余量。
pub(crate) fn overlay_session_increment(
    previous: Option<(i64, std::time::Instant)>,
    latest: &work_review_core::database::Activity,
    now: std::time::Instant,
    timestamp: i64,
) -> Option<(i64, std::time::Instant)> {
    let (activity_id, accounted_at) = previous?;
    if latest.id != Some(activity_id)
        || latest.app_name == "Unknown"
        || !(0..=600).contains(&timestamp.saturating_sub(latest.timestamp))
    {
        return None;
    }
    let seconds = now.checked_duration_since(accounted_at)?.as_secs();
    Some((seconds as i64, accounted_at + Duration::from_secs(seconds)))
}

pub(crate) fn monitoring_poll_interval_ms_for_platform(is_macos: bool) -> u64 {
    if is_macos {
        1500
    } else if cfg!(target_os = "linux") {
        1000
    } else {
        500
    }
}

pub(crate) fn monitoring_poll_interval_ms() -> u64 {
    monitoring_poll_interval_ms_for_platform(cfg!(target_os = "macos"))
}

pub(crate) const ACTIVE_WINDOW_CACHE_MAX_AGE_MS: u64 = 1250;
pub(crate) const MIN_CAPTURE_INTERVAL_MS: u128 = 3000;
pub(crate) const MIN_BROWSER_CHANGE_CAPTURE_INTERVAL_MS: u128 = 1200;

pub(crate) fn reusable_cached_active_window(
    cached: Option<&(std::time::Instant, monitor::ActiveWindow)>,
    now: std::time::Instant,
) -> Option<monitor::ActiveWindow> {
    let (sampled_at, active_window) = cached?;
    let age = now.checked_duration_since(*sampled_at)?;

    if age > Duration::from_millis(ACTIVE_WINDOW_CACHE_MAX_AGE_MS) {
        return None;
    }

    Some(active_window.clone())
}

pub(crate) fn screen_lock_check_interval_ms_for_platform(is_macos: bool) -> u64 {
    if cfg!(target_os = "linux") || is_macos {
        // Linux 命令检测有超时，macOS 为 FFI；两者都不需要秒级轮询。
        5000
    } else {
        1000
    }
}

pub(crate) fn screen_lock_check_interval_ms() -> u64 {
    screen_lock_check_interval_ms_for_platform(cfg!(target_os = "macos"))
}
