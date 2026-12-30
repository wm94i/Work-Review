//! Auto-extracted from the historical `commands.rs`. Behavior unchanged.

#[cfg(target_os = "linux")]
use super::avatar::{
    gnome_avatar_extension_needs_relogin, is_gnome_avatar_extension_enabled,
    is_gnome_avatar_extension_installed,
};
#[cfg(target_os = "linux")]
use crate::linux_session::{current_linux_desktop_environment, current_linux_desktop_session};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;
use work_review_core::error::AppError;

const APP_ICON_CANVAS_SIZE: u32 = 256;
const APP_ICON_SAFE_SIZE: u32 = 208;
const APP_ICON_ALPHA_THRESHOLD: u8 = 8;
#[cfg(any(target_os = "macos", test))]
const MACOS_ICON_SOURCE_SIZE: u32 = 512;
#[cfg(any(target_os = "macos", test))]
const MACOS_ICON_CACHE_VERSION: &str = "v5";
#[cfg(any(target_os = "windows", test))]
const WINDOWS_ICON_CACHE_VERSION: &str = "v9";
#[cfg(any(target_os = "linux", test))]
const LINUX_ICON_CACHE_VERSION: &str = "v2";

fn app_icon_alpha_bounds(image: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let mut left = image.width();
    let mut top = image.height();
    let mut right = 0;
    let mut bottom = 0;
    let mut found = false;

    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] <= APP_ICON_ALPHA_THRESHOLD {
            continue;
        }
        found = true;
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }

    found.then_some((left, top, right, bottom))
}

fn normalize_app_icon_rgba(image: image::RgbaImage) -> Option<Vec<u8>> {
    let (left, top, right, bottom) = app_icon_alpha_bounds(&image)?;
    let visible_width = right - left + 1;
    let visible_height = bottom - top + 1;
    let cropped =
        image::imageops::crop_imm(&image, left, top, visible_width, visible_height).to_image();

    let (target_width, target_height) = if visible_width >= visible_height {
        (
            APP_ICON_SAFE_SIZE,
            ((u64::from(visible_height) * u64::from(APP_ICON_SAFE_SIZE)
                + u64::from(visible_width) / 2)
                / u64::from(visible_width))
            .max(1) as u32,
        )
    } else {
        (
            ((u64::from(visible_width) * u64::from(APP_ICON_SAFE_SIZE)
                + u64::from(visible_height) / 2)
                / u64::from(visible_height))
            .max(1) as u32,
            APP_ICON_SAFE_SIZE,
        )
    };

    let resized = image::imageops::resize(
        &cropped,
        target_width,
        target_height,
        image::imageops::FilterType::Lanczos3,
    );
    let mut canvas = image::RgbaImage::new(APP_ICON_CANVAS_SIZE, APP_ICON_CANVAS_SIZE);
    let x = (APP_ICON_CANVAS_SIZE - target_width) / 2;
    let y = (APP_ICON_CANVAS_SIZE - target_height) / 2;
    image::imageops::overlay(&mut canvas, &resized, i64::from(x), i64::from(y));

    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(canvas)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .ok()?;
    Some(cursor.into_inner())
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn normalize_app_icon_png(png_data: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(png_data, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    normalize_app_icon_rgba(image)
}

#[cfg(target_os = "linux")]
fn normalize_app_icon_image_bytes(raw_bytes: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(raw_bytes).ok()?.into_rgba8();
    normalize_app_icon_rgba(image)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LinuxSessionSupportInfo {
    pub platform: String,
    pub session_type: String,
    pub desktop_environment: String,
    pub active_window_provider: String,
    pub active_window_supported: bool,
    pub screenshot_supported: bool,
    pub browser_url_support_level: String,
    pub avatar_input_provider: String,
    pub avatar_input_support_level: String,
    pub avatar_keyboard_supported: bool,
    pub avatar_mouse_supported: bool,
    pub gnome_avatar_extension_installed: bool,
    pub gnome_avatar_extension_enabled: bool,
    pub gnome_avatar_extension_needs_relogin: bool,
}

#[tauri::command]
pub async fn get_runtime_platform() -> Result<String, AppError> {
    Ok(std::env::consts::OS.to_string())
}

#[tauri::command]
pub async fn get_linux_session_support() -> Result<LinuxSessionSupportInfo, AppError> {
    #[cfg(target_os = "linux")]
    {
        let session = current_linux_desktop_session();
        let desktop_environment = current_linux_desktop_environment();
        let active_window_provider =
            crate::monitor::current_linux_active_window_provider(session, desktop_environment);
        let avatar_input_support = crate::avatar_input::current_linux_avatar_input_support();
        let screenshot_support = crate::screenshot::current_linux_screenshot_support();
        let gnome_avatar_extension_installed = desktop_environment
            == crate::linux_session::LinuxDesktopEnvironment::Gnome
            && is_gnome_avatar_extension_installed();
        let gnome_avatar_extension_enabled = desktop_environment
            == crate::linux_session::LinuxDesktopEnvironment::Gnome
            && is_gnome_avatar_extension_enabled();
        let gnome_avatar_extension_needs_relogin = gnome_avatar_extension_needs_relogin(
            desktop_environment,
            gnome_avatar_extension_installed,
            gnome_avatar_extension_enabled,
            &avatar_input_support,
        );
        let active_window_supported = active_window_provider.is_some();
        let browser_url_support_level = if active_window_supported {
            "mixed"
        } else {
            "limited"
        };

        Ok(LinuxSessionSupportInfo {
            platform: "linux".to_string(),
            session_type: session.as_str().to_string(),
            desktop_environment: desktop_environment.as_str().to_string(),
            active_window_provider: active_window_provider.unwrap_or("none").to_string(),
            active_window_supported,
            screenshot_supported: screenshot_support.supported,
            browser_url_support_level: browser_url_support_level.to_string(),
            avatar_input_provider: avatar_input_support.provider.to_string(),
            avatar_input_support_level: avatar_input_support.support_level.to_string(),
            avatar_keyboard_supported: avatar_input_support.keyboard_supported,
            avatar_mouse_supported: avatar_input_support.mouse_supported,
            gnome_avatar_extension_installed,
            gnome_avatar_extension_enabled,
            gnome_avatar_extension_needs_relogin,
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        Ok(LinuxSessionSupportInfo {
            platform: std::env::consts::OS.to_string(),
            session_type: "not_applicable".to_string(),
            desktop_environment: "not_applicable".to_string(),
            active_window_provider: "not_applicable".to_string(),
            active_window_supported: false,
            screenshot_supported: false,
            browser_url_support_level: "not_applicable".to_string(),
            avatar_input_provider: "not_applicable".to_string(),
            avatar_input_support_level: "not_applicable".to_string(),
            avatar_keyboard_supported: false,
            avatar_mouse_supported: false,
            gnome_avatar_extension_installed: false,
            gnome_avatar_extension_enabled: false,
            gnome_avatar_extension_needs_relogin: false,
        })
    }
}

/// 检查 macOS 系统权限状态（屏幕录制 + 辅助功能）
/// Windows 上始终返回全部已授权
#[tauri::command]
pub async fn check_permissions() -> Result<serde_json::Value, AppError> {
    let screen_capture = crate::screenshot::has_screen_capture_permission();
    let accessibility = crate::screenshot::has_accessibility_permission(false);
    let input_monitoring = crate::screenshot::has_input_monitoring_permission();

    #[cfg(target_os = "linux")]
    let screenshot_supported = crate::screenshot::current_linux_screenshot_support().supported;
    #[cfg(not(target_os = "linux"))]
    let screenshot_supported = screen_capture;

    #[cfg(target_os = "linux")]
    let avatar_input_supported =
        crate::avatar_input::current_linux_avatar_input_support().support_level != "none";
    #[cfg(target_os = "macos")]
    let avatar_input_supported = accessibility && input_monitoring;
    #[cfg(target_os = "windows")]
    let avatar_input_supported = true;
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let avatar_input_supported = false;

    let all_granted = if cfg!(target_os = "macos") {
        screen_capture && accessibility && input_monitoring
    } else {
        screenshot_supported && avatar_input_supported
    };

    Ok(serde_json::json!({
        "screen_capture": screen_capture,
        "accessibility": accessibility,
        "input_monitoring": input_monitoring,
        "screenshot_supported": screenshot_supported,
        "avatar_input_supported": avatar_input_supported,
        "all_granted": all_granted,
        "platform": std::env::consts::OS,
    }))
}

fn compute_macos_permission_guide_should_prompt(
    is_macos: bool,
    startup_ctx: &crate::StartupPermissionGuideContext,
    screen_capture: bool,
    accessibility: bool,
    input_monitoring: bool,
) -> bool {
    if !is_macos || !startup_ctx.startup_permissions_initialized {
        return false;
    }
    let missing_any = !screen_capture || !accessibility || !input_monitoring;
    if !missing_any {
        return false;
    }
    startup_ctx.just_updated_from.is_some()
        || startup_ctx.should_prompt_screen_capture
        || !accessibility
        || !input_monitoring
}

/// 返回 macOS 启动/升级后的权限引导上下文（非 macOS 平台返回无需提示）。
#[tauri::command]
pub async fn get_macos_permission_guide_state(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<serde_json::Value, AppError> {
    let avatar_enabled = {
        let s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        s.config.avatar_enabled
    };
    let startup_ctx = crate::STARTUP_PERMISSION_GUIDE
        .get()
        .cloned()
        .unwrap_or_default();

    let (screen_capture, accessibility, input_monitoring, is_adhoc_signed, local_signing_status) =
        tokio::task::spawn_blocking(|| {
            (
                crate::screenshot::has_screen_capture_permission(),
                crate::screenshot::has_accessibility_permission(false),
                crate::screenshot::has_input_monitoring_permission(),
                crate::screenshot::is_current_app_adhoc_signed(),
                crate::macos_signing::get_status(),
            )
        })
        .await
        .map_err(|e| AppError::Unknown(format!("读取权限状态失败: {e}")))?;

    let should_prompt = compute_macos_permission_guide_should_prompt(
        cfg!(target_os = "macos"),
        &startup_ctx,
        screen_capture,
        accessibility,
        input_monitoring,
    );

    Ok(serde_json::json!({
        "platform": std::env::consts::OS,
        "currentVersion": env!("CARGO_PKG_VERSION"),
        "justUpdatedFrom": startup_ctx.just_updated_from,
        "shouldPrompt": should_prompt,
        "avatarEnabled": avatar_enabled,
        "isAdhocSigned": is_adhoc_signed,
        "isLocalSigned": local_signing_status.is_local_signed,
        "canEnableLocalSigning": local_signing_status.can_enable,
        "screenCapture": screen_capture,
        "accessibility": accessibility,
        "inputMonitoring": input_monitoring,
    }))
}

/// 查询当前 macOS 本机固定签名证书状态（非 macOS 返回 `supported: false`）。
#[tauri::command]
pub async fn get_macos_local_signing_status(
) -> Result<crate::macos_signing::MacosLocalSigningStatus, AppError> {
    tokio::task::spawn_blocking(crate::macos_signing::get_status)
        .await
        .map_err(|e| AppError::Unknown(format!("查询本机签名状态失败: {e}")))
}

/// 在 macOS 上一键生成/复用本机代码签名证书、重签独立副本并原子替换当前 `.app`。
#[tauri::command]
pub async fn enable_macos_local_signing(
    app: tauri::AppHandle,
) -> Result<crate::macos_signing::MacosLocalSigningActionResult, AppError> {
    let bundle_id = app.config().identifier.clone();
    tokio::task::spawn_blocking(move || crate::macos_signing::enable_local_signing(&bundle_id))
        .await
        .map_err(|e| AppError::Unknown(format!("开启本机签名证书任务异常: {e}")))?
}

/// 移除登录钥匙串中的本机签名证书（保留当前已授权限，下次应用内更新回退默认签名）。
#[tauri::command]
pub async fn remove_macos_local_signing(
) -> Result<crate::macos_signing::MacosLocalSigningActionResult, AppError> {
    tokio::task::spawn_blocking(crate::macos_signing::remove_local_signing)
        .await
        .map_err(|e| AppError::Unknown(format!("移除本机签名证书任务异常: {e}")))?
}

#[cfg(target_os = "macos")]
fn macos_permission_settings_url(permission: &str) -> Option<&'static str> {
    match permission {
        "screen_capture" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        }
        "accessibility" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        }
        "input_monitoring" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
        }
        _ => None,
    }
}

/// 打开系统权限设置页。
/// `reset_stale` 默认为 false，避免用户在刚授权但尚未重启期间重复点击「前往设置」误清刚授予的权限；
/// 仅在用户显式点击「清理旧记录并打开设置」时才对缺失且为 ad-hoc 签名的条目执行 `tccutil reset`。
#[tauri::command]
pub async fn open_permission_settings(
    app: tauri::AppHandle,
    permission: String,
    reset_stale: Option<bool>,
) -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    {
        let target = macos_permission_settings_url(&permission)
            .ok_or_else(|| AppError::Unknown(format!("不支持的权限类型: {permission}")))?;

        if reset_stale.unwrap_or(false) {
            let bundle_id = app.config().identifier.clone();
            let perm_for_reset = permission.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::screenshot::reset_stale_adhoc_tcc_if_missing(&bundle_id, &perm_for_reset)
            })
            .await;
        }

        match permission.as_str() {
            "screen_capture" => crate::screenshot::request_screen_capture_permission(),
            "accessibility" => {
                crate::screenshot::has_accessibility_permission(true);
            }
            "input_monitoring" => crate::screenshot::request_input_monitoring_permission(),
            _ => {}
        }

        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map_err(|e| AppError::Unknown(format!("打开系统权限设置失败: {e}")))?;

        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, permission, reset_stale);
        Err(AppError::Unknown(
            "当前平台暂不支持直接跳转系统权限设置".to_string(),
        ))
    }
}

