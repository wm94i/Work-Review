//! 系统托盘菜单、动态双态图标、定时暂停与录制/配置事件广播。

use crate::{commands, AppState, MAIN_WINDOW_LABEL};
use serde::Serialize;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, MenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};
use work_review_core::config::AppConfig;

pub(crate) const TRAY_ICON_ID: &str = "main-tray";
pub(crate) const TRAY_MENU_STATUS_ID: &str = "status";
pub(crate) const TRAY_MENU_SHOW_ID: &str = "show";
pub(crate) const TRAY_MENU_TIMELINE_ID: &str = "open-timeline";
pub(crate) const TRAY_MENU_REPORT_ID: &str = "open-report";
pub(crate) const TRAY_MENU_SETTINGS_ID: &str = "open-settings";
pub(crate) const TRAY_MENU_RECORDING_TOGGLE_ID: &str = "recording-toggle";
pub(crate) const TRAY_MENU_PAUSE_SUBMENU_ID: &str = "pause-timed";
pub(crate) const TRAY_MENU_PAUSE_15M_ID: &str = "pause-15m";
pub(crate) const TRAY_MENU_PAUSE_30M_ID: &str = "pause-30m";
pub(crate) const TRAY_MENU_PAUSE_60M_ID: &str = "pause-60m";
pub(crate) const TRAY_MENU_SCREENSHOTS_TOGGLE_ID: &str = "screenshots-toggle";
pub(crate) const TRAY_MENU_LIGHTWEIGHT_MODE_ID: &str = "lightweight-mode";
pub(crate) const TRAY_MENU_AVATAR_TOGGLE_ID: &str = "avatar-toggle";
pub(crate) const TRAY_MENU_QUIT_ID: &str = "quit";

pub(crate) const RECORDING_STATE_CHANGED_EVENT: &str = "recording-state-changed";
pub(crate) const CONFIG_CHANGED_EVENT: &str = "config-changed";
pub(crate) const TRAY_NAVIGATE_EVENT: &str = "tray-navigate";

type AppMenuItem = MenuItem<tauri::Wry>;
type AppCheckMenuItem = CheckMenuItem<tauri::Wry>;
type AppSubmenu = Submenu<tauri::Wry>;

pub(crate) struct TrayMenuState {
    pub(crate) status: AppMenuItem,
    pub(crate) show: AppMenuItem,
    pub(crate) open_timeline: AppMenuItem,
    pub(crate) open_report: AppMenuItem,
    pub(crate) open_settings: AppMenuItem,
    pub(crate) recording_toggle: AppMenuItem,
    pub(crate) pause_submenu: AppSubmenu,
    pub(crate) pause_15m: AppMenuItem,
    pub(crate) pause_30m: AppMenuItem,
    pub(crate) pause_60m: AppMenuItem,
    pub(crate) screenshots_toggle: AppCheckMenuItem,
    pub(crate) lightweight_mode: AppCheckMenuItem,
    pub(crate) avatar_toggle: AppCheckMenuItem,
    pub(crate) quit: AppMenuItem,
    pub(crate) cached_today_duration_secs: AtomicI64,
    pub(crate) last_icon_active: Mutex<Option<bool>>,
    pub(crate) last_status_text: Mutex<String>,
    pub(crate) last_tooltip: Mutex<String>,
}