/// 设置 Dock 图标可见性 (仅 macOS)
#[tauri::command]
#[allow(unused_variables)]
#[allow(unexpected_cfgs)]
pub fn set_dock_visibility(visible: bool) -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    {
        apply_dock_visibility(visible, true);
        log::info!("Dock 图标可见性已设置为: {visible}");
    }

    #[cfg(not(target_os = "macos"))]
    {
        log::warn!("set_dock_visibility 仅支持 macOS");
    }

    Ok(())
}

#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)]
fn refresh_dock_icon(activate: bool) {
    use cocoa::appkit::{NSApp, NSImage};
    use cocoa::base::nil;
    use cocoa::foundation::{NSAutoreleasePool, NSString};
    use objc::runtime::Object;

    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let app: *mut Object = NSApp();

        // 使用 NSBundle.mainBundle 获取图标路径，显式 release alloc+init 对象避免 MRR 泄漏
        let icon_name: *mut Object = NSString::alloc(nil).init_str("icon");
        let icon_type: *mut Object = NSString::alloc(nil).init_str("icns");
        let bundle: *mut Object = objc::msg_send![objc::class!(NSBundle), mainBundle];
        let resource: *mut Object = objc::msg_send![
            bundle,
            pathForResource: icon_name
            ofType: icon_type
        ];
        let _: () = objc::msg_send![icon_name, release];
        let _: () = objc::msg_send![icon_type, release];

        // 如果 bundle 中找不到，尝试硬编码路径
        let mut fallback_path: *mut Object = nil;
        let path_to_use = if resource != nil {
            resource
        } else {
            fallback_path = NSString::alloc(nil)
                .init_str("/Applications/Work Review.app/Contents/Resources/icon.icns");
            fallback_path
        };

        let image: *mut Object = NSImage::alloc(nil).initByReferencingFile_(path_to_use);
        if image != nil {
            let _: () = objc::msg_send![app, setApplicationIconImage: image];
            let _: () = objc::msg_send![image, release];
            log::info!("已重新设置 Dock 图标");
        }
        if fallback_path != nil {
            let _: () = objc::msg_send![fallback_path, release];
        }

        if activate {
            let _: () = objc::msg_send![app, activateIgnoringOtherApps: true];
        }

        let _: () = objc::msg_send![pool, drain];
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn apply_dock_visibility(visible: bool, activate: bool) {
    use cocoa::appkit::{NSApp, NSApplication, NSApplicationActivationPolicy};
    use objc::runtime::Object;

    unsafe {
        let app: *mut Object = NSApp();

        if visible {
            // 显示 Dock 图标: 切换回 Regular 策略
            app.setActivationPolicy_(
                NSApplicationActivationPolicy::NSApplicationActivationPolicyRegular,
            );

            // 切换 ActivationPolicy 后主动重载图标，避免启动后 Dock 残留旧图标缓存
            refresh_dock_icon(activate);
        } else {
            // 隐藏 Dock 图标: 切换到 Accessory 策略
            app.setActivationPolicy_(
                NSApplicationActivationPolicy::NSApplicationActivationPolicyAccessory,
            );
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn apply_dock_visibility(_visible: bool, _activate: bool) {}

/// 获取应用图标（Base64 PNG）
/// 返回应用的图标，如果获取失败返回空字符串；统一放入阻塞线程池执行，避免 Win32/AppKit/文件系统 I/O 阻塞异步调度。
#[tauri::command]
pub async fn get_app_icon(
    app_name: String,
    executable_path: Option<String>,
) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || get_app_icon_sync(&app_name, executable_path.as_deref()))
        .await
        .map_err(|e| AppError::Unknown(format!("图标加载任务异常: {e}")))?
}

fn sanitize_icon_cache_name(value: &str) -> String {
    let safe_name: String = value
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();

    if safe_name.is_empty() {
        "icon".to_string()
    } else {
        safe_name
    }
}

fn build_icon_cache_key(app_name: &str, executable_path: Option<&str>) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let safe_name = sanitize_icon_cache_name(app_name);
    let Some(path) = executable_path
        .map(str::trim)
        .filter(|path| !path.is_empty())
    else {
        return safe_name;
    };

    let mut hasher = DefaultHasher::new();
    path.to_lowercase().hash(&mut hasher);
    format!("{safe_name}_{:016x}", hasher.finish())
}

#[cfg(any(target_os = "macos", test))]
fn normalize_macos_app_lookup_name(value: &str) -> String {
    let trimmed = value.trim().trim_end_matches(".app");
    let mut normalized = String::new();
    let mut last_was_space = false;

    for ch in trimmed.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() {
            normalized.push(ch);
            last_was_space = false;
        } else if !last_was_space {
            normalized.push(' ');
            last_was_space = true;
        }
    }

    normalized.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(any(target_os = "macos", test))]
fn push_normalized_macos_lookup_name(target: &mut Vec<String>, value: &str) {
    let normalized = normalize_macos_app_lookup_name(value);
    if normalized.is_empty() || target.iter().any(|existing| existing == &normalized) {
        return;
    }
    target.push(normalized);
}

#[cfg(any(target_os = "macos", test))]
fn macos_lookup_name_variants(value: &str) -> Vec<String> {
    const ALIAS_GROUPS: &[&[&str]] = &[
        &["腾讯视频", "QQLive", "Tencent Video"],
        &["Cent", "Cent Browser", "centbrowser"],
        &["WeChat", "微信", "Weixin"],
        &["WeCom", "企业微信", "WXWork"],
        &["Feishu", "飞书", "Lark"],
        &["DingTalk", "钉钉"],
        &["Finder", "访达"],
        &["Notes", "备忘录"],
        &["Mail", "邮件", "Apple Mail"],
        &["Calendar", "日历"],
        &["Reminders", "提醒事项"],
        &["Messages", "信息"],
        &["Photos", "照片"],
        &["Preview", "预览"],
        &["Terminal", "终端"],
        &[
            "System Settings",
            "System Preferences",
            "系统设置",
            "系统偏好设置",
        ],
        &["VS Code", "Visual Studio Code", "Code"],
        &["NetEase Cloud Music", "网易云音乐", "NeteaseMusic"],
        &["QQ Music", "QQ音乐", "QQMusic"],
        &["Microsoft Word", "Word"],
        &["Microsoft Excel", "Excel"],
        &["Microsoft PowerPoint", "PowerPoint"],
        &["Microsoft Outlook", "Outlook"],
        &["WPS Office", "wpsoffice"],
    ];

    let normalized = normalize_macos_app_lookup_name(value);
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut variants = Vec::new();
    push_normalized_macos_lookup_name(&mut variants, value);

    for group in ALIAS_GROUPS {
        if !group
            .iter()
            .any(|alias| normalize_macos_app_lookup_name(alias) == normalized)
        {
            continue;
        }

        for alias in *group {
            push_normalized_macos_lookup_name(&mut variants, alias);
        }
    }

    variants
}

#[cfg(any(target_os = "macos", test))]
fn macos_significant_name_tokens(value: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &["app", "browser", "desktop", "helper", "tools"];

    let mut tokens = Vec::new();
    for token in normalize_macos_app_lookup_name(value).split_whitespace() {
        if token.len() < 2 || STOPWORDS.contains(&token) {
            continue;
        }
        if !tokens.iter().any(|existing| existing == token) {
            tokens.push(token.to_string());
        }
    }
    tokens
}

#[cfg(target_os = "macos")]
fn macos_bundle_path_from_executable(executable_path: &str) -> Option<PathBuf> {
    let path = Path::new(executable_path);
    for ancestor in path.ancestors() {
        let is_app_bundle = ancestor
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("app"))
            .unwrap_or(false);
        if is_app_bundle {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn score_normalized_macos_app_bundle_name(normalized_app: &str, normalized_bundle: &str) -> i32 {
    if normalized_app.is_empty() || normalized_bundle.is_empty() {
        return 0;
    }

    let mut score = 0;
    if normalized_app == normalized_bundle {
        score += 1000;
    }

    let app_tokens = macos_significant_name_tokens(normalized_app);
    let bundle_tokens = macos_significant_name_tokens(normalized_bundle);
    let overlap_count = bundle_tokens
        .iter()
        .filter(|token| app_tokens.iter().any(|candidate| candidate == *token))
        .count() as i32;
    score += overlap_count * 160;

    if let (Some(app_first_token), Some(bundle_first_token)) =
        (app_tokens.first(), bundle_tokens.first())
    {
        if app_first_token == bundle_first_token {
            score += 80;
        }
    }

    score
}

#[cfg(any(target_os = "macos", test))]
fn macos_score_app_bundle_name(app_name: &str, bundle_name: &str) -> i32 {
    let app_variants = macos_lookup_name_variants(app_name);
    let bundle_variants = macos_lookup_name_variants(bundle_name);

    let mut best_score = 0;
    for normalized_app in &app_variants {
        for normalized_bundle in &bundle_variants {
            best_score = best_score.max(score_normalized_macos_app_bundle_name(
                normalized_app,
                normalized_bundle,
            ));
        }
    }

    best_score
}

#[cfg(target_os = "macos")]
fn collect_macos_app_bundles(root: &Path, depth: usize, bundles: &mut Vec<PathBuf>) {
    if depth == 0 || !root.exists() {
        return;
    }

    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let is_app_bundle = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("app"))
            .unwrap_or(false);
        if is_app_bundle {
            bundles.push(path);
            continue;
        }

        collect_macos_app_bundles(&path, depth.saturating_sub(1), bundles);
    }
}