/// 轻量模式或静默自启尚未创建主窗口时，缓存托盘快捷跳转目标路由，待前端挂载后消费一次。
#[derive(Default)]
pub(crate) struct PendingTrayRoute(pub(crate) Mutex<Option<String>>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordingStatePayload {
    pub is_recording: bool,
    pub is_paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordingToggleAction {
    Start,
    Pause,
    Resume,
}

pub(crate) fn tray_recording_toggle_action(
    is_recording: bool,
    is_paused: bool,
) -> RecordingToggleAction {
    if !is_recording {
        RecordingToggleAction::Start
    } else if is_paused {
        RecordingToggleAction::Resume
    } else {
        RecordingToggleAction::Pause
    }
}

pub(crate) fn normalize_tray_locale(locale: &str) -> &'static str {
    let trimmed = locale.trim();
    if trimmed.starts_with("en") {
        "en"
    } else if trimmed == "zh-TW" || trimmed == "zh-HK" || trimmed == "zh-Hant" {
        "zh-TW"
    } else if trimmed == "ar" || trimmed.starts_with("ar-") {
        "ar"
    } else {
        "zh-CN"
    }
}

/// 托盘菜单文案的四语映射（后端独立于前端 i18n，因为托盘在 Rust 端构造）。
pub(crate) fn tray_label(key: &str, locale: &str) -> &'static str {
    match (key, normalize_tray_locale(locale)) {
        ("show", "en") => "Show Window",
        ("show", "zh-TW") => "顯示主視窗",
        ("show", "ar") => "إظهار النافذة",
        ("show", _) => "显示主窗口",

        ("open_timeline", "en") => "Open Timeline",
        ("open_timeline", "zh-TW") => "查看時間線",
        ("open_timeline", "ar") => "فتح الخط الزمني",
        ("open_timeline", _) => "查看时间线",

        ("open_report", "en") => "Today's Report",
        ("open_report", "zh-TW") => "今日日報",
        ("open_report", "ar") => "تقرير اليوم",
        ("open_report", _) => "今日日报",

        ("open_settings", "en") => "Settings",
        ("open_settings", "zh-TW") => "開啟設定",
        ("open_settings", "ar") => "الإعدادات",
        ("open_settings", _) => "打开设置",

        ("quit", "en") => "Quit",
        ("quit", "zh-TW") => "結束",
        ("quit", "ar") => "إنهاء",
        ("quit", _) => "退出",

        ("screenshots", "en") => "Capture Screenshots",
        ("screenshots", "zh-TW") => "啟用截圖",
        ("screenshots", "ar") => "التقاط لقطات الشاشة",
        ("screenshots", _) => "启用截屏",

        ("lightweight", "en") => "Lightweight Mode",
        ("lightweight", "zh-TW") => "輕量模式",
        ("lightweight", "ar") => "الوضع الخفيف",
        ("lightweight", _) => "轻量模式",

        ("avatar", "en") => "Desktop Avatar",
        ("avatar", "zh-TW") => "桌面化身",
        ("avatar", "ar") => "المساعد المكتبي",
        ("avatar", _) => "桌面化身",

        ("recording_start", "en") => "Start Recording",
        ("recording_start", "zh-TW") => "開始錄製",
        ("recording_start", "ar") => "بدء التسجيل",
        ("recording_start", _) => "开始录制",

        ("recording_pause", "en") => "Pause Recording",
        ("recording_pause", "zh-TW") => "暫停錄製",
        ("recording_pause", "ar") => "إيقاف التسجيل مؤقتاً",
        ("recording_pause", _) => "暂停录制",

        ("recording_resume", "en") => "Resume Recording",
        ("recording_resume", "zh-TW") => "恢復錄製",
        ("recording_resume", "ar") => "استئناف التسجيل",
        ("recording_resume", _) => "恢复录制",

        ("pause_timed", "en") => "Pause For…",
        ("pause_timed", "zh-TW") => "定時暫停",
        ("pause_timed", "ar") => "إيقاف مؤقت لـ…",
        ("pause_timed", _) => "定时暂停",

        ("pause_15m", "en") => "15 Minutes",
        ("pause_15m", "zh-TW") => "暫停 15 分鐘",
        ("pause_15m", "ar") => "15 دقيقة",
        ("pause_15m", _) => "暂停 15 分钟",

        ("pause_30m", "en") => "30 Minutes",
        ("pause_30m", "zh-TW") => "暫停 30 分鐘",
        ("pause_30m", "ar") => "30 دقيقة",
        ("pause_30m", _) => "暂停 30 分钟",

        ("pause_60m", "en") => "1 Hour",
        ("pause_60m", "zh-TW") => "暫停 1 小時",
        ("pause_60m", "ar") => "ساعة واحدة",
        ("pause_60m", _) => "暂停 1 小时",

        _ => "",
    }
}

pub(crate) fn tray_recording_toggle_label(
    is_recording: bool,
    is_paused: bool,
    locale: &str,
) -> &'static str {
    match tray_recording_toggle_action(is_recording, is_paused) {
        RecordingToggleAction::Start => tray_label("recording_start", locale),
        RecordingToggleAction::Pause => tray_label("recording_pause", locale),
        RecordingToggleAction::Resume => tray_label("recording_resume", locale),
    }
}

pub(crate) fn format_tray_duration(secs: i64, locale: &str) -> String {
    let total_minutes = (secs.max(0)) / 60;
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;
    match normalize_tray_locale(locale) {
        "en" => {
            if hours > 0 && minutes > 0 {
                format!("{hours}h {minutes}m")
            } else if hours > 0 {
                format!("{hours}h")
            } else {
                format!("{minutes}m")
            }
        }
        "zh-TW" => {
            if hours > 0 && minutes > 0 {
                format!("{hours}時{minutes}分")
            } else if hours > 0 {
                format!("{hours}小時")
            } else {
                format!("{minutes}分鐘")
            }
        }
        "ar" => {
            if hours > 0 && minutes > 0 {
                format!("{hours} س {minutes} د")
            } else if hours > 0 {
                format!("{hours} س")
            } else {
                format!("{minutes} د")
            }
        }
        _ => {
            if hours > 0 && minutes > 0 {
                format!("{hours}时{minutes}分")
            } else if hours > 0 {
                format!("{hours}小时")
            } else {
                format!("{minutes}分钟")
            }
        }
    }
}

fn remaining_pause_minutes(pause_until: Option<i64>, now_unix: i64) -> Option<i64> {
    let deadline = pause_until?;
    let remaining_secs = deadline - now_unix;
    if remaining_secs <= 0 {
        return None;
    }
    Some(((remaining_secs + 59) / 60).max(1))
}

pub(crate) fn format_tray_status_line(
    is_recording: bool,
    is_paused: bool,
    pause_until: Option<i64>,
    now_unix: i64,
    today_duration_secs: i64,
    locale: &str,
) -> String {
    let norm = normalize_tray_locale(locale);
    if !is_recording {
        return match norm {
            "en" => "○ Recording Stopped".to_string(),
            "zh-TW" => "○ 未在記錄".to_string(),
            "ar" => "○ التسجيل متوقف".to_string(),
            _ => "○ 未在记录".to_string(),
        };
    }
    if is_paused {
        if let Some(mins) = remaining_pause_minutes(pause_until, now_unix) {
            return match norm {
                "en" => format!("⏸ Paused · resumes in {mins}m"),
                "zh-TW" => format!("⏸ 已暫停 · {mins} 分鐘後恢復"),
                "ar" => format!("⏸ متوقف مؤقتاً · يُستأنف خلال {mins} د"),
                _ => format!("⏸ 已暂停 · {mins} 分钟后恢复"),
            };
        }
        return match norm {
            "en" => "⏸ Recording Paused".to_string(),
            "zh-TW" => "⏸ 已暫停記錄".to_string(),
            "ar" => "⏸ التسجيل متوقف مؤقتاً".to_string(),
            _ => "⏸ 已暂停记录".to_string(),
        };
    }

    if today_duration_secs >= 60 {
        let dur = format_tray_duration(today_duration_secs, norm);
        match norm {
            "en" => format!("● Recording · Today {dur}"),
            "zh-TW" => format!("● 記錄中 · 今日 {dur}"),
            "ar" => format!("● قيد التسجيل · اليوم {dur}"),
            _ => format!("● 记录中 · 今日 {dur}"),
        }
    } else {
        match norm {
            "en" => "● Recording Active".to_string(),
            "zh-TW" => "● 記錄中".to_string(),
            "ar" => "● قيد التسجيل".to_string(),
            _ => "● 记录中".to_string(),
        }
    }
}

pub(crate) fn format_tray_tooltip(
    is_recording: bool,
    is_paused: bool,
    pause_until: Option<i64>,
    now_unix: i64,
    today_duration_secs: i64,
    locale: &str,
) -> String {
    let status = format_tray_status_line(
        is_recording,
        is_paused,
        pause_until,
        now_unix,
        today_duration_secs,
        locale,
    );
    let clean = status.trim_start_matches(['●', '⏸', '○']).trim();
    format!("Work Review — {clean}")
}