#[cfg(target_os = "macos")]
fn macos_icon_app_path_candidates(app_name: &str, executable_path: Option<&str>) -> Vec<String> {
    let mut candidates: Vec<(i32, String)> = Vec::new();

    if let Some(path) = executable_path.and_then(macos_bundle_path_from_executable) {
        // 仅当 executable_path 解析出的 bundle 与 app_name 匹配时才赋予最高优先级。
        // 活动采集偶发写入脏数据（如浏览器活动的 executable_path 记录成 IDE 路径），
        // 若无条件信任，浏览器会错误显示编译器图标；不匹配时改用名称评分兜底。
        let bundle_name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if macos_score_app_bundle_name(app_name, bundle_name) > 0 {
            candidates.push((i32::MAX, path.to_string_lossy().to_string()));
        }
    }

    let mut search_roots = vec![
        (PathBuf::from("/Applications"), 3),
        (PathBuf::from("/System/Applications"), 3),
        (PathBuf::from("/System/Applications/Utilities"), 2),
        (PathBuf::from("/System/Library/CoreServices"), 1),
    ];
    if let Some(home_dir) = dirs::home_dir() {
        search_roots.push((home_dir.join("Applications"), 3));
    }

    let mut bundles = Vec::new();
    for (root, depth) in search_roots {
        collect_macos_app_bundles(&root, depth, &mut bundles);
    }

    for bundle in bundles {
        let Some(bundle_name) = bundle.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        let score = macos_score_app_bundle_name(app_name, bundle_name);
        if score <= 0 {
            continue;
        }
        candidates.push((score, bundle.to_string_lossy().to_string()));
    }

    candidates.sort_by(|(score_a, path_a), (score_b, path_b)| {
        score_b
            .cmp(score_a)
            .then_with(|| path_a.len().cmp(&path_b.len()))
            .then_with(|| path_a.cmp(path_b))
    });

    let mut deduped = Vec::new();
    for (_, path) in candidates {
        if deduped.iter().any(|existing| existing == &path) {
            continue;
        }
        deduped.push(path);
    }
    deduped
}

/// 通过 macOS 原生 `NSWorkspace.iconForFile:` 直接提取应用图标（支持 `.icns`、`Assets.car`、`CFBundleIconName` 与 `.icon`），
/// 零外部子进程开销；仅在失败时由调用方回退 `.icns` + `sips`。
#[cfg(target_os = "macos")]
fn extract_macos_workspace_icon_base64(app_path: &str) -> Option<String> {
    use cocoa::base::{id, nil};
    use cocoa::foundation::{NSAutoreleasePool, NSSize, NSString};
    use objc::{class, msg_send, sel, sel_impl};

    // NSBitmapImageFileTypePNG = 4
    const NS_BITMAP_IMAGE_FILE_TYPE_PNG: usize = 4;

    let (pool, ns_path) = unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let ns_path = NSString::alloc(nil).init_str(app_path);
        (pool, ns_path)
    };

    let result = (|| -> Option<String> {
        if ns_path == nil {
            return None;
        }
        let png_bytes: Vec<u8> = unsafe {
            let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            if workspace == nil {
                return None;
            }
            let icon: id = msg_send![workspace, iconForFile: ns_path];
            if icon == nil {
                return None;
            }
            let icon_copy: id = msg_send![icon, copy];
            let target_icon = if icon_copy != nil { icon_copy } else { icon };
            let size = NSSize::new(
                f64::from(MACOS_ICON_SOURCE_SIZE),
                f64::from(MACOS_ICON_SOURCE_SIZE),
            );
            let _: () = msg_send![target_icon, setSize: size];
            let tiff_data: id = msg_send![target_icon, TIFFRepresentation];
            if icon_copy != nil {
                let _: () = msg_send![icon_copy, release];
            }
            if tiff_data == nil {
                return None;
            }
            let bitmap_rep: id = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff_data];
            if bitmap_rep == nil {
                return None;
            }
            let png_data: id = msg_send![
                bitmap_rep,
                representationUsingType: NS_BITMAP_IMAGE_FILE_TYPE_PNG
                properties: nil
            ];
            if png_data == nil {
                return None;
            }
            let length: usize = msg_send![png_data, length];
            let bytes_ptr: *const u8 = msg_send![png_data, bytes];
            if length == 0 || bytes_ptr.is_null() {
                return None;
            }
            std::slice::from_raw_parts(bytes_ptr, length).to_vec()
        };
        let normalized_png = normalize_app_icon_png(&png_bytes)?;
        Some(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            &normalized_png,
        ))
    })();

    unsafe {
        if ns_path != nil {
            let _: () = msg_send![ns_path, release];
        }
        let _: () = msg_send![pool, drain];
    }
    result
}