/// 设定定时暂停（使用 Unix 墙钟秒数，跨系统休眠仍准时恢复）。
/// 若当前未开启录制（已停止），拒绝静默启动录制，防止违背用户停止录制的隐私预期。
pub(crate) fn apply_timed_pause(state: &Arc<Mutex<AppState>>, minutes: i64, now_unix: i64) -> bool {
    let clamped_minutes = minutes.clamp(1, 24 * 60);
    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.is_recording {
        guard.pause_until = None;
        return false;
    }
    guard.is_paused = true;
    guard.pause_until = Some(now_unix.saturating_add(clamped_minutes * 60));
    guard.screenshot_service.cancel_pending_captures();
    true
}

/// 检查定时暂停是否到期；若到期则原子恢复录制并返回 true。
pub(crate) fn check_timed_pause_expiry(state: &Arc<Mutex<AppState>>, now_unix: i64) -> bool {
    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.is_paused {
        if guard.pause_until.is_some() {
            guard.pause_until = None;
        }
        return false;
    }
    if let Some(deadline) = guard.pause_until {
        if now_unix >= deadline {
            guard.is_paused = false;
            guard.pause_until = None;
            return true;
        }
    }
    false
}

/// 异步刷新今日总时长并更新托盘状态行与悬停提示（不持有 AppState 锁执行 SQLite 查询）。
pub(crate) fn spawn_refresh_tray_today_duration(app: AppHandle, state: Arc<Mutex<AppState>>) {
    tauri::async_runtime::spawn(async move {
        let (db, segments, ignored_apps, excluded_domains, privacy_cfg) = {
            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.database.clone(),
                guard.config.effective_work_segments(),
                guard.config.privacy.collect_ignored_app_names(),
                guard.config.privacy.excluded_domains.clone(),
                guard.config.privacy.clone(),
            )
        };
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let total_secs = tokio::task::spawn_blocking(move || {
            db.get_daily_stats_with_projects_filtered(
                &today,
                &segments,
                &ignored_apps,
                &excluded_domains,
                &[],
                Some(&privacy_cfg),
            )
            .map(|stats| stats.total_duration)
            .unwrap_or(0)
        })
        .await
        .unwrap_or(0);

        if let Some(tray_menu) = app.try_state::<TrayMenuState>() {
            tray_menu
                .cached_today_duration_secs
                .store(total_secs.max(0), Ordering::Relaxed);
        }
        refresh_tray_menu(&app);
    });
}