/// macOS 实现：优先使用原生 NSWorkspace（覆盖 Assets.car / .icns / .icon），回退 Info.plist + sips（带磁盘缓存）
#[cfg(target_os = "macos")]
fn get_app_icon_sync(app_name: &str, executable_path: Option<&str>) -> Result<String, AppError> {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static MACOS_ICON_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    let cache_dir = ensure_icon_cache_dir(&format!("icons_{MACOS_ICON_CACHE_VERSION}"));

    let cache_key = build_icon_cache_key(
        &work_review_core::categorize::normalize_display_app_name(app_name),
        executable_path,
    );
    let cache_file = cache_dir.join(format!("{cache_key}.b64"));

    // 检查缓存：带 24h TTL 校验，避免过期或陈旧缓存长期滞留
    if let Some(cached) = read_fresh_icon_cache(&cache_file) {
        log::debug!("从缓存读取图标: {app_name}");
        return Ok(cached);
    }

    let app_path = macos_icon_app_path_candidates(app_name, executable_path)
        .into_iter()
        .find(|candidate| Path::new(candidate).exists())
        .unwrap_or_default();

    if app_path.is_empty() {
        log::debug!("未找到应用路径: {app_name}");
        return Ok(String::new());
    }

    log::debug!("找到应用路径: {app_name} -> {app_path}");

    if let Some(base64_str) = extract_macos_workspace_icon_base64(&app_path) {
        if base64_str.len() > 100 {
            write_icon_cache_atomic(&cache_file, &base64_str);
            log::debug!(
                "原生 NSWorkspace 图标已缓存: {} ({} bytes)",
                app_name,
                base64_str.len()
            );
            return Ok(base64_str);
        }
    }

    // 回退路径：Info.plist CFBundleIconFile / Resources/*.icns + sips
    let info_plist = format!("{app_path}/Contents/Info.plist");
    let icon_name = if Path::new(&info_plist).exists() {
        let defaults_output = Command::new("defaults")
            .args(["read", &info_plist, "CFBundleIconFile"])
            .output();

        if let Ok(output) = defaults_output {
            if output.status.success() {
                let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if name.ends_with(".icns") {
                    name
                } else if !name.is_empty() {
                    format!("{name}.icns")
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let icns_path = if !icon_name.is_empty() {
        format!("{app_path}/Contents/Resources/{icon_name}")
    } else {
        let find_output = Command::new("find")
            .args([
                &format!("{app_path}/Contents/Resources"),
                "-name",
                "*.icns",
                "-maxdepth",
                "1",
            ])
            .output()
            .map_err(|e| AppError::Unknown(format!("查找图标失败: {e}")))?;

        String::from_utf8_lossy(&find_output.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .to_string()
    };

    if icns_path.is_empty() || !Path::new(&icns_path).exists() {
        log::debug!("未找到图标文件: {app_name}");
        return Ok(String::new());
    }

    log::debug!("找到图标文件: {icns_path}");

    let temp_seq = MACOS_ICON_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_png = cache_dir.join(format!(
        ".sips_icon_{}_{}.png",
        std::process::id(),
        temp_seq
    ));

    let macos_icon_source_size = MACOS_ICON_SOURCE_SIZE.to_string();
    let sips_output = Command::new("sips")
        .arg("-s")
        .arg("format")
        .arg("png")
        .arg("-Z")
        .arg(macos_icon_source_size.as_str())
        .arg(&icns_path)
        .arg("--out")
        .arg(&temp_png)
        .output();

    if let Ok(result) = sips_output {
        if result.status.success() {
            if let Ok(png_data) = std::fs::read(&temp_png) {
                let _ = std::fs::remove_file(&temp_png);
                let Some(normalized_png) = normalize_app_icon_png(&png_data) else {
                    log::debug!("图标归一化失败: {app_name}");
                    return Ok(String::new());
                };
                let base64_str = base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    &normalized_png,
                );
                write_icon_cache_atomic(&cache_file, &base64_str);
                log::debug!("图标已缓存: {} ({} bytes)", app_name, base64_str.len());
                return Ok(base64_str);
            }
        } else {
            log::debug!("sips 转换失败: {}", String::from_utf8_lossy(&result.stderr));
        }
    }

    let _ = std::fs::remove_file(&temp_png);
    Ok(String::new())
}

/// 在用户私有缓存目录下创建图标缓存目录（Unix 上强制 `0o700`，避免 `/tmp` 暴露应用名或被同机用户投毒）。
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
fn ensure_icon_cache_dir(subdir: &str) -> PathBuf {
    let base_dir = dirs::cache_dir()
        .map(|dir| dir.join("work-review"))
        .unwrap_or_else(|| {
            let suffix = std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .ok()
                .map(|raw| sanitize_icon_cache_name(&raw))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| std::process::id().to_string());
            std::env::temp_dir().join(format!("work-review-{suffix}"))
        });
    let cache_dir = base_dir.join(subdir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        let _ = builder.create(&cache_dir);
        let _ = std::fs::set_permissions(&cache_dir, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = std::fs::create_dir_all(&cache_dir);
    }
    cache_dir
}

/// 原子写入图标缓存（独占创建临时文件 + Unix `0o600` + rename 替换），防止并发读取截断内容。
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
fn write_icon_cache_atomic(cache_file: &Path, content: &str) {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static ICON_CACHE_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);
    let Some(parent) = cache_file.parent() else {
        return;
    };
    let seq = ICON_CACHE_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = cache_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("icon");
    let temp_path = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let open_result = {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&temp_path)
    };

    let Ok(mut file) = open_result else {
        return;
    };
    if file.write_all(content.as_bytes()).is_err() || file.flush().is_err() {
        drop(file);
        let _ = std::fs::remove_file(&temp_path);
        return;
    }
    drop(file);

    if std::fs::rename(&temp_path, cache_file).is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
fn read_fresh_icon_cache(path: &Path) -> Option<String> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    if modified.elapsed().unwrap_or_default().as_secs() >= 86_400 {
        return None;
    }
    let cached = std::fs::read_to_string(path).ok()?;
    (cached.len() > 100).then_some(cached)
}

#[cfg(any(target_os = "windows", test))]
fn merge_windows_icon_lookup_candidates(
    executable_path: Option<&str>,
    known_icon_paths: Vec<String>,
) -> Vec<String> {
    let mut candidates = Vec::new();
    let mut push_candidate = |value: &str| {
        let candidate = value.trim().trim_matches('"').replace('/', "\\");
        if !candidate.is_empty() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    };

    if let Some(path) = executable_path {
        push_candidate(path);
    }

    for path in known_icon_paths {
        push_candidate(&path);
    }

    candidates
}

#[cfg(any(target_os = "windows", test))]
fn compare_version_dir_names(a: &str, b: &str) -> std::cmp::Ordering {
    let parse_nums = |name: &str| -> Vec<u64> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    };
    let nums_a = parse_nums(a);
    let nums_b = parse_nums(b);
    if !nums_a.is_empty() && !nums_b.is_empty() {
        let ord = nums_a.cmp(&nums_b);
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.cmp(b)
}

#[cfg(any(target_os = "windows", test))]
fn find_latest_exe_in_immediate_subdirs(parent_dir: &Path, exe_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(parent_dir).ok()?;
    let mut best: Option<(std::time::SystemTime, String, PathBuf)> = None;

    for entry in entries.flatten().take(64) {
        let dir_path = entry.path();
        if !dir_path.is_dir() {
            continue;
        }
        let candidate = dir_path.join(exe_name);
        if !candidate.is_file() {
            continue;
        }
        let modified = std::fs::metadata(&candidate)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let dir_name = entry.file_name().to_string_lossy().to_string();
        let replace = match &best {
            None => true,
            Some((best_time, best_name, _)) => {
                modified > *best_time
                    || (modified == *best_time
                        && compare_version_dir_names(&dir_name, best_name)
                            == std::cmp::Ordering::Greater)
            }
        };
        if replace {
            best = Some((modified, dir_name, candidate));
        }
    }

    best.map(|(_, _, path)| path)
}

/// 当 Electron / Squirrel / 微信 4.x 等应用自动更新后，数据库历史记录里的旧版本号路径失效；
/// 检查原目录的兄弟版本目录，快速定位当前最新版本的同名可执行文件。
#[cfg(any(target_os = "windows", test))]
fn find_sibling_versioned_executable(stale_path: &Path) -> Option<PathBuf> {
    let exe_name = stale_path.file_name()?.to_str()?;
    let parent = stale_path.parent()?;
    if let Some(grandparent) = parent.parent() {
        let direct_in_grandparent = grandparent.join(exe_name);
        if direct_in_grandparent.is_file() {
            return Some(direct_in_grandparent);
        }
        if let Some(found) = find_latest_exe_in_immediate_subdirs(grandparent, exe_name) {
            return Some(found);
        }
    }
    find_latest_exe_in_immediate_subdirs(parent, exe_name)
}

#[cfg(any(target_os = "windows", test))]
fn extract_appx_manifest_logo_candidates(
    manifest_xml: &str,
    relative_executable: &str,
) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct Package {
        #[serde(rename = "Applications")]
        applications: Applications,
    }

    #[derive(Deserialize)]
    struct Applications {
        #[serde(rename = "Application", default)]
        entries: Vec<Application>,
    }

    #[derive(Deserialize)]
    struct Application {
        #[serde(rename = "@Executable")]
        executable: Option<String>,
        #[serde(rename = "VisualElements")]
        visual_elements: Option<VisualElements>,
    }

    #[derive(Deserialize)]
    struct VisualElements {
        #[serde(rename = "@Square44x44Logo")]
        square_44: Option<String>,
        #[serde(rename = "@Square150x150Logo")]
        square_150: Option<String>,
        #[serde(rename = "@Square71x71Logo")]
        square_71: Option<String>,
        #[serde(rename = "@Logo")]
        logo: Option<String>,
    }

    let package: Package = quick_xml::de::from_str(manifest_xml).ok()?;
    let mut matches = package.applications.entries.into_iter().filter(|app| {
        app.executable.as_ref().is_some_and(|executable| {
            executable
                .replace('\\', "/")
                .eq_ignore_ascii_case(relative_executable)
        })
    });
    let app = matches.next()?;
    // 共用可执行文件的 Application 无法仅凭路径区分，交给 Shell 提取。
    if matches.next().is_some() {
        return None;
    }
    let logos = app.visual_elements?;
    Some(
        [
            logos.square_44,
            logos.square_150,
            logos.square_71,
            logos.logo,
        ]
        .into_iter()
        .flatten()
        .collect(),
    )
}

#[cfg(any(target_os = "windows", test))]
fn score_appx_logo_variant(file_stem_lower: &str, base_stem_lower: &str) -> Option<i32> {
    if file_stem_lower != base_stem_lower
        && !file_stem_lower.starts_with(&format!("{base_stem_lower}."))
    {
        return None;
    }

    // 避免选中高对比度黑白纯色图标
    if file_stem_lower.contains("contrast-black") || file_stem_lower.contains("contrast-white") {
        return None;
    }

    let mut score = 100;
    if file_stem_lower.contains("unplated") {
        score += 40;
    }
    if file_stem_lower.contains("lightunplated") {
        score += 10;
    }

    // 提取 targetsize-N 或 scale-N 数值，优先分辨率更高的资产
    for qualifier in ["targetsize-", "scale-"] {
        if let Some(pos) = file_stem_lower.find(qualifier) {
            let digits: String = file_stem_lower[pos + qualifier.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(value) = digits.parse::<i32>() {
                // scale-400 (800) > targetsize-256 (768) > scale-200 (400) > targetsize-64 (192)
                let weight = if qualifier == "targetsize-" {
                    value.min(512) * 3
                } else {
                    value.min(400) * 2
                };
                score += weight;
            }
        }
    }

    Some(score)
}

#[cfg(any(target_os = "windows", test))]
fn find_best_appx_logo_file(
    package_root: &Path,
    manifest_xml: &str,
    executable_path: &Path,
) -> Option<PathBuf> {
    let relative_executable = executable_path
        .strip_prefix(package_root)
        .ok()?
        .to_str()?
        .replace('\\', "/");
    for raw_rel in extract_appx_manifest_logo_candidates(manifest_xml, &relative_executable)? {
        let normalized_rel = raw_rel.trim().replace('\\', "/");
        let relative = Path::new(&normalized_rel);
        if relative.as_os_str().is_empty()
            || normalized_rel.contains(':')
            || !relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            continue;
        }
        let target_path = package_root.join(relative);
        let Some(asset_dir) = target_path.parent() else {
            continue;
        };
        let Some(base_stem) = target_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let base_stem_lower = base_stem.to_lowercase();

        let mut best: Option<(i32, PathBuf)> = None;
        if let Ok(entries) = std::fs::read_dir(asset_dir) {
            for entry in entries.flatten().take(256) {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let is_png = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false);
                if !is_png {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let Some(score) = score_appx_logo_variant(&stem.to_lowercase(), &base_stem_lower)
                else {
                    continue;
                };
                if best
                    .as_ref()
                    .is_none_or(|(best_score, _)| score > *best_score)
                {
                    best = Some((score, path));
                }
            }
        }
        if let Some((_, best_path)) = best {
            return Some(best_path);
        }
        if target_path.is_file() {
            return Some(target_path);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn extract_windows_appx_icon_base64(candidate_path: &Path) -> Option<String> {
    // 仅向上探测最多 2 级目录（覆盖包根目录与包内子目录如 bin/app）
    let mut dir = candidate_path.parent();
    for _ in 0..2 {
        let Some(current_dir) = dir else {
            break;
        };
        let manifest_path = current_dir.join("AppxManifest.xml");
        if manifest_path.is_file() {
            if let Some(encoded) = std::fs::read_to_string(&manifest_path)
                .ok()
                .and_then(|manifest_xml| {
                    find_best_appx_logo_file(current_dir, &manifest_xml, candidate_path)
                })
                .and_then(|logo_file| std::fs::read(&logo_file).ok())
                .and_then(|png_bytes| normalize_app_icon_png(&png_bytes))
                .map(|normalized| {
                    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &normalized)
                })
            {
                return Some(encoded);
            }
        }
        dir = current_dir.parent();
    }
    None
}

#[cfg(any(target_os = "windows", test))]
fn windows_candidate_exe_names(app_name: &str, executable_path: Option<&str>) -> Vec<String> {
    let mut names = Vec::new();
    let mut push_exe = |raw: &str| {
        let trimmed = raw.trim().trim_matches('"');
        if trimmed.is_empty() {
            return;
        }
        let with_ext = if trimmed.to_ascii_lowercase().ends_with(".exe") {
            trimmed.to_string()
        } else {
            format!("{trimmed}.exe")
        };
        if !names
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&with_ext))
        {
            names.push(with_ext);
        }
    };

    if let Some(path) = executable_path {
        if let Some(file_name) = path
            .trim()
            .trim_matches('"')
            .rsplit(['\\', '/'])
            .next()
            .filter(|name| !name.is_empty())
        {
            push_exe(file_name);
        }
    }

    let normalized_name = work_review_core::categorize::normalize_display_app_name(app_name);
    let trimmed = normalized_name
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .trim();
    let trimmed_lower = trimmed.to_lowercase();
    let compact: String = trimmed_lower
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();

    match trimmed_lower.as_str() {
        "微信" => {
            push_exe("Weixin.exe");
            push_exe("WeChat.exe");
        }
        "企业微信" => push_exe("WXWork.exe"),
        "飞书" => {
            push_exe("Feishu.exe");
            push_exe("Lark.exe");
        }
        "钉钉" => {
            push_exe("DingTalk.exe");
            push_exe("DingtalkLauncher.exe");
        }
        "腾讯会议" => push_exe("wemeetapp.exe"),
        "网易云音乐" => push_exe("cloudmusic.exe"),
        "qq音乐" => push_exe("QQMusic.exe"),
        "文件资源管理器" => push_exe("explorer.exe"),
        _ => {}
    }

    match compact.as_str() {
        "vscode" | "visualstudiocode" | "code" => push_exe("Code.exe"),
        "cursor" => push_exe("Cursor.exe"),
        "windsurf" => push_exe("Windsurf.exe"),
        "googlechrome" | "chrome" => push_exe("chrome.exe"),
        "microsoftedge" | "msedge" | "edge" => push_exe("msedge.exe"),
        "firefox" => push_exe("firefox.exe"),
        "brave" | "bravebrowser" => push_exe("brave.exe"),
        "zen" | "zenbrowser" => push_exe("zen.exe"),
        "arc" => push_exe("Arc.exe"),
        "opera" => push_exe("opera.exe"),
        "vivaldi" => push_exe("vivaldi.exe"),
        "wechat" | "weixin" => {
            push_exe("Weixin.exe");
            push_exe("WeChat.exe");
        }
        "wecom" | "wxwork" => push_exe("WXWork.exe"),
        "qq" => push_exe("QQ.exe"),
        "feishu" | "lark" => {
            push_exe("Feishu.exe");
            push_exe("Lark.exe");
        }
        "dingtalk" => push_exe("DingTalk.exe"),
        "telegram" | "telegramdesktop" => push_exe("Telegram.exe"),
        "discord" => push_exe("Discord.exe"),
        "slack" => push_exe("slack.exe"),
        "notion" => push_exe("Notion.exe"),
        "obsidian" => push_exe("Obsidian.exe"),
        "typora" => push_exe("Typora.exe"),
        "postman" => push_exe("Postman.exe"),
        "windowsterminal" => push_exe("WindowsTerminal.exe"),
        "powershell" => {
            push_exe("pwsh.exe");
            push_exe("powershell.exe");
        }
        "microsoftword" | "winword" | "word" => push_exe("WINWORD.EXE"),
        "microsoftexcel" | "excel" => push_exe("EXCEL.EXE"),
        "microsoftpowerpoint" | "powerpnt" | "powerpoint" => push_exe("POWERPNT.EXE"),
        "microsoftoutlook" | "outlook" => push_exe("OUTLOOK.EXE"),
        "wpsoffice" | "wps" => push_exe("wps.exe"),
        "potplayer" => {
            push_exe("PotPlayerMini64.exe");
            push_exe("PotPlayerMini.exe");
        }
        "vlc" => push_exe("vlc.exe"),
        "spotify" => push_exe("Spotify.exe"),
        "steam" => push_exe("steam.exe"),
        "fileexplorer" | "explorer" => push_exe("explorer.exe"),
        _ => {
            if !trimmed.is_empty()
                && trimmed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                push_exe(trimmed);
            }
        }
    }

    names
}

#[cfg(any(target_os = "windows", test))]
fn expand_windows_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = input[i + 1..].find('%') {
                let var_name = &input[i + 1..i + 1 + rel_end];
                if !var_name.is_empty() {
                    if let Ok(val) = std::env::var(var_name) {
                        out.push_str(&val);
                        i = i + 1 + rel_end + 1;
                        continue;
                    }
                }
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows_app_path_registry_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let extracted = if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end_quote) = rest.find('"') {
            &rest[..end_quote]
        } else {
            rest.trim_end_matches('"')
        }
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if let Some(exe_pos) = lower.find(".exe") {
            let after_exe = exe_pos + 4;
            if after_exe == trimmed.len()
                || trimmed[after_exe..]
                    .chars()
                    .next()
                    .is_some_and(char::is_whitespace)
            {
                &trimmed[..after_exe]
            } else {
                trimmed
            }
        } else {
            trimmed
        }
    };

    let expanded = expand_windows_env_vars(extracted.trim());
    let cleaned = expanded.trim().trim_matches('"').to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// 精确查询 Windows 注册表 `App Paths\<exe_name>` 默认值（单键直查，不枚举/扫描注册表）。