pub(crate) fn refresh_tray_menu(app: &AppHandle) {
    let Some(tray_menu) = app.try_state::<TrayMenuState>() else {
        return;
    };
    let Some(state) = app.try_state::<Arc<Mutex<AppState>>>() else {
        return;
    };

    let (
        is_recording,
        is_paused,
        pause_until,
        screenshots_enabled,
        lightweight_mode,
        avatar_enabled,
        locale,
    ) = {
        let state = state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.is_recording,
            state.is_paused || state.is_data_maintenance,
            state.pause_until,
            state.config.storage.screenshots_enabled,
            state.config.lightweight_mode,
            state.config.avatar_enabled,
            state.config.locale.clone(),
        )
    };

    let now_unix = chrono::Utc::now().timestamp();
    let today_secs = tray_menu.cached_today_duration_secs.load(Ordering::Relaxed);
    let status_text = format_tray_status_line(
        is_recording,
        is_paused,
        pause_until,
        now_unix,
        today_secs,
        &locale,
    );
    {
        let mut last_status = tray_menu
            .last_status_text
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *last_status != status_text {
            let _ = tray_menu.status.set_text(&status_text);
            *last_status = status_text;
        }
    }

    let _ = tray_menu.show.set_text(tray_label("show", &locale));
    let _ = tray_menu
        .open_timeline
        .set_text(tray_label("open_timeline", &locale));
    let _ = tray_menu
        .open_report
        .set_text(tray_label("open_report", &locale));
    let _ = tray_menu
        .open_settings
        .set_text(tray_label("open_settings", &locale));
    let _ = tray_menu
        .recording_toggle
        .set_text(tray_recording_toggle_label(
            is_recording,
            is_paused,
            &locale,
        ));
    let _ = tray_menu
        .pause_submenu
        .set_text(tray_label("pause_timed", &locale));
    let _ = tray_menu.pause_submenu.set_enabled(is_recording);
    let _ = tray_menu
        .pause_15m
        .set_text(tray_label("pause_15m", &locale));
    let _ = tray_menu.pause_15m.set_enabled(is_recording);
    let _ = tray_menu
        .pause_30m
        .set_text(tray_label("pause_30m", &locale));
    let _ = tray_menu.pause_30m.set_enabled(is_recording);
    let _ = tray_menu
        .pause_60m
        .set_text(tray_label("pause_60m", &locale));
    let _ = tray_menu.pause_60m.set_enabled(is_recording);
    let _ = tray_menu
        .screenshots_toggle
        .set_text(tray_label("screenshots", &locale));
    let _ = tray_menu
        .screenshots_toggle
        .set_checked(screenshots_enabled);
    let _ = tray_menu
        .lightweight_mode
        .set_text(tray_label("lightweight", &locale));
    let _ = tray_menu.lightweight_mode.set_checked(lightweight_mode);
    let _ = tray_menu
        .avatar_toggle
        .set_text(tray_label("avatar", &locale));
    let _ = tray_menu.avatar_toggle.set_checked(avatar_enabled);
    let _ = tray_menu.quit.set_text(tray_label("quit", &locale));

    // 动态同步托盘图标（录制中 vs 已暂停）与悬停提示，仅在变化时调用原生接口。
    let is_active = is_recording && !is_paused;
    if let Some(tray) = app.tray_by_id(TRAY_ICON_ID) {
        let mut last_active = tray_menu
            .last_icon_active
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *last_active != Some(is_active) {
            let icon = build_tray_icon_for_state(app, is_active);
            let _ = tray.set_icon(Some(icon));
            #[cfg(target_os = "macos")]
            let _ = tray.set_icon_as_template(true);
            *last_active = Some(is_active);
        }

        let tooltip = format_tray_tooltip(
            is_recording,
            is_paused,
            pause_until,
            now_unix,
            today_secs,
            &locale,
        );
        let mut last_tip = tray_menu
            .last_tooltip
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *last_tip != tooltip {
            let _ = tray.set_tooltip(Some(&tooltip));
            *last_tip = tooltip;
        }
    }
}