#[cfg(target_os = "windows")]
fn query_windows_app_paths_registry(exe_name: &str) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use winapi::shared::minwindef::{DWORD, HKEY};
    use winapi::shared::winerror::ERROR_SUCCESS;
    use winapi::um::winnt::{KEY_READ, REG_EXPAND_SZ, REG_SZ};
    use winapi::um::winreg::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    };

    let subkey = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    let subkey_wide = encode_windows_icon_path(&subkey);

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut hkey: HKEY = std::ptr::null_mut();
        let opened = unsafe { RegOpenKeyExW(root, subkey_wide.as_ptr(), 0, KEY_READ, &mut hkey) };
        if opened != ERROR_SUCCESS as i32 || hkey.is_null() {
            continue;
        }

        let mut value_type: DWORD = 0;
        let mut byte_len: DWORD = 0;
        let query_len = unsafe {
            RegQueryValueExW(
                hkey,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut value_type,
                std::ptr::null_mut(),
                &mut byte_len,
            )
        };
        if query_len == ERROR_SUCCESS as i32
            && (value_type == REG_SZ || value_type == REG_EXPAND_SZ)
            && (2..=8192).contains(&byte_len)
        {
            let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
            let query_val = unsafe {
                RegQueryValueExW(
                    hkey,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    &mut value_type,
                    buf.as_mut_ptr() as *mut u8,
                    &mut byte_len,
                )
            };
            unsafe {
                RegCloseKey(hkey);
            }
            if query_val == ERROR_SUCCESS as i32 {
                let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let raw = OsString::from_wide(&buf[..nul_pos])
                    .to_string_lossy()
                    .to_string();
                if let Some(parsed) = parse_windows_app_path_registry_value(&raw) {
                    if Path::new(&parsed).is_file() {
                        return Some(parsed);
                    }
                }
            }
        } else {
            unsafe {
                RegCloseKey(hkey);
            }
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn windows_known_icon_paths(app_name: &str) -> Vec<String> {
    let trimmed = app_name
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .trim();
    let normalized = trimmed.to_lowercase();
    let compact = normalized
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>();

    let program_files = std::env::var("ProgramFiles").unwrap_or_default();
    let program_files_x86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let app_data = std::env::var("APPDATA").unwrap_or_default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());

    let mut paths = Vec::new();
    let mut push_path = |path: String| {
        if !path.is_empty() && !paths.contains(&path) {
            paths.push(path);
        }
    };
    let collect_versioned = |base_dir: &str, exe_name: &str| -> Vec<String> {
        let mut found_paths = Vec::new();
        if base_dir.is_empty() {
            return found_paths;
        }
        let base = Path::new(base_dir);
        let direct = base.join(exe_name);
        if direct.is_file() {
            found_paths.push(direct.to_string_lossy().to_string());
        }
        if let Some(found) = find_latest_exe_in_immediate_subdirs(base, exe_name) {
            found_paths.push(found.to_string_lossy().to_string());
        }
        found_paths
    };

    match compact.as_str() {
        "explorer" | "fileexplorer" => {
            push_path(format!(r"{}\explorer.exe", windir));
        }
        "msedge" | "edge" | "microsoftedge" => {
            push_path(format!(
                r"{}\Microsoft\Edge\Application\msedge.exe",
                program_files_x86
            ));
            push_path(format!(
                r"{}\Microsoft\Edge\Application\msedge.exe",
                program_files
            ));
            push_path(format!(
                r"{}\Microsoft\Edge\Application\msedge.exe",
                local_app_data
            ));
        }
        "chrome" | "googlechrome" => {
            push_path(format!(
                r"{}\Google\Chrome\Application\chrome.exe",
                program_files
            ));
            push_path(format!(
                r"{}\Google\Chrome\Application\chrome.exe",
                program_files_x86
            ));
            push_path(format!(
                r"{}\Google\Chrome\Application\chrome.exe",
                local_app_data
            ));
        }
        "firefox" => {
            push_path(format!(r"{}\Mozilla Firefox\firefox.exe", program_files));
            push_path(format!(
                r"{}\Mozilla Firefox\firefox.exe",
                program_files_x86
            ));
        }
        "brave" | "bravebrowser" => {
            push_path(format!(
                r"{}\BraveSoftware\Brave-Browser\Application\brave.exe",
                program_files
            ));
            push_path(format!(
                r"{}\BraveSoftware\Brave-Browser\Application\brave.exe",
                local_app_data
            ));
        }
        "zen" | "zenbrowser" => {
            push_path(format!(r"{}\Zen Browser\zen.exe", program_files));
            push_path(format!(r"{}\Zen Browser\zen.exe", local_app_data));
        }
        "vivaldi" => {
            push_path(format!(
                r"{}\Vivaldi\Application\vivaldi.exe",
                local_app_data
            ));
            push_path(format!(
                r"{}\Vivaldi\Application\vivaldi.exe",
                program_files
            ));
        }
        "opera" => {
            for p in collect_versioned(&format!(r"{}\Programs\Opera", local_app_data), "opera.exe")
            {
                push_path(p);
            }
        }
        "vscode" | "visualstudiocode" | "code" => {
            push_path(format!(
                r"{}\Programs\Microsoft VS Code\Code.exe",
                local_app_data
            ));
            push_path(format!(r"{}\Microsoft VS Code\Code.exe", program_files));
        }
        "cursor" => {
            push_path(format!(r"{}\Programs\cursor\Cursor.exe", local_app_data));
        }
        "windsurf" => {
            push_path(format!(
                r"{}\Programs\Windsurf\Windsurf.exe",
                local_app_data
            ));
        }
        "wechat" | "weixin" => {
            // 微信 4.x 安装在 Tencent\Weixin\Weixin.exe 或带版本号子目录
            for p in collect_versioned(&format!(r"{}\Tencent\Weixin", program_files), "Weixin.exe")
            {
                push_path(p);
            }
            for p in collect_versioned(
                &format!(r"{}\Tencent\Weixin", program_files_x86),
                "Weixin.exe",
            ) {
                push_path(p);
            }
            push_path(format!(r"{}\Tencent\WeChat\WeChat.exe", program_files_x86));
            push_path(format!(r"{}\Tencent\WeChat\WeChat.exe", program_files));
        }
        "wecom" | "wxwork" => {
            push_path(format!(r"{}\Tencent\WeCom\WXWork.exe", program_files_x86));
            push_path(format!(r"{}\Tencent\WeCom\WXWork.exe", program_files));
            push_path(format!(r"{}\WXWork\WXWork.exe", program_files_x86));
        }
        "qq" => {
            push_path(format!(r"{}\Tencent\QQNT\QQ.exe", program_files));
            push_path(format!(r"{}\Tencent\QQ\Bin\QQ.exe", program_files_x86));
        }
        "feishu" | "lark" => {
            for p in collect_versioned(&format!(r"{}\Feishu", local_app_data), "Feishu.exe") {
                push_path(p);
            }
            for p in collect_versioned(&format!(r"{}\Lark", local_app_data), "Lark.exe") {
                push_path(p);
            }
        }
        "dingtalk" => {
            push_path(format!(
                r"{}\DingDing\DingtalkLauncher.exe",
                program_files_x86
            ));
            for p in collect_versioned(&format!(r"{}\DingDing", program_files_x86), "DingTalk.exe")
            {
                push_path(p);
            }
        }
        "telegram" | "telegramdesktop" => {
            push_path(format!(r"{}\Telegram Desktop\Telegram.exe", app_data));
        }
        "discord" => {
            for p in collect_versioned(&format!(r"{}\Discord", local_app_data), "Discord.exe") {
                push_path(p);
            }
        }
        "slack" => {
            for p in collect_versioned(&format!(r"{}\slack", local_app_data), "slack.exe") {
                push_path(p);
            }
        }
        "notion" => {
            push_path(format!(r"{}\Programs\Notion\Notion.exe", local_app_data));
        }
        "obsidian" => {
            push_path(format!(
                r"{}\Programs\Obsidian\Obsidian.exe",
                local_app_data
            ));
        }
        "typora" => {
            push_path(format!(r"{}\Typora\Typora.exe", program_files));
        }
        "postman" => {
            for p in collect_versioned(&format!(r"{}\Postman", local_app_data), "Postman.exe") {
                push_path(p);
            }
        }
        "powershell" => {
            push_path(format!(r"{}\PowerShell\7\pwsh.exe", program_files));
            push_path(format!(
                r"{}\System32\WindowsPowerShell\v1.0\powershell.exe",
                windir
            ));
        }
        "commandprompt" | "cmd" => {
            push_path(format!(r"{}\System32\cmd.exe", windir));
        }
        "microsoftword" | "winword" | "word" => {
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\WINWORD.EXE",
                program_files
            ));
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\WINWORD.EXE",
                program_files_x86
            ));
        }
        "microsoftexcel" | "excel" => {
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\EXCEL.EXE",
                program_files
            ));
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\EXCEL.EXE",
                program_files_x86
            ));
        }
        "microsoftpowerpoint" | "powerpnt" | "powerpoint" => {
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\POWERPNT.EXE",
                program_files
            ));
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\POWERPNT.EXE",
                program_files_x86
            ));
        }
        "microsoftoutlook" | "outlook" => {
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\OUTLOOK.EXE",
                program_files
            ));
            push_path(format!(
                r"{}\Microsoft Office\root\Office16\OUTLOOK.EXE",
                program_files_x86
            ));
        }
        "wpsoffice" | "wps" => {
            push_path(format!(
                r"{}\Kingsoft\WPS Office\ksolaunch.exe",
                local_app_data
            ));
        }
        "potplayer" => {
            push_path(format!(
                r"{}\DAUM\PotPlayer\PotPlayerMini64.exe",
                program_files
            ));
        }
        "vlc" => {
            push_path(format!(r"{}\VideoLAN\VLC\vlc.exe", program_files));
            push_path(format!(r"{}\VideoLAN\VLC\vlc.exe", program_files_x86));
        }
        "spotify" => {
            push_path(format!(r"{}\Spotify\Spotify.exe", app_data));
        }
        "steam" => {
            push_path(format!(r"{}\Steam\steam.exe", program_files_x86));
        }
        "pixpin" => {
            push_path(format!(r"{}\PixPin\PixPin.exe", local_app_data));
        }
        "xshell" => {
            push_path(format!(
                r"{}\NetSarang Computer\7\Xshell.exe",
                program_files_x86
            ));
            push_path(format!(
                r"{}\NetSarang Computer\7\Xshell.exe",
                program_files
            ));
            push_path(format!(
                r"{}\NetSarang Computer\8\Xshell.exe",
                program_files_x86
            ));
            push_path(format!(
                r"{}\NetSarang Computer\8\Xshell.exe",
                program_files
            ));
        }
        "wechatappex" => {
            push_path(format!(
                r"{}\Tencent\WeChat\XPlugin\Plugins\WeChatAppEx\WeChatAppEx.exe",
                app_data
            ));
        }
        _ => {}
    }

    paths
}

#[cfg(target_os = "windows")]
fn encode_windows_icon_path(value: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn get_windows_icon_from_shell_image_list(
    wide_path: &[u16],
    list_type: i32,
) -> Option<winapi::shared::windef::HICON> {
    use std::mem::zeroed;
    use std::ptr::null_mut;
    use winapi::ctypes::c_void;
    use winapi::um::commoncontrols::IImageList;
    use winapi::um::shellapi::{SHGetFileInfoW, SHGetImageList, SHFILEINFOW, SHGFI_SYSICONINDEX};
    use winapi::Interface;

    if wide_path.last().copied() != Some(0) {
        return None;
    }
    // SAFETY: 路径已以 NUL 结尾，输出结构体有效，COM 接口在使用后释放。
    unsafe {
        let mut file_info: SHFILEINFOW = zeroed();
        let lookup_result = SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut file_info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX,
        );
        if lookup_result == 0 {
            return None;
        }

        let mut image_list: *mut IImageList = null_mut();
        let hr = SHGetImageList(
            list_type,
            &IImageList::uuidof(),
            &mut image_list as *mut _ as *mut *mut c_void,
        );
        if hr < 0 || image_list.is_null() {
            return None;
        }

        let mut icon = null_mut();
        let hr = (*image_list).GetIcon(file_info.iIcon, 0, &mut icon);
        (*image_list).Release();
        (hr >= 0 && !icon.is_null()).then_some(icon)
    }
}

#[cfg(target_os = "windows")]
fn get_windows_associated_icon(mut wide_path: Vec<u16>) -> Option<winapi::shared::windef::HICON> {
    use std::ptr::null_mut;
    use winapi::shared::minwindef::{MAX_PATH, WORD};
    use winapi::um::shellapi::ExtractAssociatedIconW;

    if wide_path.last().copied() != Some(0) {
        return None;
    }
    wide_path.resize(wide_path.len().max(MAX_PATH), 0);
    let mut icon_index: WORD = 0;
    // SAFETY: 路径缓冲区已终止，且长度足以容纳 Shell 写回的 MAX_PATH 路径。
    let icon =
        unsafe { ExtractAssociatedIconW(null_mut(), wide_path.as_mut_ptr(), &mut icon_index) };
    (!icon.is_null()).then_some(icon)
}

#[cfg(target_os = "windows")]
unsafe fn render_windows_icon_pixels(
    icon: winapi::shared::windef::HICON,
) -> Option<(Vec<u8>, u32, u32)> {
    const DI_NORMAL: u32 = 0x0003;

    use std::mem::zeroed;
    use std::ptr::{copy_nonoverlapping, null_mut, write_bytes};
    use winapi::shared::minwindef::UINT;
    use winapi::shared::windef::HGDIOBJ;
    use winapi::um::wingdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetObjectW, SelectObject,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use winapi::um::winuser::{DrawIconEx, GetDC, GetIconInfo, ReleaseDC, ICONINFO};

    // SAFETY: 调用方持有有效 HICON，Windows 将位图句柄写入有效的 ICONINFO。
    let mut icon_info: ICONINFO = unsafe { zeroed() };
    if unsafe { GetIconInfo(icon, &mut icon_info) } == 0 {
        return None;
    }

    // SAFETY: 仅对成功创建的 DC 和 DIB 读写，退出前释放各自的句柄。
    let rendered = (|| unsafe {
        let source_bitmap = if !icon_info.hbmColor.is_null() {
            icon_info.hbmColor
        } else {
            icon_info.hbmMask
        };
        if source_bitmap.is_null() {
            return None;
        }

        let mut bitmap: BITMAP = zeroed();
        let get_object_result = GetObjectW(
            source_bitmap as *mut _,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bitmap as *mut _ as *mut _,
        );
        if get_object_result == 0 {
            return None;
        }

        let width = bitmap.bmWidth.abs();
        let mut height = bitmap.bmHeight.abs();
        if icon_info.hbmColor.is_null() {
            height /= 2;
        }
        if width <= 0 || height <= 0 {
            return None;
        }

        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }

        let mut bitmap_info: BITMAPINFO = zeroed();
        bitmap_info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bitmap_info.bmiHeader.biWidth = width;
        bitmap_info.bmiHeader.biHeight = -height;
        bitmap_info.bmiHeader.biPlanes = 1;
        bitmap_info.bmiHeader.biBitCount = 32;
        bitmap_info.bmiHeader.biCompression = BI_RGB;

        let mut dib_bits = null_mut();
        let dib = CreateDIBSection(
            screen_dc,
            &bitmap_info,
            DIB_RGB_COLORS as UINT,
            &mut dib_bits,
            null_mut(),
            0,
        );
        if dib.is_null() || dib_bits.is_null() {
            if !dib.is_null() {
                DeleteObject(dib as HGDIOBJ);
            }
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }

        let old_object = SelectObject(mem_dc, dib as HGDIOBJ);
        if old_object.is_null() {
            DeleteObject(dib as HGDIOBJ);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }

        let pixel_len = width as usize * height as usize * 4;
        write_bytes(dib_bits as *mut u8, 0, pixel_len);

        let draw_result = DrawIconEx(mem_dc, 0, 0, icon, width, height, 0, null_mut(), DI_NORMAL);
        let mut pixels = None;
        if draw_result != 0 {
            let mut buffer = vec![0; pixel_len];
            copy_nonoverlapping(dib_bits as *const u8, buffer.as_mut_ptr(), pixel_len);
            pixels = Some((buffer, width as u32, height as u32));
        }

        SelectObject(mem_dc, old_object);
        DeleteObject(dib as HGDIOBJ);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
        pixels
    })();

    // SAFETY: GetIconInfo 创建的位图由本函数负责释放。
    unsafe {
        if !icon_info.hbmColor.is_null() {
            DeleteObject(icon_info.hbmColor as HGDIOBJ);
        }
        if !icon_info.hbmMask.is_null() {
            DeleteObject(icon_info.hbmMask as HGDIOBJ);
        }
    }
    rendered
}

#[cfg(target_os = "windows")]
fn encode_windows_icon_base64(mut pixels: Vec<u8>, width: u32, height: u32) -> Option<String> {
    if width == 0 || height == 0 {
        return None;
    }

    for chunk in pixels.as_chunks_mut::<4>().0 {
        chunk.swap(0, 2);
    }

    let image = image::RgbaImage::from_raw(width, height, pixels)?;
    let normalized_png = normalize_app_icon_rgba(image)?;

    Some(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        normalized_png,
    ))
}

#[cfg(target_os = "windows")]
fn convert_windows_icon_to_base64(icon: winapi::shared::windef::HICON) -> Option<(String, u32)> {
    use winapi::um::winuser::DestroyIcon;

    // SAFETY: 图标由下方 Shell 提取函数创建，在此读取并释放一次。
    let (pixels, width, height) = unsafe {
        let rendered = render_windows_icon_pixels(icon);
        DestroyIcon(icon);
        rendered
    }?;
    let encoded = encode_windows_icon_base64(pixels, width, height)?;
    Some((encoded, width.max(height)))
}

#[cfg(target_os = "windows")]
struct ComApartmentGuard {
    should_uninit: bool,
}

#[cfg(target_os = "windows")]
impl ComApartmentGuard {
    fn enter() -> Self {
        use winapi::shared::winerror::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
        use winapi::um::combaseapi::CoInitializeEx;
        use winapi::um::objbase::COINIT_APARTMENTTHREADED;

        let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
        let should_uninit = hr == S_OK || hr == S_FALSE;
        if !should_uninit && hr != RPC_E_CHANGED_MODE {
            log::debug!("Windows 图标提取初始化 COM 返回: 0x{:08x}", hr as u32);
        }
        Self { should_uninit }
    }
}

#[cfg(target_os = "windows")]
impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                winapi::um::combaseapi::CoUninitialize();
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn get_windows_shell_large_icon(wide_path: &[u16]) -> Option<winapi::shared::windef::HICON> {
    use std::mem::zeroed;
    use winapi::um::shellapi::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};

    if wide_path.last().copied() != Some(0) {
        return None;
    }
    // SAFETY: 路径已以 NUL 结尾，输出结构体在调用期间内存有效。
    unsafe {
        let mut file_info: SHFILEINFOW = zeroed();
        let result = SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut file_info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        (result != 0 && !file_info.hIcon.is_null()).then_some(file_info.hIcon)
    }
}

#[cfg(target_os = "windows")]
fn extract_windows_icon_base64(path: &str) -> Option<String> {
    use winapi::um::shellapi::{SHIL_EXTRALARGE, SHIL_JUMBO};

    // UWP / MSIX 应用优先读取 AppxManifest.xml 声明的高清 PNG（避免 Shell 返回通用白框图标）
    if let Some(appx_icon) = extract_windows_appx_icon_base64(Path::new(path)) {
        return Some(appx_icon);
    }

    let wide_path = encode_windows_icon_path(path);
    let mut fallback = None;
    for (list_type, min_size) in [(SHIL_JUMBO, 48), (SHIL_EXTRALARGE, 32)] {
        if let Some((encoded, size)) =
            get_windows_icon_from_shell_image_list(&wide_path, list_type as i32)
                .and_then(convert_windows_icon_to_base64)
        {
            if size >= min_size {
                return Some(encoded);
            }
            fallback = Some(encoded);
        }
    }

    get_windows_shell_large_icon(&wide_path)
        .and_then(convert_windows_icon_to_base64)
        .or_else(|| get_windows_associated_icon(wide_path).and_then(convert_windows_icon_to_base64))
        .map(|(encoded, _)| encoded)
        .or(fallback)
}

#[cfg(target_os = "windows")]
fn get_app_icon_sync(app_name: &str, executable_path: Option<&str>) -> Result<String, AppError> {
    // 磁盘缓存：使用用户私有缓存目录，避免共享临时目录泄露应用名
    let cache_dir = ensure_icon_cache_dir("icons");
    let normalized_app_name = work_review_core::categorize::normalize_display_app_name(app_name);
    let cache_key = build_icon_cache_key(&normalized_app_name, executable_path);
    let cache_file = cache_dir.join(format!("{cache_key}_{WINDOWS_ICON_CACHE_VERSION}.b64"));
    if let Some(cached) = read_fresh_icon_cache(&cache_file) {
        return Ok(cached);
    }

    let mut fallback_paths = Vec::new();
    // 若数据库里保存的旧版本号 executable_path 在应用更新后已不存在，探测兄弟版本目录
    if let Some(raw_exe) = executable_path.map(str::trim).filter(|p| !p.is_empty()) {
        let exe_path = Path::new(raw_exe);
        if !exe_path.exists() {
            if let Some(updated_exe) = find_sibling_versioned_executable(exe_path) {
                fallback_paths.push(updated_exe.to_string_lossy().to_string());
            }
        }
    }
    for path in windows_known_icon_paths(app_name) {
        if Path::new(&path).exists() {
            fallback_paths.push(path);
        }
    }
    if normalized_app_name != app_name {
        for path in windows_known_icon_paths(&normalized_app_name) {
            if Path::new(&path).exists() {
                fallback_paths.push(path);
            }
        }
    }
    for exe_name in windows_candidate_exe_names(&normalized_app_name, executable_path) {
        if let Some(reg_path) = query_windows_app_paths_registry(&exe_name) {
            fallback_paths.push(reg_path);
        }
    }

    let icon_lookup_candidates =
        merge_windows_icon_lookup_candidates(executable_path, fallback_paths);
    if icon_lookup_candidates.is_empty() {
        return Ok(String::new());
    }

    // SHGetImageList / SHGetFileInfoW 要求调用线程已初始化 COM
    let _com_guard = ComApartmentGuard::enter();

    for candidate_path in icon_lookup_candidates {
        if !Path::new(&candidate_path).exists() {
            continue;
        }

        if let Some(base64_str) = extract_windows_icon_base64(&candidate_path) {
            if base64_str.len() > 100 {
                write_icon_cache_atomic(&cache_file, &base64_str);
                return Ok(base64_str);
            }
        }
    }

    Ok(String::new())
}

#[cfg(any(target_os = "linux", test))]
fn normalize_linux_icon_token(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// 解析 Linux `.desktop` 文件 `[Desktop Entry]` 段落并与目标应用名/可执行路径打分匹配。
#[cfg(any(target_os = "linux", test))]
fn parse_desktop_entry_icon_candidate(
    desktop_content: &str,
    file_stem: &str,
    app_name: &str,
    executable_path: Option<&str>,
) -> Option<(i32, String)> {
    let mut in_desktop_entry = false;
    let mut icon_value: Option<String> = None;
    let mut name_value: Option<String> = None;
    let mut wm_class_value: Option<String> = None;
    let mut exec_bin_value: Option<String> = None;

    for raw_line in desktop_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "Icon" => icon_value = Some(val.to_string()),
            "Name" => name_value = Some(val.to_string()),
            "StartupWMClass" => wm_class_value = Some(val.to_string()),
            "Exec" => {
                // 提取 Exec 命令首个可执行文件 basename（跳过 env / 引号）
                let mut parts = val.split_whitespace();
                let mut first = parts.next().unwrap_or("");
                if first == "env" {
                    for part in parts {
                        if !part.contains('=') {
                            first = part;
                            break;
                        }
                    }
                }
                let cleaned = first.trim_matches('"').trim_matches('\'');
                if let Some(bin) = Path::new(cleaned).file_name().and_then(|n| n.to_str()) {
                    exec_bin_value = Some(bin.to_string());
                }
            }
            _ => {}
        }
    }

    let icon = icon_value?;
    let target_app = normalize_linux_icon_token(app_name);
    let target_exe = executable_path
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .map(normalize_linux_icon_token)
        .filter(|s| !s.is_empty());

    let mut score = 0i32;
    if let (Some(ref target_exe), Some(ref exec_bin)) = (&target_exe, &exec_bin_value) {
        let norm_bin = normalize_linux_icon_token(exec_bin);
        if !norm_bin.is_empty() && norm_bin == *target_exe {
            score = score.max(1000);
        }
    }
    if let Some(ref wm) = wm_class_value {
        let norm_wm = normalize_linux_icon_token(wm);
        if !norm_wm.is_empty()
            && (norm_wm == target_app || target_exe.as_deref() == Some(norm_wm.as_str()))
        {
            score = score.max(900);
        }
    }
    if let Some(ref name) = name_value {
        let norm_name = normalize_linux_icon_token(name);
        if !norm_name.is_empty() && norm_name == target_app {
            score = score.max(850);
        }
    }
    let norm_stem = normalize_linux_icon_token(file_stem);
    if !norm_stem.is_empty()
        && (norm_stem == target_app || target_exe.as_deref() == Some(norm_stem.as_str()))
    {
        score = score.max(800);
    }
    // 允许如 org.gnome.Nautilus 末段与目标名精确匹配
    if let Some(last_seg) = file_stem.rsplit('.').next() {
        let norm_last = normalize_linux_icon_token(last_seg);
        if !norm_last.is_empty()
            && (norm_last == target_app || target_exe.as_deref() == Some(norm_last.as_str()))
        {
            score = score.max(750);
        }
    }

    (score > 0).then_some((score, icon))
}