/// 唤起主窗口并导航至指定前端路由（兼容轻量模式/静默自启下的冷创建窗口及尚未挂载监听器的 WebView）。
pub(crate) fn open_main_window_at_route(app: &AppHandle, route: &str) {
    if let Some(pending) = app.try_state::<PendingTrayRoute>() {
        *pending.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(route.to_string());
    }
    if let Err(e) = crate::reveal_main_window(app, None) {
        if let Some(pending) = app.try_state::<PendingTrayRoute>() {
            pending.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        log::warn!("从托盘恢复主窗口失败: {e}");
        return;
    }
    let _ = app.emit_to(
        MAIN_WINDOW_LABEL,
        TRAY_NAVIGATE_EVENT,
        serde_json::json!({ "route": route }),
    );
}

#[tauri::command]
pub(crate) fn consume_pending_tray_route(
    pending: tauri::State<'_, PendingTrayRoute>,
) -> Option<String> {
    pending.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// 前端切换语言时同步到后端 config，并刷新托盘菜单文案
#[tauri::command]
pub(crate) async fn set_app_locale(
    locale: String,
    app: AppHandle,
    state: tauri::State<'_, Arc<Mutex<AppState>>>,
) -> Result<(), work_review_core::error::AppError> {
    let normalized = normalize_tray_locale(&locale);
    let config = {
        let mut s = state
            .lock()
            .map_err(|e| work_review_core::error::AppError::Unknown(e.to_string()))?;
        s.config.locale = normalized.to_string();
        s.config.clone()
    };
    commands::persist_app_config(config, app.clone(), state.inner())?;
    refresh_tray_menu(&app);
    Ok(())
}

pub(crate) fn emit_recording_state_changed(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<Mutex<AppState>>>() else {
        return;
    };

    let payload = {
        let state = state.lock().unwrap_or_else(|e| e.into_inner());
        RecordingStatePayload {
            is_recording: state.is_recording,
            is_paused: state.is_paused || state.is_data_maintenance,
        }
    };

    let _ = app.emit(RECORDING_STATE_CHANGED_EVENT, payload);
    refresh_tray_menu(app);
}

pub(crate) fn emit_config_changed(app: &AppHandle, config: &AppConfig) {
    let _ = app.emit(CONFIG_CHANGED_EVENT, config);
    refresh_tray_menu(app);
}

pub(crate) fn build_tray_icon_for_state(
    app: &AppHandle,
    is_active: bool,
) -> tauri::image::Image<'static> {
    #[cfg(target_os = "macos")]
    let raw_bytes: &[u8] = if is_active {
        include_bytes!("../icons/tray-template.png")
    } else {
        include_bytes!("../icons/tray-template-paused.png")
    };

    #[cfg(not(target_os = "macos"))]
    let raw_bytes: &[u8] = if is_active {
        include_bytes!("../icons/tray-color.png")
    } else {
        include_bytes!("../icons/tray-color-paused.png")
    };

    match image::load_from_memory_with_format(raw_bytes, image::ImageFormat::Png) {
        Ok(decoded) => {
            let rgba = decoded.to_rgba8();
            let (width, height) = rgba.dimensions();
            tauri::image::Image::new_owned(rgba.into_raw(), width, height)
        }
        Err(e) => {
            log::warn!("加载托盘专用图标失败，回退默认图标: {e}");
            app.default_window_icon()
                .expect("应用默认图标缺失")
                .clone()
                .to_owned()
        }
    }
}

pub(crate) fn build_tray_icon(app: &tauri::App) -> tauri::image::Image<'static> {
    let is_active =
        app.try_state::<Arc<Mutex<AppState>>>()
            .and_then(|state| {
                state.lock().ok().map(|guard| {
                    guard.is_recording && !guard.is_paused && !guard.is_data_maintenance
                })
            })
            .unwrap_or(true);
    build_tray_icon_for_state(app.handle(), is_active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_labels_cover_all_four_locales_and_consistent_en_terms() {
        assert_eq!(tray_label("recording_pause", "en"), "Pause Recording");
        assert_eq!(tray_label("recording_resume", "en"), "Resume Recording");
        assert_eq!(tray_label("avatar", "en"), "Desktop Avatar");
        assert_eq!(tray_label("show", "ar"), "إظهار النافذة");
        assert_eq!(tray_label("pause_15m", "zh-CN"), "暂停 15 分钟");
        assert_eq!(tray_label("screenshots", "zh-TW"), "啟用截圖");
    }

    #[test]
    fn tray_status_and_tooltip_reflect_active_timed_pause_and_stopped_states() {
        assert_eq!(
            format_tray_status_line(true, false, None, 1000, 3_900, "zh-CN"),
            "● 记录中 · 今日 1时5分"
        );
        assert_eq!(
            format_tray_status_line(true, true, Some(1000 + 850), 1000, 0, "zh-CN"),
            "⏸ 已暂停 · 15 分钟后恢复"
        );
        assert_eq!(
            format_tray_tooltip(true, true, Some(1000 + 850), 1000, 0, "en"),
            "Work Review — Paused · resumes in 15m"
        );
        assert_eq!(
            format_tray_status_line(false, false, None, 1000, 0, "en"),
            "○ Recording Stopped"
        );
    }

    #[test]
    fn embedded_tray_icons_decode_as_valid_png_at_expected_dimensions() {
        let tpl = image::load_from_memory_with_format(
            include_bytes!("../icons/tray-template.png"),
            image::ImageFormat::Png,
        )
        .expect("tray-template.png should decode");
        let tpl_paused = image::load_from_memory_with_format(
            include_bytes!("../icons/tray-template-paused.png"),
            image::ImageFormat::Png,
        )
        .expect("tray-template-paused.png should decode");
        let color = image::load_from_memory_with_format(
            include_bytes!("../icons/tray-color.png"),
            image::ImageFormat::Png,
        )
        .expect("tray-color.png should decode");
        let color_paused = image::load_from_memory_with_format(
            include_bytes!("../icons/tray-color-paused.png"),
            image::ImageFormat::Png,
        )
        .expect("tray-color-paused.png should decode");

        assert_eq!((tpl.width(), tpl.height()), (44, 44));
        assert_eq!((tpl_paused.width(), tpl_paused.height()), (44, 44));
        assert_eq!((color.width(), color.height()), (64, 64));
        assert_eq!((color_paused.width(), color_paused.height()), (64, 64));
    }

    fn build_test_app_state(is_recording: bool, is_paused: bool) -> Arc<Mutex<AppState>> {
        let temp_dir =
            std::env::temp_dir().join(format!("work_review_tray_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db = work_review_core::database::Database::new(&temp_dir.join("test.db"))
            .expect("create db");
        let config = AppConfig::default();
        let privacy_filter = work_review_core::privacy::PrivacyFilter::from_config(&config.privacy);
        let screenshot_service =
            crate::screenshot::ScreenshotService::new(&temp_dir, &config.storage);
        let storage_manager =
            crate::storage::StorageManager::new(&temp_dir, config.storage.clone());
        Arc::new(Mutex::new(AppState {
            config,
            config_load_status: work_review_core::config::ConfigLoadStatus::Loaded,
            data_epoch: 0,
            is_data_maintenance: false,
            database: db,
            privacy_filter,
            screenshot_service,
            storage_manager,
            data_dir: temp_dir.clone(),
            config_path: temp_dir.join("config.json"),
            is_recording,
            is_paused,
            pause_until: None,
            avatar_state: crate::avatar_engine::default_avatar_state(),
            avatar_generating_report: false,
            generating_report: false,
            localhost_api_runtime: crate::localhost_api::LocalhostApiRuntime::default(),
            telegram_bot_runtime: crate::telegram_bot::TelegramBotRuntime::default(),
            wecom_bot_runtime: crate::wecom_aibot::WecomBotRuntime::default(),
            cached_active_window: None,
        }))
    }

    #[test]
    fn timed_pause_refuses_to_auto_start_when_recording_is_stopped() {
        let state = build_test_app_state(false, false);
        let applied = apply_timed_pause(&state, 15, 1_000);
        assert!(!applied);
        let guard = state.lock().unwrap();
        assert!(!guard.is_recording);
        assert!(!guard.is_paused);
        assert_eq!(guard.pause_until, None);
    }

    #[test]
    fn timed_pause_clamps_minutes_and_auto_resumes_at_deadline() {
        let state = build_test_app_state(true, false);
        assert!(apply_timed_pause(&state, 0, 1_000));
        assert_eq!(state.lock().unwrap().pause_until, Some(1_060));

        assert!(apply_timed_pause(&state, 99_999, 1_000));
        assert_eq!(
            state.lock().unwrap().pause_until,
            Some(1_000 + 24 * 60 * 60)
        );

        assert!(apply_timed_pause(&state, 15, i64::MAX - 10));
        assert_eq!(state.lock().unwrap().pause_until, Some(i64::MAX));

        assert!(apply_timed_pause(&state, 15, 2_000));
        assert!(!check_timed_pause_expiry(&state, 2_899));
        assert!(state.lock().unwrap().is_paused);

        assert!(check_timed_pause_expiry(&state, 2_900));
        let guard = state.lock().unwrap();
        assert!(guard.is_recording);
        assert!(!guard.is_paused);
        assert_eq!(guard.pause_until, None);
    }

    #[test]
    fn check_timed_pause_expiry_cleans_stale_deadline_when_already_resumed() {
        let state = build_test_app_state(true, false);
        state.lock().unwrap().pause_until = Some(5_000);
        assert!(!check_timed_pause_expiry(&state, 4_000));
        assert_eq!(state.lock().unwrap().pause_until, None);
    }
}