#[cfg(any(target_os = "linux", test))]
fn resolve_linux_icon_file_in_roots(icon_name: &str, icon_roots: &[PathBuf]) -> Option<PathBuf> {
    const EXTENSIONS: &[&str] = &["png", "webp", "jpg", "jpeg"];
    const SIZE_DIRS: &[&str] = &[
        "512x512/apps",
        "256x256/apps",
        "128x128/apps",
        "96x96/apps",
        "64x64/apps",
        "48x48/apps",
        "apps/256",
        "apps/128",
        "apps/64",
        "apps/48",
    ];

    let trimmed = icon_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let direct = Path::new(trimmed);
    let has_image_extension = direct
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        });
    if direct.is_absolute() && direct.is_file() {
        return has_image_extension.then(|| direct.to_path_buf());
    }

    let stem = if has_image_extension {
        direct.file_stem()
    } else {
        direct.file_name()
    }?
    .to_str()?;

    for root in icon_roots {
        if !root.is_dir() {
            continue;
        }
        for size_dir in SIZE_DIRS {
            for ext in EXTENSIONS {
                let candidate = root.join(size_dir).join(format!("{stem}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        // 兼容 /usr/share/pixmaps 直接存放图标文件
        for ext in EXTENSIONS {
            let direct_in_root = root.join(format!("{stem}.{ext}"));
            if direct_in_root.is_file() {
                return Some(direct_in_root);
            }
        }
    }

    None
}

/// Linux 实现：从标准 `.desktop` 与 XDG 图标主题目录读取 PNG/WebP/JPEG 图标（带 24h 磁盘缓存）。
#[cfg(target_os = "linux")]
fn get_app_icon_sync(app_name: &str, executable_path: Option<&str>) -> Result<String, AppError> {
    let cache_dir = ensure_icon_cache_dir("icons");
    let normalized_app_name = work_review_core::categorize::normalize_display_app_name(app_name);
    let cache_key = build_icon_cache_key(&normalized_app_name, executable_path);
    let cache_file = cache_dir.join(format!("{cache_key}_{LINUX_ICON_CACHE_VERSION}.b64"));
    if let Some(cached) = read_fresh_icon_cache(&cache_file) {
        return Ok(cached);
    }

    let mut desktop_dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];
    let mut icon_roots = vec![
        PathBuf::from("/usr/share/icons/hicolor"),
        PathBuf::from("/usr/local/share/icons/hicolor"),
        PathBuf::from("/var/lib/flatpak/exports/share/icons/hicolor"),
        PathBuf::from("/usr/share/icons/Adwaita"),
        PathBuf::from("/usr/share/icons/breeze"),
        PathBuf::from("/usr/share/pixmaps"),
    ];
    if let Some(home_dir) = dirs::home_dir() {
        desktop_dirs.insert(0, home_dir.join(".local/share/applications"));
        desktop_dirs.push(home_dir.join(".local/share/flatpak/exports/share/applications"));
        icon_roots.insert(0, home_dir.join(".local/share/icons/hicolor"));
        icon_roots.push(home_dir.join(".local/share/flatpak/exports/share/icons/hicolor"));
        icon_roots.push(home_dir.join(".icons"));
    }

    let mut best_icon: Option<(i32, String)> = None;
    for dir in desktop_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten().take(512) {
            let path = entry.path();
            let is_desktop = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("desktop"))
                .unwrap_or(false);
            if !is_desktop {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let candidate = parse_desktop_entry_icon_candidate(
                &content,
                stem,
                &normalized_app_name,
                executable_path,
            )
            .or_else(|| {
                (normalized_app_name != app_name)
                    .then(|| {
                        parse_desktop_entry_icon_candidate(
                            &content,
                            stem,
                            app_name,
                            executable_path,
                        )
                    })
                    .flatten()
            });
            if let Some((score, icon_name)) = candidate {
                if best_icon
                    .as_ref()
                    .is_none_or(|(best_score, _)| score > *best_score)
                {
                    best_icon = Some((score, icon_name));
                }
            }
        }
    }

    let icon_name = best_icon
        .map(|(_, icon)| icon)
        .or_else(|| {
            executable_path
                .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
                .map(|s| s.to_lowercase())
        })
        .unwrap_or_else(|| app_name.trim().to_lowercase());

    let Some(icon_file) = resolve_linux_icon_file_in_roots(&icon_name, &icon_roots) else {
        return Ok(String::new());
    };
    let Ok(raw_bytes) = std::fs::read(&icon_file) else {
        return Ok(String::new());
    };
    let Some(normalized_png) = normalize_app_icon_image_bytes(&raw_bytes) else {
        return Ok(String::new());
    };
    let base64_str =
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &normalized_png);
    if base64_str.len() > 100 {
        write_icon_cache_atomic(&cache_file, &base64_str);
        return Ok(base64_str);
    }
    Ok(String::new())
}

/// 其他未知平台：返回空字符串
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn get_app_icon_sync(_app_name: &str, _executable_path: Option<&str>) -> Result<String, AppError> {
    Ok(String::new())
}

/// 保存背景图片（接收 base64 编码的图片数据）
#[tauri::command]
pub async fn save_background_image(
    data: String,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<(), AppError> {
    let (data_dir, config_path) = {
        let s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (s.data_dir.clone(), s.config_path.clone())
    };

    // 解码 base64
    let image_bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &data)
        .map_err(|e| AppError::Unknown(format!("base64 解码失败: {e}")))?;

    // 保存为 JPEG（压缩体积）
    let img = image::load_from_memory(&image_bytes)
        .map_err(|e| AppError::Unknown(format!("图片解析失败: {e}")))?;

    // 限制最大尺寸为 1920px 宽
    let img = if img.width() > 1920 {
        img.resize(1920, 1920, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };

    let bg_path = data_dir.join("background.jpg");
    img.save_with_format(&bg_path, image::ImageFormat::Jpeg)
        .map_err(|e| AppError::Unknown(format!("保存背景图失败: {e}")))?;

    // 更新配置
    let mut s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
    s.config.background_image = Some("background.jpg".to_string());
    s.config.save(&config_path)?;

    Ok(())
}

/// 获取背景图片（返回 base64）
#[tauri::command]
pub async fn get_background_image(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<Option<String>, AppError> {
    let (data_dir, bg_filename) = {
        let s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (s.data_dir.clone(), s.config.background_image.clone())
    };

    let filename = match bg_filename {
        Some(f) if !f.is_empty() => f,
        _ => return Ok(None),
    };

    let bg_path = data_dir.join(&filename);
    if !bg_path.exists() {
        return Ok(None);
    }

    let bytes =
        std::fs::read(&bg_path).map_err(|e| AppError::Unknown(format!("读取背景图失败: {e}")))?;
    let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
    Ok(Some(b64))
}

/// 清除背景图片
#[tauri::command]
pub async fn clear_background_image(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<(), AppError> {
    let (data_dir, config_path) = {
        let s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (s.data_dir.clone(), s.config_path.clone())
    };

    // 删除文件
    let bg_path = data_dir.join("background.jpg");
    if bg_path.exists() {
        let _ = std::fs::remove_file(&bg_path);
    }

    // 更新配置
    let mut s = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
    s.config.background_image = None;
    s.config.save(&config_path)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_alpha_bounds(image: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
        let mut left = image.width();
        let mut top = image.height();
        let mut right = 0;
        let mut bottom = 0;
        let mut found = false;

        for (x, y, pixel) in image.enumerate_pixels() {
            if pixel[3] <= 8 {
                continue;
            }
            found = true;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }

        found.then_some((left, top, right, bottom))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_permission_settings_url_should_match_expected_panels() {
        assert_eq!(
            super::macos_permission_settings_url("screen_capture"),
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        );
        assert_eq!(
            super::macos_permission_settings_url("accessibility"),
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        );
        assert_eq!(
            super::macos_permission_settings_url("input_monitoring"),
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
        );
        assert_eq!(super::macos_permission_settings_url("unknown"), None);
    }

    #[test]
    fn windows图标候选应优先真实路径并去重() {
        let candidates = merge_windows_icon_lookup_candidates(
            Some(r"D:\Portable\Code\Code.exe"),
            vec![
                r"C:\Program Files\Microsoft VS Code\Code.exe".to_string(),
                r"D:\Portable\Code\Code.exe".to_string(),
                r"C:\Program Files\Microsoft VS Code\Code.exe".to_string(),
            ],
        );

        assert_eq!(
            candidates,
            vec![
                r"D:\Portable\Code\Code.exe".to_string(),
                r"C:\Program Files\Microsoft VS Code\Code.exe".to_string(),
            ]
        );
    }

    #[test]
    fn windows图标缓存key应包含真实路径特征() {
        let portable_key = build_icon_cache_key("VS Code", Some(r"D:\Portable\Code\Code.exe"));
        let installed_key = build_icon_cache_key(
            "VS Code",
            Some(r"C:\Program Files\Microsoft VS Code\Code.exe"),
        );

        assert_ne!(portable_key, installed_key);
        assert!(portable_key.starts_with("VS_Code_"));
        assert!(installed_key.starts_with("VS_Code_"));
    }

    #[test]
    fn macos图标名称归一化应兼容分隔符与后缀() {
        assert_eq!(
            normalize_macos_app_lookup_name("Zen Browser"),
            "zen browser"
        );
        assert_eq!(
            normalize_macos_app_lookup_name("antigravity_tools.app"),
            "antigravity tools"
        );
        assert_eq!(
            normalize_macos_app_lookup_name("Antigravity-Tools"),
            "antigravity tools"
        );
    }

    #[test]
    fn macos应用包名评分应兼容缩写与分隔符差异() {
        assert!(
            macos_score_app_bundle_name("Foo Browser", "Foo")
                > macos_score_app_bundle_name("Foo Browser", "Bar")
        );
        assert!(
            macos_score_app_bundle_name("antigravity_tools", "Antigravity")
                > macos_score_app_bundle_name("antigravity_tools", "Calculator")
        );
        assert!(
            macos_score_app_bundle_name("antigravity_tools", "Antigravity Tools")
                >= macos_score_app_bundle_name("antigravity_tools", "Antigravity")
        );
    }

    #[test]
    fn macos应用包名评分应兼容中文显示名与英文包名别名() {
        assert!(macos_score_app_bundle_name("腾讯视频", "QQLive") > 0);
        assert!(
            macos_score_app_bundle_name("腾讯视频", "QQLive")
                > macos_score_app_bundle_name("腾讯视频", "QQ")
        );
    }

    #[test]
    fn macos应用包名评分应兼容centbrowser历史名() {
        assert!(macos_score_app_bundle_name("centbrowser", "Cent Browser") > 0);
        assert!(macos_score_app_bundle_name("cent", "Cent Browser") > 0);
        assert_eq!(
            macos_score_app_bundle_name("centbrowser", "Tencent Lemon"),
            0
        );
        assert_eq!(macos_score_app_bundle_name("cent", "Tencent Meeting"), 0);
        assert_eq!(macos_score_app_bundle_name("centbrowser", "Centennial"), 0);
        assert_eq!(macos_score_app_bundle_name("cent", "Centauri"), 0);
    }

    #[test]
    fn 高分辨率png图标应按alpha边界等比放入统一安全画布() {
        use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
        use std::io::Cursor;

        let mut source = RgbaImage::new(1024, 512);
        for y in 128..384 {
            for x in 256..768 {
                source.put_pixel(x, y, Rgba([32, 96, 224, 255]));
            }
        }

        let mut input = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(source)
            .write_to(&mut input, ImageFormat::Png)
            .expect("构造 PNG 测试数据失败");

        let normalized = normalize_app_icon_png(input.get_ref()).expect("图标应归一化成 PNG");
        let output = image::load_from_memory_with_format(&normalized, ImageFormat::Png)
            .expect("解析归一化 PNG 失败")
            .into_rgba8();

        assert_eq!(output.dimensions(), (256, 256));
        assert_eq!(test_alpha_bounds(&output), Some((24, 76, 231, 179)));
    }

    #[test]
    fn png图标归一化应拒绝全透明输入() {
        use image::{DynamicImage, ImageFormat, RgbaImage};
        use std::io::Cursor;

        let mut input = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(RgbaImage::new(32, 32))
            .write_to(&mut input, ImageFormat::Png)
            .expect("构造透明 PNG 测试数据失败");

        assert!(normalize_app_icon_png(input.get_ref()).is_none());
    }

    #[test]
    fn 应升级原生图标磁盘缓存版本() {
        assert_eq!(MACOS_ICON_SOURCE_SIZE, 512);
        assert_eq!(MACOS_ICON_CACHE_VERSION, "v5");
        assert_eq!(WINDOWS_ICON_CACHE_VERSION, "v9");
        assert_eq!(LINUX_ICON_CACHE_VERSION, "v2");
    }

    #[test]
    fn macos中文常用应用名应能匹配英文app包名() {
        assert!(macos_score_app_bundle_name("微信", "WeChat") > 0);
        assert!(macos_score_app_bundle_name("访达", "Finder") > 0);
        assert!(macos_score_app_bundle_name("飞书", "Lark") > 0);
        assert!(macos_score_app_bundle_name("VS Code", "Visual Studio Code") > 0);
        assert!(macos_score_app_bundle_name("网易云音乐", "NeteaseMusic") > 0);
    }

    #[test]
    fn windows版本目录升级后应能定位兄弟目录中的新版可执行文件() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("wr-icon-versioned-{suffix}"));
        let new_dir = root.join("app-1.0.2");
        std::fs::create_dir_all(&new_dir).unwrap();
        let new_exe = new_dir.join("Discord.exe");
        std::fs::write(&new_exe, b"stub").unwrap();

        let stale_exe = root.join("app-1.0.1").join("Discord.exe");
        let resolved = find_sibling_versioned_executable(&stale_exe);
        assert_eq!(resolved.as_deref(), Some(new_exe.as_path()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn windows_uwp清单解析应优先选择高分辨率非高对比度图标变体() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pkg_root = std::env::temp_dir().join(format!("wr-appx-icon-{suffix}"));
        let assets = pkg_root.join("Assets");
        std::fs::create_dir_all(&assets).unwrap();

        let manifest = r#"
        <Package xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10">
          <Properties><Logo>Assets\StoreLogo.png</Logo></Properties>
          <Applications>
            <Application Id="Other" Executable="Other.exe">
              <uap:VisualElements Square44x44Logo="Assets\Other.png" />
            </Application>
            <Application Id="First" Executable = 'bin\App.exe'>
              <uap:VisualElements Square44x44Logo="Assets\Square44x44Logo.png" Square150x150Logo="Assets\Square150x150Logo.png" />
            </Application>
            <Application Id="Duplicate" Executable="Shared.exe" />
            <Application Id="Duplicate2" Executable="Shared.exe">
              <uap:VisualElements Square44x44Logo="Assets\Other.png" />
            </Application>
          </Applications>
        </Package>"#;

        std::fs::write(assets.join("Other.png"), b"other app").unwrap();

        std::fs::write(assets.join("Square44x44Logo.scale-100.png"), b"1").unwrap();
        std::fs::write(
            assets.join("Square44x44Logo.targetsize-256_contrast-black.png"),
            b"2",
        )
        .unwrap();
        let best_expected = assets.join("Square44x44Logo.altform-unplated_targetsize-256.png");
        std::fs::write(&best_expected, b"3").unwrap();

        let best = find_best_appx_logo_file(&pkg_root, manifest, &pkg_root.join("BIN/app.exe"));
        assert_eq!(best.as_deref(), Some(best_expected.as_path()));
        for unmatched in ["App.exe", "elsewhere/App.exe", "Shared.exe"] {
            assert_eq!(
                find_best_appx_logo_file(&pkg_root, manifest, &pkg_root.join(unmatched)),
                None
            );
        }

        let _ = std::fs::remove_dir_all(&pkg_root);
    }

    #[test]
    fn linux桌面条目与图标主题解析应命中高分辨率png() {
        let desktop = "\
[Desktop Entry]
Name=Visual Studio Code
Exec=/usr/share/code/code %F
Icon=com.visualstudio.code
StartupWMClass=Code
";
        let matched = parse_desktop_entry_icon_candidate(
            desktop,
            "code",
            "VS Code",
            Some("/usr/share/code/code"),
        );
        assert_eq!(
            matched.as_ref().map(|(_, icon)| icon.as_str()),
            Some("com.visualstudio.code")
        );

        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let icon_root = std::env::temp_dir().join(format!("wr-linux-icon-{suffix}"));
        let dir_48 = icon_root.join("48x48/apps");
        let dir_256 = icon_root.join("256x256/apps");
        std::fs::create_dir_all(&dir_48).unwrap();
        std::fs::create_dir_all(&dir_256).unwrap();
        std::fs::write(dir_48.join("com.visualstudio.code.png"), b"small").unwrap();
        let expected = dir_256.join("com.visualstudio.code.png");
        std::fs::write(&expected, b"large").unwrap();

        let roots = std::slice::from_ref(&icon_root);
        for icon in [
            "com.visualstudio.code",
            "com.visualstudio.code.png",
            expected.to_str().unwrap(),
        ] {
            assert_eq!(
                resolve_linux_icon_file_in_roots(icon, roots).as_deref(),
                Some(expected.as_path())
            );
        }

        let _ = std::fs::remove_dir_all(&icon_root);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 图标解析应忽略与app_name矛盾的executable_path() {
        // 回归：活动采集偶发写入脏数据（app_name 是浏览器，executable_path 却指向 IDE）。
        // 修复前 executable_path 无条件得 i32::MAX，浏览器会错误显示编译器图标。
        let cands = super::macos_icon_app_path_candidates(
            "Microsoft Edge",
            Some("/Applications/PyCharm.app"),
        );
        let first = cands.first();
        assert!(
            first
                .map(|p| p.contains("Microsoft Edge.app"))
                .unwrap_or(false),
            "浏览器不应因脏 executable_path 显示编译器图标, 实际首位: {first:?}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 图标解析在executable_path匹配时仍优先使用它() {
        // executable_path 与 app_name 一致时应优先使用（最快、最准）。
        let cands = super::macos_icon_app_path_candidates(
            "Microsoft Edge",
            Some("/Applications/Microsoft Edge.app"),
        );
        assert_eq!(
            cands.first().map(|p| p.as_str()),
            Some("/Applications/Microsoft Edge.app")
        );
    }

    #[test]
    fn macos权限引导提示矩阵应包含输入监控并在非macos或全就绪时静默() {
        let initialized_ctx = crate::StartupPermissionGuideContext {
            just_updated_from: None,
            startup_permissions_initialized: true,
            should_prompt_screen_capture: false,
        };
        // 非 macOS 永远不提示
        assert!(!super::compute_macos_permission_guide_should_prompt(
            false,
            &initialized_ctx,
            false,
            false,
            false
        ));
        // 全部三项均已授权时不提示
        assert!(!super::compute_macos_permission_guide_should_prompt(
            true,
            &initialized_ctx,
            true,
            true,
            true
        ));
        // 仅缺少输入监控时也应纳入引导（macOS 15+ 键盘联动常用）
        assert!(super::compute_macos_permission_guide_should_prompt(
            true,
            &initialized_ctx,
            true,
            true,
            false
        ));
        // 刚升级后即使录屏曾被抑制提示也应重新提示
        let updated_ctx = crate::StartupPermissionGuideContext {
            just_updated_from: Some("1.2.2-rc.1".to_string()),
            startup_permissions_initialized: true,
            should_prompt_screen_capture: false,
        };
        assert!(super::compute_macos_permission_guide_should_prompt(
            true,
            &updated_ctx,
            false,
            true,
            true
        ));
        // 仅缺录屏且非升级且已抑制过时不重复提示
        assert!(!super::compute_macos_permission_guide_should_prompt(
            true,
            &initialized_ctx,
            false,
            true,
            true
        ));
    }

    #[test]
    fn windows_app_paths注册表值应剥离参数并展开环境变量() {
        assert_eq!(
            super::parse_windows_app_path_registry_value(
                r#""C:\Program Files\Demo App\demo.exe" --profile-directory=Default"#
            ),
            Some(r"C:\Program Files\Demo App\demo.exe".to_string())
        );
        assert_eq!(
            super::parse_windows_app_path_registry_value(r"C:\Tools\app.exe /silent"),
            Some(r"C:\Tools\app.exe".to_string())
        );
        assert_eq!(super::parse_windows_app_path_registry_value("   "), None);

        // 选用当前进程必然存在的只读 UTF-8 环境变量验证 %VAR% 展开
        let (env_key, env_val) = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .find(|(k, v)| {
                !k.is_empty()
                    && !k.contains('%')
                    && !v.is_empty()
                    && v.trim() == v
                    && !v.contains('"')
                    && !v.contains('%')
            })
            .expect("进程应至少存在一个可用环境变量");
        let expanded =
            super::parse_windows_app_path_registry_value(&format!(r#""%{env_key}%\app.exe" /arg"#));
        assert_eq!(expanded, Some(format!(r"{env_val}\app.exe")));
        assert_eq!(
            super::compare_version_dir_names("app-1.0.10", "app-1.0.9"),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn windows候选可执行名应覆盖常见浏览器与中文应用() {
        assert!(super::windows_candidate_exe_names("VS Code", None)
            .iter()
            .any(|name| name.eq_ignore_ascii_case("Code.exe")));
        assert!(super::windows_candidate_exe_names("微信", None)
            .iter()
            .any(|name| name.eq_ignore_ascii_case("Weixin.exe")));
        assert_eq!(
            super::windows_candidate_exe_names("Slack", Some(r"C:\Apps\Slack\slack.exe"))
                .first()
                .map(String::as_str),
            Some("slack.exe")
        );
    }

    #[test]
    fn 图标磁盘缓存应支持原子覆盖写入且不残留临时文件() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("work_review_icon_atomic_test_{nanos}"));
        std::fs::create_dir_all(&dir).expect("应能创建临时测试目录");
        let cache_file = dir.join("demo_icon.b64");

        let payload_a = "A".repeat(128);
        let payload_b = "B".repeat(128);
        super::write_icon_cache_atomic(&cache_file, &payload_a);
        assert_eq!(
            super::read_fresh_icon_cache(&cache_file).as_deref(),
            Some(payload_a.as_str())
        );

        super::write_icon_cache_atomic(&cache_file, &payload_b);
        assert_eq!(
            super::read_fresh_icon_cache(&cache_file).as_deref(),
            Some(payload_b.as_str())
        );

        let entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("应能遍历临时测试目录")
            .flatten()
            .collect();
        assert_eq!(entries.len(), 1, "原子写入后不应残留 .tmp 文件");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
