#[cfg(target_os = "linux")]
use crate::linux_session::{
    current_linux_desktop_environment, current_linux_desktop_session, LinuxDesktopEnvironment,
    LinuxDesktopSession,
};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use once_cell::sync::Lazy;
#[cfg(any(target_os = "linux", test))]
use regex::Regex;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use serde_json::Value;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use std::collections::HashMap;
#[cfg(any(target_os = "windows", test))]
use std::collections::HashSet;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{Command, Output, Stdio};
#[cfg(any(target_os = "windows", test))]
use std::sync::atomic::{AtomicU8, Ordering};
#[cfg(target_os = "windows")]
use std::sync::{mpsc, Condvar};
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use std::sync::{Arc, Mutex};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::thread;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use std::time::SystemTime;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
use std::time::{Duration, Instant};
#[cfg(target_os = "windows")]
use winapi::shared::windef::RECT;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
use work_review_core::categorize::infer_browser_page_hint;
#[cfg(target_os = "macos")]
use work_review_core::categorize::is_merged_domain;
use work_review_core::categorize::{
    is_browser_app, normalize_browser_url_candidate, normalize_display_app_name,
};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use work_review_core::error::AppError;
use work_review_core::error::Result;

#[cfg(any(target_os = "macos", target_os = "linux"))]
const MONITOR_COMMAND_TIMEOUT: Duration = Duration::from_millis(1200);
#[cfg(any(target_os = "macos", target_os = "linux"))]
const MAX_MONITOR_COMMAND_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;

#[cfg(target_os = "linux")]
fn run_monitor_command_with_timeout(command: &mut Command, context: &str) -> Result<Output> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|e| AppError::Unknown(format!("{context} 启动失败: {e}")))?;

    // 起线程持续排空 stdout/stderr 管道，限制最大输出字节防异常命令 OOM，同时避免写满阻塞。
    let stdout_handle = child.stdout.take().map(|s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(
                &mut std::io::Read::take(s, MAX_MONITOR_COMMAND_OUTPUT_BYTES),
                &mut buf,
            );
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|s| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = std::io::Read::read_to_end(
                &mut std::io::Read::take(s, MAX_MONITOR_COMMAND_OUTPUT_BYTES),
                &mut buf,
            );
            buf
        })
    });

    let started_at = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started_at.elapsed() < MONITOR_COMMAND_TIMEOUT => {
                thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::Unknown(format!(
                    "{context} 执行超时（>{}ms）",
                    MONITOR_COMMAND_TIMEOUT.as_millis()
                )));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::Unknown(format!("{context} 等待进程失败: {e}")));
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// 活动窗口信息
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 活动窗口信息
#[derive(Debug, Clone)]
pub struct ActiveWindow {
    pub app_name: String,
    pub window_title: String,
    /// 浏览器 URL（如果当前应用是浏览器）
    pub browser_url: Option<String>,
    /// 当前窗口对应的可执行文件路径（Windows 优先）
    pub executable_path: Option<String>,
    /// 当前窗口的全局坐标和尺寸，用于多屏幕选屏截图
    pub window_bounds: Option<WindowBounds>,
    /// 当前前台窗口是否已最小化（Windows “显示桌面”时最后一个窗口仍可能保持前台）
    pub is_minimized: bool,
    /// 是否为浏览器无痕 / 隐私窗口（在清洗浏览器标题前识别）
    pub is_private: bool,
}

impl ActiveWindow {
    pub fn privacy_action(
        &self,
        filter: &work_review_core::privacy::PrivacyFilter,
    ) -> work_review_core::privacy::PrivacyAction {
        filter.check_privacy_with_private(
            &self.app_name,
            &self.window_title,
            self.browser_url.as_deref(),
            self.is_private,
        )
    }
}

/// 剥离 Windows 在应用挂起时给窗口标题追加的"（未响应）"/"(Not Responding)"后缀。
/// 这是系统瞬时状态而非窗口内容，且第四级 app_name 回退会从标题推断应用名，
/// 不剥离会把"ChatGPT（未响应）"整串存成应用名。
// 仅在 Windows 采集路径调用；macOS/Linux 编译时保留给跨平台单元测试
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn strip_not_responding_suffix(title: &str) -> String {
    let trimmed = title.trim_end();
    let lowered = trimmed.to_lowercase();
    for suffix in ["（未响应）", "(未响应)", "(not responding)"] {
        if lowered.ends_with(suffix) {
            return trimmed[..trimmed.len() - suffix.len()]
                .trim_end()
                .to_string();
        }
    }
    trimmed.to_string()
}

/// 清理浏览器窗口标题中的内部页面信息。
/// Chrome 等浏览器会把内存警告、标签页计数等信息拼到窗口标题里，
/// 例如 "文档查看 - 内存用量高 - 841 MB - Google Chrome - momoi (行走的卫星)"
/// 清理后只保留有意义的页面标题。
pub fn clean_browser_window_title(title: &str, app_name: &str) -> String {
    if !is_browser_app(app_name) || title.is_empty() {
        return title.to_string();
    }

    let app_name_lower = app_name.to_lowercase();
    let browser_suffix = if app_name_lower.contains("chrome") {
        "Google Chrome"
    } else if app_name_lower.contains("msedge") || app_name_lower.contains("microsoft edge") {
        "Microsoft Edge"
    } else if app_name_lower.contains("brave") {
        "Brave"
    } else if app_name_lower.contains("opera") {
        "Opera"
    } else if app_name_lower.contains("vivaldi") {
        "Vivaldi"
    } else if app_name_lower.contains("firefox") {
        "Firefox"
    } else if app_name_lower.contains("safari") {
        "Safari"
    } else if app_name_lower.trim().trim_end_matches(".exe").trim() == "arc" {
        "Arc"
    } else if app_name_lower == "cent"
        || app_name_lower == "cent browser"
        || app_name_lower == "centbrowser"
    {
        "Cent Browser"
    } else if app_name_lower.contains("tabbit") {
        "Tabbit"
    } else {
        ""
    };

    // 按 " - " 分段，过滤掉浏览器内部信息段
    let segments: Vec<&str> = title.split(" - ").collect();
    if segments.len() <= 1 {
        return title.to_string();
    }

    let mut clean_segments: Vec<&str> = Vec::new();

    for seg in &segments {
        let seg_trimmed = seg.trim();

        // 跳过浏览器名本身（如 "Google Chrome"）
        if !browser_suffix.is_empty() && seg_trimmed == browser_suffix {
            continue;
        }

        // 跳过内存/性能警告："内存用量高 - 841 MB", "Memory usage high - 841 MB"
        if is_browser_internal_segment(seg_trimmed) {
            continue;
        }

        clean_segments.push(seg_trimmed);
    }

    if clean_segments.is_empty() {
        return title.to_string();
    }

    clean_segments.join(" - ")
}

fn is_size_value(s: &str) -> bool {
    let s = s.trim();
    let suffixes = ["kb", "mb", "gb", "tb"];
    for suffix in &suffixes {
        if let Some(num_part) = s.strip_suffix(suffix) {
            let num_part = num_part.trim();
            if num_part.parse::<f64>().is_ok() {
                return true;
            }
        }
    }
    false
}

/// 判断是否是浏览器窗口标题中的内部信息段（非页面标题）
fn is_browser_internal_segment(segment: &str) -> bool {
    let lower = segment.to_lowercase();

    // 内存/性能警告
    let memory_patterns = [
        "内存用量高",
        "内存使用量高",
        "内存不足",
        "memory usage high",
        "memory low",
        "high memory",
        "out of memory",
    ];
    for pat in &memory_patterns {
        if lower.contains(pat) {
            return true;
        }
    }

    // 纯数字 + 单位 (如 "841 MB", "1.2 GB")——内存警告的数值段
    if is_size_value(&lower) {
        return true;
    }

    // 标签页/窗口计数 (如 "3 个标签页", "2 tabs", "(3)")
    let tab_patterns = ["个标签页", "個分頁", "tabs", "tab"];
    for pat in &tab_patterns {
        if lower.contains(pat) && lower.len() < 20 {
            return true;
        }
    }

    // chrome:// internal pages
    if lower.starts_with("chrome://") || lower.starts_with("edge://") || lower.starts_with("about:")
    {
        return true;
    }

    false
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn firefox_family_profile_dir_from_ini(base_dir: &Path, ini_content: &str) -> Option<PathBuf> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum SectionKind {
        Other,
        Install,
        Profile,
    }

    let mut section = SectionKind::Other;
    let mut install_default_path: Option<String> = None;
    let mut profile_path: Option<String> = None;
    let mut profile_is_relative = true;
    let mut profile_is_default = false;
    let mut default_profile_path: Option<String> = None;
    let mut first_profile_path: Option<String> = None;

    let finalize_profile = |profile_path: &mut Option<String>,
                            profile_is_relative: &mut bool,
                            profile_is_default: &mut bool,
                            default_profile_path: &mut Option<String>,
                            first_profile_path: &mut Option<String>| {
        let Some(path) = profile_path.take() else {
            *profile_is_relative = true;
            *profile_is_default = false;
            return;
        };

        let resolved = if *profile_is_relative {
            base_dir.join(&path)
        } else {
            PathBuf::from(&path)
        };

        if first_profile_path.is_none() {
            *first_profile_path = Some(resolved.to_string_lossy().to_string());
        }
        if *profile_is_default {
            *default_profile_path = Some(resolved.to_string_lossy().to_string());
        }

        *profile_is_relative = true;
        *profile_is_default = false;
    };

    for raw_line in ini_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if section == SectionKind::Profile {
                finalize_profile(
                    &mut profile_path,
                    &mut profile_is_relative,
                    &mut profile_is_default,
                    &mut default_profile_path,
                    &mut first_profile_path,
                );
            }

            let section_name = &line[1..line.len() - 1];
            section = if section_name.starts_with("Install") {
                SectionKind::Install
            } else if section_name.starts_with("Profile") {
                SectionKind::Profile
            } else {
                SectionKind::Other
            };
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match section {
            SectionKind::Install if key == "Default" => {
                install_default_path = Some(base_dir.join(value).to_string_lossy().to_string());
            }
            SectionKind::Profile => match key {
                "Path" => profile_path = Some(value.to_string()),
                "IsRelative" => profile_is_relative = value != "0",
                "Default" => profile_is_default = value == "1",
                _ => {}
            },
            SectionKind::Other | SectionKind::Install => {}
        }
    }

    if section == SectionKind::Profile {
        finalize_profile(
            &mut profile_path,
            &mut profile_is_relative,
            &mut profile_is_default,
            &mut default_profile_path,
            &mut first_profile_path,
        );
    }

    install_default_path
        .or(default_profile_path)
        .or(first_profile_path)
        .map(PathBuf::from)
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn decode_mozlz4_bytes(data: &[u8]) -> std::result::Result<Vec<u8>, String> {
    const HEADER: &[u8; 8] = b"mozLz40\0";

    if data.len() < 12 {
        return Err("mozlz4 数据长度不足".to_string());
    }
    if &data[..8] != HEADER {
        return Err("mozlz4 文件头不匹配".to_string());
    }

    let expected_len = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
    let src = &data[12..];
    let mut out = Vec::with_capacity(expected_len);
    let mut index = 0usize;

    while index < src.len() {
        let token = src[index];
        index += 1;

        let mut literal_len = (token >> 4) as usize;
        if literal_len == 15 {
            loop {
                let extra = *src
                    .get(index)
                    .ok_or_else(|| "mozlz4 字面量长度越界".to_string())?;
                index += 1;
                literal_len += extra as usize;
                if extra != 255 {
                    break;
                }
            }
        }

        let literal_end = index + literal_len;
        if literal_end > src.len() {
            return Err("mozlz4 字面量块越界".to_string());
        }
        out.extend_from_slice(&src[index..literal_end]);
        index = literal_end;

        if index >= src.len() {
            break;
        }

        let offset = u16::from_le_bytes([
            *src.get(index)
                .ok_or_else(|| "mozlz4 offset 越界".to_string())?,
            *src.get(index + 1)
                .ok_or_else(|| "mozlz4 offset 越界".to_string())?,
        ]) as usize;
        index += 2;

        if offset == 0 || offset > out.len() {
            return Err("mozlz4 offset 非法".to_string());
        }

        let mut match_len = (token & 0x0F) as usize;
        if match_len == 15 {
            loop {
                let extra = *src
                    .get(index)
                    .ok_or_else(|| "mozlz4 匹配长度越界".to_string())?;
                index += 1;
                match_len += extra as usize;
                if extra != 255 {
                    break;
                }
            }
        }
        match_len += 4;

        for match_index in (out.len() - offset..).take(match_len) {
            let value = *out
                .get(match_index)
                .ok_or_else(|| "mozlz4 匹配引用越界".to_string())?;
            out.push(value);
        }
    }

    if out.len() != expected_len {
        return Err(format!(
            "mozlz4 解码长度不匹配: expected={}, actual={}",
            expected_len,
            out.len()
        ));
    }

    Ok(out)
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn normalize_session_store_title(value: &str) -> &str {
    let title = value.trim();
    for sep in [" — ", " - "] {
        if let Some((
            page,
            "Mozilla Firefox" | "Firefox" | "Zen Browser" | "Zen" | "LibreWolf" | "Waterfox"
            | "Floorp",
        )) = title.rsplit_once(sep)
        {
            return page.trim();
        }
    }
    title
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
struct FirefoxTabSnapshot {
    entry_title: String,
    url: String,
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn extract_firefox_tab_snapshots_from_value(value: &Value) -> Vec<FirefoxTabSnapshot> {
    let Some(windows) = value.get("windows").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut snapshots = Vec::new();

    for window in windows {
        let Some(tabs) = window.get("tabs").and_then(Value::as_array) else {
            continue;
        };
        for tab in tabs {
            if tab.get("hidden").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(entry) = tab
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| tab.get("entries")?.get(index))
            else {
                continue;
            };
            let Some(entry_title) = entry.get("title").and_then(Value::as_str).map(str::trim)
            else {
                continue;
            };
            let Some(url) = entry
                .get("url")
                .and_then(Value::as_str)
                .and_then(normalize_browser_url_candidate)
            else {
                continue;
            };
            snapshots.push(FirefoxTabSnapshot {
                entry_title: entry_title.to_string(),
                url,
            });
        }
    }

    snapshots
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn pick_best_firefox_tab_url(tabs: &[FirefoxTabSnapshot], window_title: &str) -> Option<String> {
    let title = normalize_session_store_title(window_title);
    if title.is_empty() {
        return None;
    }

    // sessionstore 的选中项可能滞后，按它猜 URL 会影响域名隐私过滤。
    let mut urls = tabs
        .iter()
        .filter(|tab| tab.entry_title == title)
        .map(|tab| &tab.url);
    let url = urls.next()?;
    urls.all(|other| other == url).then(|| url.clone())
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn is_zen_browser_name(app_lower: &str) -> bool {
    let stem = app_lower.trim().trim_end_matches(".exe").trim();
    stem == "zen" || stem == "zen-bin" || stem == "zen-browser" || stem.contains("zen browser")
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn firefox_family_session_store_base_dir(app_lower: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let roaming_dir =
            dirs::data_dir().or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))?;

        if app_lower.contains("librewolf") {
            Some(roaming_dir.join("librewolf"))
        } else if app_lower.contains("waterfox") {
            Some(roaming_dir.join("Waterfox"))
        } else if app_lower.contains("floorp") {
            Some(roaming_dir.join("Floorp"))
        } else if is_zen_browser_name(app_lower) {
            Some(roaming_dir.join("zen"))
        } else if app_lower.contains("firefox") {
            Some(roaming_dir.join("Mozilla").join("Firefox"))
        } else {
            None
        }
    }

    #[cfg(target_os = "macos")]
    {
        let app_support_dir = dirs::data_dir()?;

        if app_lower.contains("librewolf") {
            Some(app_support_dir.join("LibreWolf"))
        } else if app_lower.contains("waterfox") {
            Some(app_support_dir.join("Waterfox"))
        } else if app_lower.contains("floorp") {
            Some(app_support_dir.join("Floorp"))
        } else if is_zen_browser_name(app_lower) {
            Some(app_support_dir.join("Zen"))
        } else if app_lower.contains("firefox") {
            Some(app_support_dir.join("Firefox"))
        } else {
            None
        }
    }

    #[cfg(target_os = "linux")]
    {
        let home_dir = dirs::home_dir()?;

        if app_lower.contains("librewolf") {
            Some(home_dir.join(".librewolf"))
        } else if app_lower.contains("waterfox") {
            Some(home_dir.join(".waterfox"))
        } else if app_lower.contains("floorp") {
            Some(home_dir.join(".floorp"))
        } else if is_zen_browser_name(app_lower) {
            Some(home_dir.join(".zen"))
        } else if app_lower.contains("firefox") {
            Some(home_dir.join(".mozilla/firefox"))
        } else {
            None
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = app_lower;
        None
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
const FIREFOX_SESSION_CACHE_TTL: Duration = Duration::from_secs(300);

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
struct FirefoxSessionCacheEntry {
    modified: Option<SystemTime>,
    len: u64,
    cached_at: Instant,
    tabs: Arc<[FirefoxTabSnapshot]>,
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
static FIREFOX_SESSION_STORE_CACHE: Lazy<Mutex<HashMap<PathBuf, FirefoxSessionCacheEntry>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn read_cached_firefox_session_tabs(session_path: &Path) -> Option<Arc<[FirefoxTabSnapshot]>> {
    let meta = std::fs::metadata(session_path).ok()?;
    let modified = meta.modified().ok();
    let len = meta.len();
    let now = Instant::now();

    if let Ok(mut cache) = FIREFOX_SESSION_STORE_CACHE.lock() {
        cache.retain(|_, entry| {
            now.saturating_duration_since(entry.cached_at) < FIREFOX_SESSION_CACHE_TTL
        });
        if let Some(entry) = cache.get_mut(session_path) {
            if entry.modified == modified && entry.len == len {
                entry.cached_at = now;
                return Some(Arc::clone(&entry.tabs));
            }
        }
    }

    let raw = std::fs::read(session_path).ok()?;
    let decoded = decode_mozlz4_bytes(&raw).ok()?;
    drop(raw);
    let value = serde_json::from_slice::<Value>(&decoded).ok()?;
    drop(decoded);
    // 立即提取轻量标签页摘要并释放整棵 serde_json::Value DOM（避免 30–200 MB 常驻及命中深拷贝）
    let tabs: Arc<[FirefoxTabSnapshot]> = extract_firefox_tab_snapshots_from_value(&value).into();
    drop(value);

    if let Ok(mut cache) = FIREFOX_SESSION_STORE_CACHE.lock() {
        if cache.len() >= 8 {
            cache.clear();
        }
        cache.insert(
            session_path.to_path_buf(),
            FirefoxSessionCacheEntry {
                modified,
                len,
                cached_at: now,
                tabs: Arc::clone(&tabs),
            },
        );
    }

    Some(tabs)
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn firefox_family_session_store_url(app_name: &str, window_title: &str) -> Option<String> {
    let app_lower = app_name.to_lowercase();
    let base_dir = firefox_family_session_store_base_dir(&app_lower)?;
    let ini_path = base_dir.join("profiles.ini");
    let ini_content = std::fs::read_to_string(&ini_path).ok()?;
    let profile_dir = firefox_family_profile_dir_from_ini(&base_dir, &ini_content)?;

    let session_paths = [
        profile_dir
            .join("sessionstore-backups")
            .join("recovery.jsonlz4"),
        profile_dir.join("sessionstore.jsonlz4"),
    ];

    // recovery 可读时，关停前的旧快照不能用来补它找不到的标签页。
    session_paths
        .iter()
        .find_map(|path| read_cached_firefox_session_tabs(path))
        .and_then(|tabs| pick_best_firefox_tab_url(&tabs, window_title))
}

/// 获取当前活动窗口信息
#[cfg(target_os = "windows")]
pub fn get_active_window() -> Result<ActiveWindow> {
    get_active_window_with_options(true)
}

#[cfg(target_os = "windows")]
pub fn get_active_window_fast() -> Result<ActiveWindow> {
    get_active_window_with_options(false)
}

/// 解析 UWP 应用在 `ApplicationFrameHost.exe` 下托管的真实子窗口进程 PID。
/// 优先匹配类名为 `Windows.UI.Core.CoreWindow` 的子窗口，否则回退首个非宿主 PID 子窗口。
#[cfg(target_os = "windows")]
fn resolve_uwp_child_pid_windows(hwnd: winapi::shared::windef::HWND, host_pid: u32) -> Option<u32> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use winapi::shared::minwindef::{BOOL, FALSE, LPARAM, TRUE};
    use winapi::shared::windef::HWND;
    use winapi::um::winuser::{EnumChildWindows, GetClassNameW, GetWindowThreadProcessId};

    struct UwpLookup {
        host_pid: u32,
        core_window_pid: Option<u32>,
        fallback_pid: Option<u32>,
    }

    unsafe extern "system" fn enum_uwp_child(child: HWND, lparam: LPARAM) -> BOOL {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let state = &mut *(lparam as *mut UwpLookup);
            let mut child_pid: u32 = 0;
            GetWindowThreadProcessId(child, &mut child_pid);
            if child_pid == 0 || child_pid == state.host_pid {
                return TRUE;
            }
            let mut class_buf = [0u16; 128];
            let len = GetClassNameW(child, class_buf.as_mut_ptr(), class_buf.len() as i32);
            if len > 0 {
                let class_name = OsString::from_wide(&class_buf[..len as usize])
                    .to_string_lossy()
                    .to_string();
                if class_name == "Windows.UI.Core.CoreWindow" {
                    state.core_window_pid = Some(child_pid);
                    return FALSE;
                }
            }
            if state.fallback_pid.is_none() {
                state.fallback_pid = Some(child_pid);
            }
            TRUE
        }))
        .unwrap_or(FALSE)
    }

    let mut lookup = UwpLookup {
        host_pid,
        core_window_pid: None,
        fallback_pid: None,
    };
    unsafe {
        EnumChildWindows(
            hwnd,
            Some(enum_uwp_child),
            &mut lookup as *mut UwpLookup as LPARAM,
        );
    }
    lookup.core_window_pid.or(lookup.fallback_pid)
}

#[cfg(target_os = "windows")]
fn resolve_process_name_windows(
    pid: u32,
    executable_path: Option<&str>,
    window_title: &str,
) -> String {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::OpenProcess;
    use winapi::um::psapi::GetModuleBaseNameW;
    use winapi::um::winnt::PROCESS_QUERY_INFORMATION;

    const PROCESS_QUERY_LIMITED: u32 = 0x1000;

    if pid == 0 {
        return "Unknown".to_string();
    }

    unsafe {
        // 方法一：PROCESS_QUERY_LIMITED_INFORMATION + GetModuleBaseNameW
        let handle = OpenProcess(PROCESS_QUERY_LIMITED, 0, pid);
        if !handle.is_null() {
            let mut name: [u16; 256] = [0; 256];
            let len = GetModuleBaseNameW(handle, std::ptr::null_mut(), name.as_mut_ptr(), 256);
            CloseHandle(handle);
            if len > 0 {
                return OsString::from_wide(&name[..len as usize])
                    .to_string_lossy()
                    .to_string();
            }
        }

        // 方法二：回退完整权限
        let handle2 = OpenProcess(PROCESS_QUERY_INFORMATION | 0x0010, 0, pid);
        if !handle2.is_null() {
            let mut name: [u16; 256] = [0; 256];
            let len = GetModuleBaseNameW(handle2, std::ptr::null_mut(), name.as_mut_ptr(), 256);
            CloseHandle(handle2);
            if len > 0 {
                return OsString::from_wide(&name[..len as usize])
                    .to_string_lossy()
                    .to_string();
            }
        }
    }

    // 方法三：QueryFullProcessImageNameW
    get_process_name_by_image(pid).unwrap_or_else(|| {
        if let Some(name_from_path) = executable_path.and_then(|path| {
            std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.to_string())
        }) {
            name_from_path
        } else if !window_title.is_empty() {
            window_title
                .split(" - ")
                .last()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s.len() < 40)
                .unwrap_or_else(|| "Unknown".to_string())
        } else {
            "Unknown".to_string()
        }
    })
}

#[cfg(target_os = "windows")]
fn get_active_window_with_options(include_browser_url: bool) -> Result<ActiveWindow> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use winapi::um::winuser::{
        GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            // null HWND 出现在睡眠/现代待机唤醒、UAC弹窗、窗口切换瞬间等场景
            // 此时没有真实的前台窗口，不应伪造应用名，由调用方决定如何处理
            return Err(AppError::Unknown("没有前台窗口".to_string()));
        }

        // 获取窗口标题（剥离挂起时系统追加的"（未响应）"后缀）
        let mut title: [u16; 512] = [0; 512];
        let len = GetWindowTextW(hwnd, title.as_mut_ptr(), 512);
        let window_title = if len > 0 {
            strip_not_responding_suffix(
                OsString::from_wide(&title[..len as usize])
                    .to_string_lossy()
                    .as_ref(),
            )
        } else {
            String::new()
        };

        // 获取进程ID
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);

        let mut executable_path = if pid > 0 {
            get_process_image_path(pid)
        } else {
            None
        };
        let mut raw_app_name =
            resolve_process_name_windows(pid, executable_path.as_deref(), &window_title);

        // UWP 应用外层由 ApplicationFrameHost.exe 托管：通过子窗口 CoreWindow 解析真实应用进程
        if pid > 0
            && raw_app_name
                .trim_end_matches(".exe")
                .trim_end_matches(".EXE")
                .eq_ignore_ascii_case("ApplicationFrameHost")
        {
            if let Some(child_pid) = resolve_uwp_child_pid_windows(hwnd, pid) {
                let child_exe = get_process_image_path(child_pid);
                let child_name =
                    resolve_process_name_windows(child_pid, child_exe.as_deref(), &window_title);
                if !child_name.is_empty() && child_name != "Unknown" {
                    executable_path = child_exe.or(executable_path);
                    raw_app_name = child_name;
                }
            }
        }

        let app_name = normalize_display_app_name(&raw_app_name);
        let is_minimized = IsIconic(hwnd) != 0;
        let is_private =
            work_review_core::privacy::is_private_browser_window_title(&app_name, &window_title);

        // 尝试获取浏览器 URL (Windows)，使用归一化后的应用名与原始标题；无痕窗口不再触发 UIA 扫描
        let browser_url = if include_browser_url && !is_private {
            get_browser_url_windows(&app_name, &window_title, hwnd as isize)
        } else {
            None
        };

        let window_title = clean_browser_window_title(&window_title, &app_name);

        let window_bounds = {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) != 0 {
                let width = (rect.right - rect.left).max(0) as u32;
                let height = (rect.bottom - rect.top).max(0) as u32;
                if width > 0 && height > 0 {
                    Some(WindowBounds {
                        x: rect.left,
                        y: rect.top,
                        width,
                        height,
                    })
                } else {
                    None
                }
            } else {
                None
            }
        };

        Ok(ActiveWindow {
            app_name,
            window_title,
            browser_url,
            executable_path,
            window_bounds,
            is_minimized,
            is_private,
        })
    }
}

/// 通过 QueryFullProcessImageNameW 获取进程可执行文件完整路径，仅需低权限
#[cfg(target_os = "windows")]
fn get_process_image_path(pid: u32) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::OpenProcess;
    use winapi::um::winbase::QueryFullProcessImageNameW;

    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    unsafe {
        // 只需 PROCESS_QUERY_LIMITED_INFORMATION，对 UAC 保护进程也有效
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return None;
        }

        let mut capacity = 512usize;
        let mut resolved = None;
        while capacity <= 4096 {
            let mut buf = vec![0u16; capacity];
            let mut size = capacity as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
            if ok != 0 && size > 0 {
                resolved = normalize_executable_path(
                    OsString::from_wide(&buf[..size as usize])
                        .to_string_lossy()
                        .as_ref(),
                );
                break;
            }
            if std::io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER) {
                break;
            }
            capacity *= 2;
        }
        CloseHandle(handle);

        resolved
    }
}

/// 通过 QueryFullProcessImageNameW 获取进程可执行文件名，仅需低权限
/// 返回 exe 文件名（不含路径，如 "WINWORD.EXE"），作为 GetModuleBaseNameW 的备用
#[cfg(target_os = "windows")]
fn get_process_name_by_image(pid: u32) -> Option<String> {
    get_process_image_path(pid).and_then(|full_path| {
        full_path
            .split('\\')
            .next_back()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
    })
}

/// 进程 ID → 展示用应用名（与前台窗口采集同一套归一化），供截图遮罩判断隐私级别。
/// 无法读取进程信息时返回空字符串。
#[cfg(target_os = "windows")]
pub(crate) fn display_app_name_for_pid(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    get_process_name_by_image(pid)
        .map(|name| normalize_display_app_name(&name))
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn normalize_executable_path(path: &str) -> Option<String> {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }

    Some(trimmed.replace('/', "\\"))
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BrowserUrlCacheKey {
    identity: BrowserWindowIdentity,
    raw_window_title: String,
}

#[cfg(any(target_os = "windows", test))]
impl BrowserUrlCacheKey {
    fn new(hwnd: isize, pid: u32, raw_window_title: &str) -> Self {
        Self {
            identity: BrowserWindowIdentity { hwnd, pid },
            raw_window_title: raw_window_title.to_string(),
        }
    }
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BrowserWindowIdentity {
    hwnd: isize,
    pid: u32,
}

#[cfg(any(target_os = "windows", test))]
const BROWSER_URL_TICKET_PENDING: u8 = 0;
#[cfg(any(target_os = "windows", test))]
const BROWSER_URL_TICKET_RUNNING: u8 = 1;
#[cfg(any(target_os = "windows", test))]
const BROWSER_URL_TICKET_CANCELLED: u8 = 2;

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone)]
struct BrowserUrlQueryTicket {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    key: BrowserUrlCacheKey,
    deadline_ms: u64,
    state: Arc<AtomicU8>,
}

#[cfg(any(target_os = "windows", test))]
impl BrowserUrlQueryTicket {
    fn new(key: BrowserUrlCacheKey, deadline_ms: u64) -> Self {
        Self {
            key,
            deadline_ms,
            state: Arc::new(AtomicU8::new(BROWSER_URL_TICKET_PENDING)),
        }
    }

    fn cancel_if_pending(&self) -> bool {
        self.state
            .compare_exchange(
                BROWSER_URL_TICKET_PENDING,
                BROWSER_URL_TICKET_CANCELLED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    fn try_start(&self, now_ms: u64, key_is_current: bool, query_is_active: bool) -> bool {
        if now_ms >= self.deadline_ms || !key_is_current || !query_is_active {
            self.cancel_if_pending();
            return false;
        }

        self.state
            .compare_exchange(
                BROWSER_URL_TICKET_PENDING,
                BROWSER_URL_TICKET_RUNNING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }
}

/// 固定工作线程的等待槽：正在执行的任务之外，只保留最新一个待处理任务。
#[cfg(any(target_os = "windows", test))]
struct LatestOnlySlot<T> {
    pending: Option<T>,
}

#[cfg(any(target_os = "windows", test))]
impl<T> Default for LatestOnlySlot<T> {
    fn default() -> Self {
        Self { pending: None }
    }
}

#[cfg(any(target_os = "windows", test))]
impl<T> LatestOnlySlot<T> {
    fn replace(&mut self, value: T) -> Option<T> {
        self.pending.replace(value)
    }

    fn take(&mut self) -> Option<T> {
        self.pending.take()
    }
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy)]
struct BrowserUrlProtectionConfig {
    success_ttl_ms: u64,
    failure_ttl_ms: u64,
    slow_query_threshold_ms: u64,
    circuit_breaker_cooldown_ms: u64,
}

#[cfg(target_os = "windows")]
impl Default for BrowserUrlProtectionConfig {
    fn default() -> Self {
        Self {
            // 缓存键含 (hwnd, pid, raw_window_title)，标题一变立即失效；
            // 标题未变化时延长 TTL 到 15 秒，大幅减少静态浏览页的重复 UIA 扫描。
            success_ttl_ms: 15_000,
            failure_ttl_ms: 3_000,
            slow_query_threshold_ms: 1_000,
            circuit_breaker_cooldown_ms: 20_000,
        }
    }
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum BrowserUrlQueryDecision {
    StartQuery,
    UseCached(Option<String>),
    QueryInFlight,
    CircuitOpen,
}

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone)]
struct BrowserUrlCacheEntry {
    value: Option<String>,
    expires_at_ms: u64,
}

#[cfg(any(target_os = "windows", test))]
struct BrowserUrlProtection {
    config: BrowserUrlProtectionConfig,
    cache: HashMap<BrowserUrlCacheKey, BrowserUrlCacheEntry>,
    in_flight_windows: HashSet<BrowserWindowIdentity>,
    circuit_open_until_by_window: HashMap<BrowserWindowIdentity, u64>,
}

#[cfg(any(target_os = "windows", test))]
impl BrowserUrlProtection {
    fn new(config: BrowserUrlProtectionConfig) -> Self {
        Self {
            config,
            cache: HashMap::new(),
            in_flight_windows: HashSet::new(),
            circuit_open_until_by_window: HashMap::new(),
        }
    }

    /// 纯状态判断：调用方传入单调递增毫秒数，避免测试依赖真实时间。
    fn begin_query(&mut self, key: &BrowserUrlCacheKey, now_ms: u64) -> BrowserUrlQueryDecision {
        self.cache.retain(|_, entry| entry.expires_at_ms > now_ms);
        self.circuit_open_until_by_window
            .retain(|_, open_until_ms| *open_until_ms > now_ms);

        if let Some(entry) = self.cache.get(key) {
            return BrowserUrlQueryDecision::UseCached(entry.value.clone());
        }

        // 同一 HWND 标题变化时，旧标题结果不得再占用缓存，避免 URL 串号和状态增长。
        self.cache
            .retain(|cached_key, _| cached_key.identity.hwnd != key.identity.hwnd);

        if self
            .circuit_open_until_by_window
            .contains_key(&key.identity)
        {
            return BrowserUrlQueryDecision::CircuitOpen;
        }

        if !self.in_flight_windows.insert(key.identity) {
            return BrowserUrlQueryDecision::QueryInFlight;
        }

        BrowserUrlQueryDecision::StartQuery
    }

    /// 完成查询并写入成功/失败缓存；返回值表示本次慢查询是否打开了熔断器。
    fn finish_query(
        &mut self,
        key: &BrowserUrlCacheKey,
        started_at_ms: u64,
        finished_at_ms: u64,
        value: Option<String>,
        force_circuit_open: bool,
    ) -> bool {
        self.in_flight_windows.remove(&key.identity);

        // 调用方等待超时表示工作线程可能仍在 UIA 内部阻塞；此时只开启熔断，
        // 不写失败缓存，确保 begin_query 明确走 CircuitOpen 分支并使用低成本兜底。
        if !force_circuit_open {
            let ttl_ms = if value.is_some() {
                self.config.success_ttl_ms
            } else {
                self.config.failure_ttl_ms
            };
            self.cache.insert(
                key.clone(),
                BrowserUrlCacheEntry {
                    value,
                    expires_at_ms: finished_at_ms.saturating_add(ttl_ms),
                },
            );
        }

        let elapsed_ms = finished_at_ms.saturating_sub(started_at_ms);
        let is_slow = force_circuit_open || elapsed_ms >= self.config.slow_query_threshold_ms;
        if is_slow {
            self.circuit_open_until_by_window.insert(
                key.identity,
                finished_at_ms.saturating_add(self.config.circuit_breaker_cooldown_ms),
            );
        }

        is_slow
    }

    fn is_query_active(&mut self, key: &BrowserUrlCacheKey, now_ms: u64) -> bool {
        self.circuit_open_until_by_window
            .retain(|_, open_until_ms| *open_until_ms > now_ms);
        self.in_flight_windows.contains(&key.identity)
            && !self
                .circuit_open_until_by_window
                .contains_key(&key.identity)
    }

    fn discard_query_with_cooldown(&mut self, key: &BrowserUrlCacheKey, now_ms: u64) {
        self.in_flight_windows.remove(&key.identity);
        let open_until_ms = now_ms.saturating_add(self.config.failure_ttl_ms);
        self.circuit_open_until_by_window
            .entry(key.identity)
            .and_modify(|current| *current = (*current).max(open_until_ms))
            .or_insert(open_until_ms);
    }
}

#[cfg(target_os = "windows")]
static WINDOWS_BROWSER_URL_PROTECTION: Lazy<Mutex<BrowserUrlProtection>> = Lazy::new(|| {
    Mutex::new(BrowserUrlProtection::new(
        BrowserUrlProtectionConfig::default(),
    ))
});

#[cfg(target_os = "windows")]
static WINDOWS_BROWSER_URL_PROTECTION_CLOCK: Lazy<Instant> = Lazy::new(Instant::now);

#[cfg(target_os = "windows")]
const WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS: u64 = 350;

#[cfg(target_os = "windows")]
#[derive(Debug)]
enum BrowserUrlWorkerResponse {
    Completed(Option<String>),
    Replaced,
    Skipped,
}

#[cfg(target_os = "windows")]
struct BrowserUrlQueryJob {
    app_name: String,
    ticket: BrowserUrlQueryTicket,
    response_tx: mpsc::SyncSender<BrowserUrlWorkerResponse>,
}

/// Windows UIA 只能在一个固定线程中串行执行。若该线程被第三方辅助功能树阻塞，
/// 调用方仍会在有界时间内返回；等待槽只保留最新任务，避免不断创建阻塞线程。
#[cfg(target_os = "windows")]
struct WindowsBrowserUrlWorker {
    queue: Arc<(Mutex<LatestOnlySlot<BrowserUrlQueryJob>>, Condvar)>,
    available: bool,
}

#[cfg(target_os = "windows")]
impl WindowsBrowserUrlWorker {
    fn new() -> Self {
        let queue: Arc<(Mutex<LatestOnlySlot<BrowserUrlQueryJob>>, Condvar)> =
            Arc::new((Mutex::new(LatestOnlySlot::default()), Condvar::new()));
        let worker_queue = Arc::clone(&queue);
        let available = thread::Builder::new()
            .name("work-review-browser-uia".to_string())
            .spawn(move || {
                // 在固定 UIA 工作线程内复用 COM UIAutomation 实例与按 HWND 缓存的地址栏元素
                let mut uia_session = WindowsUiaSession::default();
                loop {
                    let job = {
                        let (queue_lock, queue_ready) = &*worker_queue;
                        let mut slot = queue_lock
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        while slot.pending.is_none() {
                            slot = queue_ready
                                .wait(slot)
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                        }
                        slot.take().expect("待处理任务已由条件变量确认")
                    };

                    let now_ms = windows_browser_url_now_ms();
                    let key_is_current = browser_url_cache_key_is_current_windows(&job.ticket.key);
                    let query_is_active = WINDOWS_BROWSER_URL_PROTECTION
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .is_query_active(&job.ticket.key, now_ms);
                    if !job
                        .ticket
                        .try_start(now_ms, key_is_current, query_is_active)
                    {
                        let _ = job.response_tx.send(BrowserUrlWorkerResponse::Skipped);
                        continue;
                    }

                    let hwnd = job.ticket.key.identity.hwnd;
                    let window_title = job.ticket.key.raw_window_title.as_str();
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        query_browser_url_windows_unprotected(
                            &mut uia_session,
                            &job.app_name,
                            window_title,
                            hwnd,
                        )
                    }))
                    .unwrap_or_else(|_| {
                        log::warn!("浏览器 URL 工作线程捕获到异常，重置 UIA 会话: hwnd={hwnd}");
                        uia_session.reset();
                        None
                    });
                    let _ = job
                        .response_tx
                        .send(BrowserUrlWorkerResponse::Completed(result));
                }
            })
            .map(|_| true)
            .unwrap_or_else(|error| {
                log::error!("启动浏览器 URL UIA 工作线程失败: {error}");
                false
            });

        Self { queue, available }
    }

    fn submit_latest(&self, job: BrowserUrlQueryJob) -> bool {
        if !self.available {
            return false;
        }

        let (queue_lock, queue_ready) = &*self.queue;
        let mut slot = queue_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(replaced) = slot.replace(job) {
            let _ = replaced.ticket.cancel_if_pending();
            let _ = replaced
                .response_tx
                .try_send(BrowserUrlWorkerResponse::Replaced);
        }
        queue_ready.notify_one();
        true
    }
}

#[cfg(target_os = "windows")]
static WINDOWS_BROWSER_URL_WORKER: Lazy<WindowsBrowserUrlWorker> =
    Lazy::new(WindowsBrowserUrlWorker::new);

#[cfg(target_os = "windows")]
fn windows_browser_url_now_ms() -> u64 {
    WINDOWS_BROWSER_URL_PROTECTION_CLOCK
        .elapsed()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

#[cfg(target_os = "windows")]
fn get_window_process_id_windows(hwnd: isize) -> u32 {
    if hwnd == 0 {
        return 0;
    }

    let mut pid = 0;
    unsafe {
        winapi::um::winuser::GetWindowThreadProcessId(
            hwnd as winapi::shared::windef::HWND,
            &mut pid,
        );
    }
    pid
}

#[cfg(target_os = "windows")]
fn get_raw_window_title_windows(hwnd: isize) -> Option<String> {
    if hwnd == 0 {
        return None;
    }

    let mut title: [u16; 512] = [0; 512];
    let len = unsafe {
        winapi::um::winuser::GetWindowTextW(
            hwnd as winapi::shared::windef::HWND,
            title.as_mut_ptr(),
            title.len() as i32,
        )
    };
    if len <= 0 {
        return None;
    }

    Some(String::from_utf16_lossy(&title[..len as usize]))
}

#[cfg(target_os = "windows")]
fn browser_url_cache_key_is_current_windows(key: &BrowserUrlCacheKey) -> bool {
    get_window_process_id_windows(key.identity.hwnd) == key.identity.pid
        && get_raw_window_title_windows(key.identity.hwnd).as_deref()
            == Some(key.raw_window_title.as_str())
}

/// 从窗口获取浏览器 URL (Windows)
/// UIA 固定在线程中串行执行，并通过短 TTL、单飞、熔断和有界等待抑制扫描风暴。
#[cfg(target_os = "windows")]
fn get_browser_url_windows(app_name: &str, window_title: &str, hwnd: isize) -> Option<String> {
    if !is_browser_app(app_name) {
        return None;
    }

    // resolve_browser_url_for_window 可能传入清理后的标题；统一重新读取 HWND 的原始标题，
    // 确保所有入口共享同一个缓存键。读取失败时再使用调用方标题兜底。
    let raw_window_title = get_raw_window_title_windows(hwnd);
    let effective_window_title = raw_window_title.as_deref().unwrap_or(window_title);
    let pid = get_window_process_id_windows(hwnd);
    let key = BrowserUrlCacheKey::new(hwnd, pid, effective_window_title);
    let started_at_ms = windows_browser_url_now_ms();
    let decision = WINDOWS_BROWSER_URL_PROTECTION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .begin_query(&key, started_at_ms);

    match decision {
        BrowserUrlQueryDecision::UseCached(value) => return value,
        BrowserUrlQueryDecision::QueryInFlight => {
            log::trace!("浏览器 URL 查询已在执行，跳过重复 UIA 扫描: hwnd={hwnd}, pid={pid}");
            return fallback_browser_url_windows(app_name, effective_window_title, false);
        }
        BrowserUrlQueryDecision::CircuitOpen => {
            log::trace!("浏览器 URL 查询处于熔断冷却期: hwnd={hwnd}, pid={pid}");
            return fallback_browser_url_windows(app_name, effective_window_title, false);
        }
        BrowserUrlQueryDecision::StartQuery => {}
    }

    let (response_tx, response_rx) = mpsc::sync_channel(1);
    let ticket = BrowserUrlQueryTicket::new(
        key.clone(),
        started_at_ms.saturating_add(WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS),
    );
    let submitted = WINDOWS_BROWSER_URL_WORKER.submit_latest(BrowserUrlQueryJob {
        app_name: app_name.to_string(),
        ticket: ticket.clone(),
        response_tx,
    });
    if !submitted {
        WINDOWS_BROWSER_URL_PROTECTION
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .finish_query(&key, started_at_ms, started_at_ms, None, true);
        return fallback_browser_url_windows(app_name, effective_window_title, false);
    }

    let response =
        response_rx.recv_timeout(Duration::from_millis(WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS));
    let finished_at_ms = windows_browser_url_now_ms();
    match response {
        Ok(BrowserUrlWorkerResponse::Completed(result)) => {
            if !browser_url_cache_key_is_current_windows(&key) {
                WINDOWS_BROWSER_URL_PROTECTION
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .discard_query_with_cooldown(&key, finished_at_ms);
                log::trace!("浏览器窗口在 URL 查询期间已变化，丢弃旧结果: hwnd={hwnd}, pid={pid}");
                return fallback_browser_url_windows(app_name, effective_window_title, false);
            }

            let opened_circuit = WINDOWS_BROWSER_URL_PROTECTION
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .finish_query(&key, started_at_ms, finished_at_ms, result.clone(), false);
            if opened_circuit {
                log::warn!(
                    "浏览器 URL 查询耗时 {}ms，已对 hwnd={}, pid={} 熔断 {}ms",
                    finished_at_ms.saturating_sub(started_at_ms),
                    hwnd,
                    pid,
                    BrowserUrlProtectionConfig::default().circuit_breaker_cooldown_ms
                );
            }
            result
        }
        Ok(BrowserUrlWorkerResponse::Replaced) => {
            WINDOWS_BROWSER_URL_PROTECTION
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .finish_query(&key, started_at_ms, finished_at_ms, None, false);
            log::trace!("浏览器 URL 待处理任务被更新窗口替换: hwnd={hwnd}, pid={pid}");
            fallback_browser_url_windows(app_name, effective_window_title, false)
        }
        Ok(BrowserUrlWorkerResponse::Skipped) => {
            WINDOWS_BROWSER_URL_PROTECTION
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .discard_query_with_cooldown(&key, finished_at_ms);
            log::trace!("浏览器 URL 待处理任务已失效并跳过: hwnd={hwnd}, pid={pid}");
            fallback_browser_url_windows(app_name, effective_window_title, false)
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = ticket.cancel_if_pending();
            WINDOWS_BROWSER_URL_PROTECTION
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .finish_query(&key, started_at_ms, finished_at_ms, None, true);
            log::warn!(
                "浏览器 URL 查询等待超过 {}ms，已立即返回并熔断: hwnd={}, pid={}",
                WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS,
                hwnd,
                pid
            );
            fallback_browser_url_windows(app_name, effective_window_title, false)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = ticket.cancel_if_pending();
            WINDOWS_BROWSER_URL_PROTECTION
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .finish_query(&key, started_at_ms, finished_at_ms, None, true);
            log::warn!("浏览器 URL 工作线程响应通道断开: hwnd={hwnd}, pid={pid}");
            fallback_browser_url_windows(app_name, effective_window_title, false)
        }
    }
}

#[cfg(target_os = "windows")]
fn firefox_family_session_store_url_cached_only(
    app_name: &str,
    window_title: &str,
) -> Option<String> {
    let app_lower = app_name.to_lowercase();
    let base_dir = firefox_family_session_store_base_dir(&app_lower)?;
    let now = Instant::now();
    let tabs = {
        let cache = FIREFOX_SESSION_STORE_CACHE.lock().ok()?;
        cache
            .iter()
            .filter(|(path, entry)| {
                path.starts_with(&base_dir)
                    && now.saturating_duration_since(entry.cached_at) < FIREFOX_SESSION_CACHE_TTL
            })
            .max_by_key(|(_, entry)| entry.cached_at)
            .map(|(_, entry)| Arc::clone(&entry.tabs))?
    };
    pick_best_firefox_tab_url(&tabs, window_title)
}

#[cfg(target_os = "windows")]
fn fallback_browser_url_windows(
    app_name: &str,
    window_title: &str,
    allow_disk_decode: bool,
) -> Option<String> {
    let app_lower = app_name.to_lowercase();
    if matches_firefox_family_browser(&app_lower) {
        let session_url = if allow_disk_decode {
            firefox_family_session_store_url(app_name, window_title)
        } else {
            firefox_family_session_store_url_cached_only(app_name, window_title)
        };
        if let Some(url) = session_url {
            log::debug!("浏览器 URL 命中 Firefox/Zen sessionstore 兜底");
            return Some(url);
        }
    }
    infer_browser_page_hint(window_title)
}

#[cfg(any(target_os = "windows", test))]
fn is_windows_uia_address_bar_hint(name: &str, class_name: &str, automation_id: &str) -> bool {
    let name_lower = name.to_lowercase();
    let class_lower = class_name.to_lowercase();
    let auto_lower = automation_id.to_lowercase();

    name_lower.contains("address")
        || name_lower.contains("地址")
        || name_lower.contains("网址")
        || name_lower.contains("網址")
        || name_lower.contains("location")
        || name_lower.contains("omnibox")
        || name_lower.contains("urlbar")
        || name_lower == "url"
        || name_lower.contains("url ")
        || name_lower.contains(" url")
        || name_lower.contains("search or enter")
        || name_lower.contains("搜索或输入")
        || name_lower.contains("搜尋或輸入")
        || name_lower.contains("アドレス")
        || name_lower.contains("주소")
        || class_lower.contains("omnibox")
        || class_lower.contains("address")
        || class_lower.contains("urlbar")
        || auto_lower.contains("urlbar")
        || auto_lower.contains("omnibox")
        || auto_lower.contains("address")
        || auto_lower == "view_1012"
        || auto_lower == "addresseditbox"
}

#[cfg(any(target_os = "windows", test))]
fn score_windows_uia_url_candidate(
    is_edit: bool,
    is_document: bool,
    from_value_pattern: bool,
    name: &str,
    class_name: &str,
    automation_id: &str,
    raw: &str,
) -> Option<(i32, String)> {
    let url = normalize_browser_url_candidate(raw)?;
    let raw_lower = raw.trim().to_lowercase();
    let has_http_scheme = raw_lower.starts_with("http://") || raw_lower.starts_with("https://");
    let has_special_scheme = raw_lower.starts_with("file://")
        || raw_lower.starts_with("chrome://")
        || raw_lower.starts_with("edge://")
        || raw_lower.starts_with("about:");

    if is_document {
        // PWA / 全屏无地址栏窗口兜底：仅采信 Document 控件的 ValuePattern/LegacyIAccessiblePattern 中的显式 http(s)://，
        // 绝不从 Document.Name（网页标题）猜测 URL，且得分低于真实地址栏 Edit（85+）。
        if from_value_pattern
            && has_http_scheme
            && !work_review_core::categorize::is_merged_domain(&url)
        {
            return Some((65, url));
        }
        return None;
    }

    if !is_edit {
        return None;
    }

    let address_like = is_windows_uia_address_bar_hint(name, class_name, automation_id);
    let mut score = 35;
    if address_like {
        score += 50;
    }
    if from_value_pattern {
        score += 10;
    }
    if has_http_scheme {
        score += 30;
    } else if has_special_scheme {
        score += 15;
    }

    if score >= 60 && (address_like || (from_value_pattern && has_http_scheme)) {
        Some((score, url))
    } else {
        None
    }
}

/// 固定在 UIA 工作线程内的会话状态：复用 `UIAutomation` COM 实例，并按 HWND 缓存地址栏元素，
/// 避免每次轮询都重新初始化 COM 或遍历整个浏览器辅助功能树（且彻底移除 PowerShell 子进程兜底）。
#[cfg(target_os = "windows")]
#[derive(Default)]
struct WindowsUiaSession {
    automation: Option<uiautomation::UIAutomation>,
    address_bar_cache: HashMap<isize, uiautomation::UIElement>,
}

#[cfg(target_os = "windows")]
impl WindowsUiaSession {
    const MAX_CACHED_HWNDS: usize = 16;
    const MAX_VISITED_NODES: usize = 512;

    fn reset(&mut self) {
        self.automation = None;
        self.address_bar_cache.clear();
    }

    fn ensure_automation(&mut self) -> Option<&uiautomation::UIAutomation> {
        if self.automation.is_none() {
            self.automation = uiautomation::UIAutomation::new().ok();
        }
        self.automation.as_ref()
    }

    fn should_skip_child_type(control_type: uiautomation::types::ControlType) -> bool {
        use uiautomation::types::ControlType;
        matches!(
            control_type,
            ControlType::Tab
                | ControlType::TabItem
                | ControlType::Button
                | ControlType::Text
                | ControlType::Image
                | ControlType::Hyperlink
                | ControlType::Menu
                | ControlType::MenuBar
                | ControlType::MenuItem
                | ControlType::List
                | ControlType::ListItem
                | ControlType::Tree
                | ControlType::TreeItem
                | ControlType::Table
                | ControlType::DataGrid
                | ControlType::ScrollBar
                | ControlType::StatusBar
                | ControlType::Thumb
                | ControlType::Separator
                | ControlType::CheckBox
                | ControlType::RadioButton
                | ControlType::Slider
                | ControlType::ProgressBar
                | ControlType::ToolTip
        )
    }

    fn is_priority_control_type(control_type: uiautomation::types::ControlType) -> bool {
        use uiautomation::types::ControlType;
        matches!(
            control_type,
            ControlType::Edit | ControlType::ComboBox | ControlType::ToolBar
        )
    }

    fn extract_url_from_control(
        control: &uiautomation::UIElement,
        control_type: uiautomation::types::ControlType,
    ) -> Option<(i32, String)> {
        use uiautomation::patterns::{UILegacyIAccessiblePattern, UIValuePattern};
        use uiautomation::types::ControlType;

        let is_edit = control_type == ControlType::Edit;
        let is_document = control_type == ControlType::Document;
        if !is_edit && !is_document {
            return None;
        }

        let name = control.get_name().unwrap_or_default();
        let class_name = if is_edit {
            control.get_classname().unwrap_or_default()
        } else {
            String::new()
        };
        let automation_id = if is_edit {
            control.get_automation_id().unwrap_or_default()
        } else {
            String::new()
        };

        let mut candidates: Vec<(bool, String)> = Vec::with_capacity(3);
        if let Ok(pattern) = control.get_pattern::<UIValuePattern>() {
            if let Ok(value) = pattern.get_value() {
                if !value.trim().is_empty() {
                    candidates.push((true, value));
                }
            }
        }
        if let Ok(pattern) = control.get_pattern::<UILegacyIAccessiblePattern>() {
            if let Ok(value) = pattern.get_value() {
                if !value.trim().is_empty() {
                    candidates.push((true, value));
                }
            }
        }
        if is_edit && !name.trim().is_empty() {
            candidates.push((false, name.clone()));
        }

        let mut best: Option<(i32, String)> = None;
        for (from_value_pattern, raw) in candidates {
            let Some((score, url)) = score_windows_uia_url_candidate(
                is_edit,
                is_document,
                from_value_pattern,
                &name,
                &class_name,
                &automation_id,
                &raw,
            ) else {
                continue;
            };
            if best
                .as_ref()
                .map(|(best_score, _)| score > *best_score)
                .unwrap_or(true)
            {
                best = Some((score, url));
            }
        }
        best
    }

    fn get_url(&mut self, hwnd: isize) -> Option<String> {
        use uiautomation::types::{ControlType, Handle};

        // 快路径：命中该窗口已缓存的地址栏元素，直接读取 ValuePattern，无需遍历整棵 UIA 树。
        if let Some(cached) = self.address_bar_cache.get(&hwnd) {
            if let Some((_, url)) = Self::extract_url_from_control(cached, ControlType::Edit) {
                return Some(url);
            }
            self.address_bar_cache.remove(&hwnd);
        }

        let window_element = {
            let first_try = self
                .ensure_automation()
                .and_then(|automation| automation.element_from_handle(Handle::from(hwnd)).ok());
            match first_try {
                Some(el) => el,
                None => {
                    // COM 实例异常时重建一次重试
                    self.reset();
                    self.ensure_automation()?
                        .element_from_handle(Handle::from(hwnd))
                        .ok()?
                }
            }
        };
        let automation = self.automation.as_ref()?;
        let walker = automation.get_control_view_walker().ok()?;
        let root_type = window_element
            .get_control_type()
            .unwrap_or(ControlType::Window);
        let started = Instant::now();
        let budget = Duration::from_millis(WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS - 50);
        let mut queue = std::collections::VecDeque::from([(window_element, root_type, 0u8)]);
        let mut visited = 0;
        let mut best_match: Option<(i32, String)> = None;

        // 剪枝非地址栏子树（Tab/TabItem/Button/Menu/List/Tree 等），优先探索 ToolBar/ComboBox/Edit，
        // 避免大量标签页或书签耗尽节点上限或等待预算。
        while let Some((element, control_type, depth)) = queue.pop_front() {
            if visited >= Self::MAX_VISITED_NODES || started.elapsed() >= budget {
                break;
            }
            visited += 1;

            if matches!(control_type, ControlType::Edit | ControlType::Document) {
                if let Some((score, url)) = Self::extract_url_from_control(&element, control_type) {
                    if control_type == ControlType::Edit && score >= 85 {
                        if self.address_bar_cache.len() >= Self::MAX_CACHED_HWNDS {
                            self.address_bar_cache.clear();
                        }
                        self.address_bar_cache.insert(hwnd, element);
                        return Some(url);
                    }
                    if best_match
                        .as_ref()
                        .is_none_or(|(best_score, _)| score > *best_score)
                    {
                        best_match = Some((score, url));
                    }
                }
            }
            if control_type == ControlType::Document || depth >= 12 {
                continue;
            }
            let mut child = walker.get_first_child(&element).ok();
            while let Some(next) = child {
                if visited + queue.len() >= Self::MAX_VISITED_NODES || started.elapsed() >= budget {
                    break;
                }
                child = walker.get_next_sibling(&next).ok();
                let Ok(child_type) = next.get_control_type() else {
                    continue;
                };
                if Self::should_skip_child_type(child_type) {
                    continue;
                }
                if Self::is_priority_control_type(child_type) {
                    queue.push_front((next, child_type, depth + 1));
                } else {
                    queue.push_back((next, child_type, depth + 1));
                }
            }
        }
        best_match.map(|(_, url)| url)
    }
}

#[cfg(target_os = "windows")]
fn query_browser_url_windows_unprotected(
    uia_session: &mut WindowsUiaSession,
    app_name: &str,
    window_title: &str,
    hwnd: isize,
) -> Option<String> {
    // 仅使用复用的原生 UI Automation COM 接口，不再派生注定超时的 PowerShell 子进程。
    if let Some(url) = uia_session.get_url(hwnd) {
        log::debug!("浏览器 URL 命中原生 UIA");
        return Some(url);
    }

    // UIA 失败时：在后台工作线程执行 Firefox 系 sessionstore.jsonlz4 兜底，最终回退窗口标题提取
    let fallback = fallback_browser_url_windows(app_name, window_title, true);
    if fallback.is_none() {
        log::debug!("浏览器 URL 获取失败，未能提取有效地址");
    }
    fallback
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    #[cfg(target_os = "macos")]
    use super::{best_browser_url_candidate_from_output, browser_url_ui_script_macos};
    use super::{
        browser_url_script_macos, browser_url_system_events_process_name_macos,
        build_linux_x11_active_window, clean_browser_window_title, decode_mozlz4_bytes,
        extract_firefox_tab_snapshots_from_value, find_focused_sway_node,
        firefox_family_profile_dir_from_ini, firefox_family_session_store_base_dir,
        is_current_process_owner, matches_firefox_family_browser,
        normalize_macos_frontmost_app_name, parse_gnome_focused_window_dbus_output,
        parse_hyprland_window_bounds, parse_kdotool_geometry_output,
        parse_xdotool_geometry_shell_output, pick_best_firefox_tab_url,
        resolve_browser_url_for_window_linux, score_windows_uia_url_candidate,
        strip_not_responding_suffix, BrowserUrlCacheKey, BrowserUrlProtection,
        BrowserUrlProtectionConfig, BrowserUrlQueryDecision, BrowserUrlQueryTicket, LatestOnlySlot,
        WindowBounds,
    };
    use std::path::Path;
    #[cfg(target_os = "macos")]
    use std::{
        env, fs,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "需显式指定本机浏览器 HWND 与预期主机，不切换或修改用户窗口"]
    fn 原生地址栏实机读取应在等待预算内返回并命中缓存() {
        let hwnd: isize = std::env::var("WORK_REVIEW_BROWSER_TEST_HWND")
            .expect("需要测试窗口 HWND")
            .parse()
            .unwrap();
        let expected_host = std::env::var("WORK_REVIEW_BROWSER_TEST_HOST").unwrap();
        let mut session = super::WindowsUiaSession::default();
        for attempt in 0..2 {
            let started = std::time::Instant::now();
            let url = session.get_url(hwnd).expect("应读到浏览器地址栏 URL");
            let elapsed = started.elapsed();
            assert_eq!(
                work_review_core::config::PrivacyConfig::extract_domain(&url),
                expected_host
            );
            assert!(elapsed.as_millis() < u128::from(super::WINDOWS_BROWSER_URL_WAIT_TIMEOUT_MS));
            println!("UIA attempt={attempt} elapsed_ms={}", elapsed.as_millis());
        }
    }

    #[test]
    fn 未响应后缀应被剥离且不影响正常标题() {
        assert_eq!(strip_not_responding_suffix("ChatGPT（未响应）"), "ChatGPT");
        assert_eq!(
            strip_not_responding_suffix("任务管理器 (未响应)"),
            "任务管理器"
        );
        assert_eq!(
            strip_not_responding_suffix("Notepad (Not Responding)"),
            "Notepad"
        );
        assert_eq!(strip_not_responding_suffix("App (not responding) "), "App");
        assert_eq!(
            strip_not_responding_suffix("正常标题 - ChatGPT"),
            "正常标题 - ChatGPT"
        );
        assert_eq!(strip_not_responding_suffix(""), "");
        // 后缀必须是结尾才剥离
        assert_eq!(
            strip_not_responding_suffix("（未响应）的窗口记录"),
            "（未响应）的窗口记录",
        );
    }

    #[test]
    fn current_process_owner当前进程拥有的浮动窗口应被识别() {
        assert!(is_current_process_owner(Some(24418.0), 24418));
    }

    #[test]
    fn current_process_owner其他进程或缺少pid时不应识别为自身窗口() {
        assert!(!is_current_process_owner(Some(24419.0), 24418));
        assert!(!is_current_process_owner(None, 24418));
    }

    fn windows浏览器url保护测试配置() -> BrowserUrlProtectionConfig {
        BrowserUrlProtectionConfig {
            success_ttl_ms: 3_000,
            failure_ttl_ms: 2_000,
            slow_query_threshold_ms: 1_000,
            circuit_breaker_cooldown_ms: 20_000,
        }
    }

    fn windows浏览器url保护测试键(
        hwnd: isize,
        pid: u32,
        title: &str,
    ) -> BrowserUrlCacheKey {
        BrowserUrlCacheKey::new(hwnd, pid, title)
    }

    #[test]
    fn windows浏览器url保护_成功结果应在短ttl内复用并在到期后重查() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(100, 1000, "页面 A - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(!protection.finish_query(
            &key,
            0,
            100,
            Some("https://example.com/a".to_string()),
            false
        ));
        assert_eq!(
            protection.begin_query(&key, 3_099),
            BrowserUrlQueryDecision::UseCached(Some("https://example.com/a".to_string()))
        );
        assert_eq!(
            protection.begin_query(&key, 3_100),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_失败结果也应在短ttl内抑制重复扫描() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(101, 1001, "页面 B - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(!protection.finish_query(&key, 0, 100, None, false));
        assert_eq!(
            protection.begin_query(&key, 2_099),
            BrowserUrlQueryDecision::UseCached(None)
        );
        assert_eq!(
            protection.begin_query(&key, 2_100),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_相同hwnd标题变化时不得复用旧url() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let old_key = windows浏览器url保护测试键(102, 1002, "旧页面 - Google Chrome");
        let new_key = windows浏览器url保护测试键(102, 1002, "新页面 - Google Chrome");

        assert_eq!(
            protection.begin_query(&old_key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        protection.finish_query(
            &old_key,
            0,
            100,
            Some("https://example.com/old".to_string()),
            false,
        );

        assert_eq!(
            protection.begin_query(&new_key, 200),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_同一hwnd只允许一个在途查询() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let first_key = windows浏览器url保护测试键(103, 1003, "页面 A - Google Chrome");
        let same_hwnd_key = windows浏览器url保护测试键(103, 1003, "页面 B - Google Chrome");
        let other_hwnd_key =
            windows浏览器url保护测试键(104, 1004, "页面 C - Google Chrome");

        assert_eq!(
            protection.begin_query(&first_key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert_eq!(
            protection.begin_query(&same_hwnd_key, 1),
            BrowserUrlQueryDecision::QueryInFlight
        );
        assert_eq!(
            protection.begin_query(&other_hwnd_key, 1),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_慢查询应触发熔断并在冷却后恢复() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(105, 1005, "页面 D - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(protection.finish_query(
            &key,
            0,
            1_500,
            Some("https://example.com/slow".to_string()),
            false
        ));
        assert_eq!(
            protection.begin_query(&key, 4_501),
            BrowserUrlQueryDecision::CircuitOpen
        );
        assert_eq!(
            protection.begin_query(&key, 21_499),
            BrowserUrlQueryDecision::CircuitOpen
        );
        assert_eq!(
            protection.begin_query(&key, 21_500),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_hwnd被新进程复用时不得继承旧状态() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let old_key = windows浏览器url保护测试键(106, 2001, "相同标题 - Google Chrome");
        let reused_key = windows浏览器url保护测试键(106, 2002, "相同标题 - Google Chrome");

        assert_eq!(
            protection.begin_query(&old_key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(protection.finish_query(
            &old_key,
            0,
            1_500,
            Some("https://example.com/old".to_string()),
            false
        ));

        assert_eq!(
            protection.begin_query(&reused_key, 1_501),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_等待超时应立即打开熔断() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(107, 1007, "慢页面 - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(protection.finish_query(&key, 0, 300, None, true));
        assert_eq!(
            protection.begin_query(&key, 301),
            BrowserUrlQueryDecision::CircuitOpen
        );
    }

    #[test]
    fn windows浏览器url保护_窗口变化后丢弃旧查询仍应短暂冷却() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(108, 1008, "页面 - Google Chrome");
        let changed_key = windows浏览器url保护测试键(108, 1008, "动态标题 - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        protection.discard_query_with_cooldown(&key, 100);
        assert_eq!(
            protection.begin_query(&changed_key, 101),
            BrowserUrlQueryDecision::CircuitOpen
        );
        assert_eq!(
            protection.begin_query(&changed_key, 2_100),
            BrowserUrlQueryDecision::StartQuery
        );
    }

    #[test]
    fn windows浏览器url保护_超时后工作线程不得再领取任务() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(109, 1009, "慢页面 - Google Chrome");

        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(protection.is_query_active(&key, 100));

        protection.finish_query(&key, 0, 350, None, true);
        assert!(!protection.is_query_active(&key, 351));
    }

    #[test]
    fn windows浏览器url任务_开始执行与取消必须原子互斥() {
        let key = windows浏览器url保护测试键(110, 1010, "页面 - Google Chrome");
        let running_ticket = BrowserUrlQueryTicket::new(key.clone(), 350);

        assert!(running_ticket.try_start(349, true, true));
        assert!(!running_ticket.cancel_if_pending());

        let cancelled_ticket = BrowserUrlQueryTicket::new(key.clone(), 350);
        assert!(cancelled_ticket.cancel_if_pending());
        assert!(!cancelled_ticket.try_start(100, true, true));

        let expired_ticket = BrowserUrlQueryTicket::new(key.clone(), 350);
        assert!(!expired_ticket.try_start(350, true, true));

        let stale_ticket = BrowserUrlQueryTicket::new(key.clone(), 350);
        assert!(!stale_ticket.try_start(100, false, true));

        let inactive_ticket = BrowserUrlQueryTicket::new(key, 350);
        assert!(!inactive_ticket.try_start(100, true, false));
    }

    #[test]
    fn windows浏览器url保护_默认策略应在标题未变时延长缓存ttl() {
        let mut protection = BrowserUrlProtection::new(windows浏览器url保护测试配置());
        let key = windows浏览器url保护测试键(111, 1011, "静态页面 - Google Chrome");
        assert_eq!(
            protection.begin_query(&key, 0),
            BrowserUrlQueryDecision::StartQuery
        );
        assert!(!protection.finish_query(&key, 0, 50, Some("https://docs.rs".to_string()), false));
        assert_eq!(
            protection.begin_query(&key, 1_500),
            BrowserUrlQueryDecision::UseCached(Some("https://docs.rs".to_string()))
        );
    }

    #[test]
    fn windows浏览器url工作队列只保留最新待处理任务() {
        let mut slot = LatestOnlySlot::default();

        assert_eq!(slot.replace(1), None);
        assert_eq!(slot.replace(2), Some(1));
        assert_eq!(slot.take(), Some(2));
        assert_eq!(slot.take(), None);
    }

    #[test]
    fn 通用_electron_进程名应优先使用应用路径还原真实名称() {
        assert_eq!(
            normalize_macos_frontmost_app_name(
                "Electron",
                "欢迎使用",
                Some("com.trae.app"),
                Some("/Applications/Trae.app"),
            ),
            "Trae"
        );
        assert_eq!(
            normalize_macos_frontmost_app_name(
                "Electron Helper",
                "",
                Some("com.trae.cn"),
                Some("/Applications/Trae CN.app"),
            ),
            "Trae CN"
        );
    }

    #[test]
    fn 通用_electron_进程名应在缺少路径时回退到_bundle_id() {
        assert_eq!(
            normalize_macos_frontmost_app_name(
                "Electron",
                "",
                Some("com.bytedance.doubao.browser"),
                None,
            ),
            "Doubao Browser"
        );
    }

    #[test]
    fn 明确进程名不应被窗口标题里的浏览器关键词覆盖() {
        // 回归：PyCharm 标题含 "edge"（test_edge_cloud.py / README_EDGE.md），
        // 曾把 PyCharm 误判为 Microsoft Edge，导致活动 app_name 与 executable_path 不一致，
        // 进而让图标解析（旧逻辑无条件信任 path）显示成编译器图标。
        assert_eq!(
            super::normalize_electron_app_name("PyCharm", "deploy_pickup – test_edge_cloud.py"),
            "PyCharm"
        );
        assert_eq!(
            super::normalize_electron_app_name("PyCharm", "algorithm_core – README_EDGE.md"),
            "PyCharm"
        );
        // VS Code 可执行名为 "Code"，标题即便含浏览器关键词也不应被覆盖。
        assert_eq!(
            super::normalize_electron_app_name("Code", "main.ts - Google Chrome docs"),
            "Code"
        );
    }

    #[test]
    fn 通用_helper_进程仍可用窗口标题还原浏览器名() {
        // 正向：Chrome Helper 是 generic 进程，标题含 chrome 仍应还原为 Google Chrome。
        assert_eq!(
            super::normalize_electron_app_name("Chrome Helper", "某页面 - Google Chrome"),
            "Google Chrome"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 进程内浏览器脚本应隔离失败并保留多行候选和中文() {
        use super::macos_browser_script::run;

        assert_eq!(
            run(r#"return "https://example.com/一""#.into()).as_deref(),
            Some("https://example.com/一")
        );
        assert_eq!(run("error number -1743".into()), None);
        let output = run(
            r#"return "value" & tab & "https://example.com/二" & linefeed & "title" & tab & "标题""#
                .into(),
        )
        .unwrap();
        assert_eq!(output, "value\thttps://example.com/二\ntitle\t标题");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn zen_浏览器应走_system_events_兜底() {
        assert_eq!(
            browser_url_system_events_process_name_macos("zen browser"),
            Some("Zen")
        );
        let script = browser_url_ui_script_macos("Zen");
        assert!(script.contains(r#"tell process "Zen""#));
        assert!(script.contains("AXTextField"));
        assert!(script.contains("toolbar 1 of frontWin"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn zen_ui_采集脚本应能通过编译() {
        let script = browser_url_ui_script_macos("Zen");
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX_EPOCH")
            .as_nanos();
        let compiled_path = env::temp_dir().join(format!("zen-url-ui-{unique}.scpt"));

        let output = Command::new("osacompile")
            .arg("-e")
            .arg(&script)
            .arg("-o")
            .arg(&compiled_path)
            .output()
            .expect("应能调用 osacompile");

        if compiled_path.exists() {
            let _ = fs::remove_file(&compiled_path);
        }

        assert!(
            output.status.success(),
            "脚本编译失败: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 直接_applescript_浏览器脚本应先检查应用是否仍在运行() {
        let cases = [
            ("google chrome", "Google Chrome"),
            ("safari", "Safari"),
            ("edge", "Microsoft Edge"),
            ("arc", "Arc"),
            ("brave", "Brave Browser"),
            ("opera", "Opera"),
            ("vivaldi", "Vivaldi"),
            ("chromium", "Chromium"),
            ("orion", "Orion"),
            ("sidekick", "Sidekick"),
        ];

        for (app_lower, app_name) in cases {
            let (script, _) = browser_url_script_macos(app_lower).expect("应返回浏览器脚本");
            assert!(
                script.contains(&format!(r#"if application "{app_name}" is running then"#)),
                "{app_name} 脚本缺少运行态守卫"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 浏览器_url候选应优先完整路径() {
        let output = r#"
https://www.google.com.hk
www.google.com.hk
https://www.google.com.hk/search?q=张凌赫
"#;

        assert_eq!(
            best_browser_url_candidate_from_output(output),
            Some("https://www.google.com.hk/search?q=张凌赫".to_string())
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 浏览器_url候选应优先地址栏值字段() {
        let output = r#"
title	https://linux.dofttopic
name	https://linux.dofttopic
value	https://linux.do/latest
"#;

        assert_eq!(
            best_browser_url_candidate_from_output(output),
            Some("https://linux.do/latest".to_string())
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn 可疑的_host_only_浏览器候选应被忽略() {
        let output = r#"
title	https://linux.dofttopic
name	https://linux.dofttopic
"#;

        assert_eq!(best_browser_url_candidate_from_output(output), None);
    }

    #[test]
    fn 应从_profiles_ini_解析默认_profile目录() {
        let ini = r#"
[Install6ED35B3CA1B5D3AF]
Default=Profiles/wkm9x2lf.Default (release)
Locked=1

[Profile1]
Name=Default Profile
IsRelative=1
Path=Profiles/rb6yc5s2.Default Profile
Default=1

[Profile0]
Name=Default (release)
IsRelative=1
Path=Profiles/wkm9x2lf.Default (release)
"#;

        let profile_dir = firefox_family_profile_dir_from_ini(Path::new("/tmp/Zen"), ini)
            .expect("应解析出默认 profile");

        assert_eq!(
            profile_dir,
            Path::new("/tmp/Zen/Profiles/wkm9x2lf.Default (release)")
        );
    }

    #[test]
    fn mozlz4_字面量块应能解码() {
        let data = [
            b'm', b'o', b'z', b'L', b'z', b'4', b'0', 0, 5, 0, 0, 0, 0x50, b'h', b'e', b'l', b'l',
            b'o',
        ];

        let decoded = decode_mozlz4_bytes(&data).expect("应成功解码");
        assert_eq!(decoded, b"hello");
    }

    #[test]
    fn mozlz4_匹配块应能解码() {
        let data = [
            b'm', b'o', b'z', b'L', b'z', b'4', b'0', 0, 9, 0, 0, 0, 0x32, b'a', b'b', b'c', 0x03,
            0x00,
        ];

        let decoded = decode_mozlz4_bytes(&data).expect("应成功解码");
        assert_eq!(decoded, b"abcabcabc");
    }

    #[test]
    fn 应从_sessionstore_提取当前激活标签页_url() {
        let value = serde_json::json!({
            "selectedWindow": 1,
            "windows": [
                {
                    "selected": 2,
                    "tabs": [
                        {
                            "index": 1,
                            "entries": [
                                {"url": "https://example.com/older", "title": "旧页面"}
                            ]
                        },
                        {
                            "index": 2,
                            "entries": [
                                {"url": "https://example.com/step-1", "title": "步骤 1"},
                                {"url": "https://example.com/final?q=1", "title": "最终页面"}
                            ]
                        }
                    ]
                }
            ]
        });

        let tabs = extract_firefox_tab_snapshots_from_value(&value);
        assert_eq!(
            pick_best_firefox_tab_url(&tabs, "最终页面 - Mozilla Firefox").as_deref(),
            Some("https://example.com/final?q=1")
        );
        assert_eq!(
            pick_best_firefox_tab_url(&tabs, "最终页面 — Mozilla Firefox").as_deref(),
            Some("https://example.com/final?q=1")
        );
        assert_eq!(
            pick_best_firefox_tab_url(&tabs, "最终页面 — Zen Browser").as_deref(),
            Some("https://example.com/final?q=1")
        );
        assert_eq!(pick_best_firefox_tab_url(&tabs, ""), None);
        assert_eq!(
            pick_best_firefox_tab_url(&tabs, "步骤 1 - Mozilla Firefox"),
            None
        );
    }

    #[test]
    fn sessionstore_selected滞后时应优先窗口标题匹配的标签页() {
        let value = serde_json::json!({
            "selectedWindow": 1,
            "windows": [
                {
                    "selected": 1,
                    "tabs": [
                        {
                            "index": 1,
                            "lastAccessed": 10,
                            "entries": [
                                {"url": "about:newtab", "title": "Mozilla Firefox"}
                            ]
                        },
                        {
                            "index": 1,
                            "lastAccessed": 20,
                            "entries": [
                                {
                                    "url": "https://www.google.com/search?q=test",
                                    "title": "定的计划 - Google 搜索"
                                }
                            ]
                        }
                    ]
                }
            ]
        });

        let tabs = extract_firefox_tab_snapshots_from_value(&value);
        assert_eq!(
            pick_best_firefox_tab_url(&tabs, "定的计划 - Google 搜索").as_deref(),
            Some("https://www.google.com/search?q=test")
        );
    }

    #[test]
    fn sessionstore缺少唯一标题匹配时应保留未知网址的脱敏判定() {
        use work_review_core::config::PrivacyConfig;
        use work_review_core::privacy::{PrivacyAction, PrivacyFilter};

        let value = serde_json::json!({"windows": [{"tabs": [
            {"index": 1, "entries": [{"url": "https://public.example/old", "title": "New"}]},
            {"index": 1, "entries": [{"url": "https://public.example/work", "title": "Workspace"}]},
            {"index": 1, "entries": [{"url": "https://private.example/work", "title": "Workspace"}]}
        ]}]});
        let tabs = extract_firefox_tab_snapshots_from_value(&value);
        let filter = PrivacyFilter::from_config(&PrivacyConfig {
            excluded_domains: vec![String::from("private.example")],
            ..PrivacyConfig::default()
        });

        for title in [
            "Current - Mozilla Firefox",
            "New Tab - Mozilla Firefox",
            "Workspace - Mozilla Firefox",
        ] {
            let url = pick_best_firefox_tab_url(&tabs, title);
            assert_eq!(url, None, "{title}");
            assert_eq!(
                filter.check_privacy_full("Firefox", title, url.as_deref()),
                PrivacyAction::Anonymize
            );
        }
    }

    #[test]
    fn gnome_focused_window_dbus输出应解析为活动窗口() {
        let output =
            "('{\"title\":\"OpenAI Docs - Firefox\",\"wm_class\":\"firefox\",\"wm_class_instance\":\"Navigator\",\"x\":120,\"y\":48,\"width\":1440,\"height\":960,\"pid\":4242}',)";

        let window = parse_gnome_focused_window_dbus_output(output).expect("应解析成功");

        assert_eq!(window.window_title, "OpenAI Docs");
        assert_eq!(window.app_name, "Firefox");
        assert_eq!(window.browser_url, None);
        assert_eq!(
            window.window_bounds,
            Some(WindowBounds {
                x: 120,
                y: 48,
                width: 1440,
                height: 960,
            })
        );
    }

    #[test]
    fn gnome_focused_window_dbus空对象应视为无活动窗口() {
        assert!(parse_gnome_focused_window_dbus_output("('{}',)").is_err());
    }

    #[test]
    fn gnome完整窗口查询也应尝试解析浏览器url() {
        let output = r#"('{"title":"https://example.com - Google Chrome","wm_class":"google-chrome","pid":1234,"x":10,"y":20,"width":1200,"height":800}',)"#;

        let window = parse_gnome_focused_window_dbus_output(output).expect("应解析成功");

        assert_eq!(window.browser_url, Some("https://example.com".to_string()));
    }

    #[test]
    fn x11完整窗口查询也应尝试解析浏览器url() {
        let window = build_linux_x11_active_window(
            "Google Chrome".to_string(),
            "https://example.com/tasks?id=1 - Google Chrome".to_string(),
            Some("/usr/bin/google-chrome".to_string()),
            None,
        );

        assert_eq!(window.app_name, "Google Chrome");
        assert_eq!(window.window_title, "https://example.com/tasks?id=1");
        assert_eq!(
            window.browser_url,
            Some("https://example.com/tasks?id=1".to_string())
        );
    }

    #[test]
    fn xdotool几何输出应解析为窗口边界() {
        let output = "X=80\nY=64\nWIDTH=1728\nHEIGHT=1117\nSCREEN=0\n";
        assert_eq!(
            parse_xdotool_geometry_shell_output(output),
            Some(WindowBounds {
                x: 80,
                y: 64,
                width: 1728,
                height: 1117,
            })
        );
    }

    #[test]
    fn kdotool几何输出应解析为窗口边界() {
        let output = "Position: 40,88 (screen: 0)\nGeometry: 1600x900\n";
        assert_eq!(
            parse_kdotool_geometry_output(output),
            Some(WindowBounds {
                x: 40,
                y: 88,
                width: 1600,
                height: 900,
            })
        );
    }

    #[test]
    fn sway_get_tree_focused节点应解析为活动窗口节点() {
        let tree = serde_json::json!({
            "nodes": [
                {
                    "focused": false,
                    "nodes": [],
                    "floating_nodes": []
                },
                {
                    "focused": true,
                    "name": "README.md - nvim",
                    "app_id": "foot",
                    "pid": 4321,
                    "rect": { "x": 12, "y": 24, "width": 1440, "height": 900 },
                    "nodes": [],
                    "floating_nodes": []
                }
            ],
            "floating_nodes": []
        });

        let focused = find_focused_sway_node(&tree).expect("应找到 focused 节点");
        assert_eq!(
            focused.get("name").and_then(|v| v.as_str()),
            Some("README.md - nvim")
        );
    }

    #[test]
    fn hyprctl_activewindow应解析为窗口边界() {
        let value = serde_json::json!({
            "class": "firefox",
            "title": "OpenAI - Firefox",
            "pid": 777,
            "at": [256, 144],
            "size": [1280, 720]
        });

        assert_eq!(
            parse_hyprland_window_bounds(&value),
            Some(WindowBounds {
                x: 256,
                y: 144,
                width: 1280,
                height: 720,
            })
        );
    }

    #[test]
    fn linux_firefox_family根目录应按浏览器映射() {
        #[cfg(target_os = "linux")]
        {
            let home = dirs::home_dir().expect("应能获取 home 目录");
            assert_eq!(
                firefox_family_session_store_base_dir("firefox"),
                Some(home.join(".mozilla/firefox"))
            );
            assert_eq!(
                firefox_family_session_store_base_dir("zen browser"),
                Some(home.join(".zen"))
            );
        }
    }

    #[test]
    fn linux_browser_url入口应优先标题提取作为兜底() {
        assert_eq!(
            resolve_browser_url_for_window_linux(
                "Google Chrome",
                "https://example.com/tasks?id=1 - Google Chrome"
            ),
            Some("https://example.com/tasks?id=1".to_string())
        );
    }

    #[test]
    fn 浏览器标题应清理内存警告信息() {
        assert_eq!(
            clean_browser_window_title(
                "文档查看 - 内存用量高 - 841 MB - Google Chrome - momoi (行走的卫星)",
                "Google Chrome"
            ),
            "文档查看 - momoi (行走的卫星)"
        );
    }

    #[test]
    fn 浏览器标题应保留纯页面标题() {
        assert_eq!(
            clean_browser_window_title("GitHub - mozilla/rust: Rust", "Google Chrome"),
            "GitHub - mozilla/rust: Rust"
        );
    }

    #[test]
    fn 非浏览器标题不做清理() {
        assert_eq!(
            clean_browser_window_title("main.rs - My Project - Visual Studio Code", "Code"),
            "main.rs - My Project - Visual Studio Code"
        );
    }

    #[test]
    fn windows_uia地址栏评分应支持中英文多语种与pwa兜底() {
        // 中文 Firefox 隐藏协议头 + 网址文案 / urlbar-input
        let firefox_cn = score_windows_uia_url_candidate(
            true,
            false,
            true,
            "使用 Google 搜索，或者输入网址",
            "",
            "urlbar-input",
            "docs.rs/tokio/latest",
        );
        assert_eq!(
            firefox_cn,
            Some((95, "https://docs.rs/tokio/latest".to_string()))
        );

        // 繁体中文 Chrome / Edge Omnibox
        let chrome_tw = score_windows_uia_url_candidate(
            true,
            false,
            true,
            "網址和搜尋列",
            "OmniboxViewViews",
            "view_1012",
            "github.com/org/repo",
        );
        assert_eq!(
            chrome_tw,
            Some((95, "https://github.com/org/repo".to_string()))
        );

        // 带解码空格的搜索 URL
        let spaced = score_windows_uia_url_candidate(
            true,
            false,
            true,
            "地址和搜索栏",
            "OmniboxViewViews",
            "view_1012",
            "https://www.google.com/search?q=work review",
        );
        assert_eq!(
            spaced,
            Some((
                125,
                "https://www.google.com/search?q=work%20review".to_string()
            ))
        );

        // 日语 Chrome / Edge
        let chrome_jp = score_windows_uia_url_candidate(
            true,
            false,
            true,
            "アドレス検索バー",
            "",
            "",
            "example.jp/docs",
        );
        assert_eq!(chrome_jp, Some((95, "https://example.jp/docs".to_string())));

        // PWA / 全屏 Document：ValuePattern 显式 https:// 允许兜底（65 分 < 85 不污染地址栏缓存）
        let pwa_doc = score_windows_uia_url_candidate(
            false,
            true,
            true,
            "Linear - Workspace",
            "",
            "",
            "https://linear.app/team/issues",
        );
        assert_eq!(
            pwa_doc,
            Some((65, "https://linear.app/team/issues".to_string()))
        );

        // Document 的 Name 不得被采信
        assert_eq!(
            score_windows_uia_url_candidate(
                false,
                true,
                false,
                "https://linear.app/team/issues",
                "",
                "",
                "https://linear.app/team/issues",
            ),
            None
        );

        // 普通 Edit 的 Name（非 ValuePattern、非地址栏）不得误采
        assert_eq!(
            score_windows_uia_url_candidate(true, false, false, "查找", "", "", "example.com",),
            None
        );
    }

    #[test]
    fn firefox_family浏览器识别与根目录映射应跨平台生效() {
        assert!(matches_firefox_family_browser("firefox"));
        assert!(matches_firefox_family_browser("zen browser"));
        assert!(matches_firefox_family_browser("zen"));
        assert!(matches_firefox_family_browser("librewolf"));
        assert!(matches_firefox_family_browser("waterfox"));
        assert!(matches_firefox_family_browser("floorp"));
        assert!(!matches_firefox_family_browser("citizen"));
        assert!(!matches_firefox_family_browser("google chrome"));

        let firefox_dir = firefox_family_session_store_base_dir("firefox");
        let zen_dir = firefox_family_session_store_base_dir("zen browser");
        let floorp_dir = firefox_family_session_store_base_dir("floorp");

        #[cfg(target_os = "windows")]
        {
            assert!(firefox_dir
                .as_ref()
                .is_some_and(|p| p.ends_with(Path::new("Mozilla").join("Firefox"))));
            assert!(zen_dir.as_ref().is_some_and(|p| p.ends_with("zen")));
            assert!(floorp_dir.as_ref().is_some_and(|p| p.ends_with("Floorp")));
        }

        #[cfg(target_os = "macos")]
        {
            assert!(firefox_dir.as_ref().is_some_and(|p| p.ends_with("Firefox")));
            assert!(zen_dir.as_ref().is_some_and(|p| p.ends_with("Zen")));
            assert!(floorp_dir.as_ref().is_some_and(|p| p.ends_with("Floorp")));
        }

        #[cfg(target_os = "linux")]
        {
            assert!(firefox_dir
                .as_ref()
                .is_some_and(|p| p.ends_with(Path::new(".mozilla").join("firefox"))));
            assert!(zen_dir.as_ref().is_some_and(|p| p.ends_with(".zen")));
            assert!(floorp_dir.as_ref().is_some_and(|p| p.ends_with(".floorp")));
        }
    }

    #[test]
    fn macos浏览器脚本应支持多通道变体与精确arc匹配() {
        let cases = [
            ("google chrome canary", "Google Chrome Canary"),
            ("microsoft edge beta", "Microsoft Edge Beta"),
            ("safari technology preview", "Safari Technology Preview"),
            ("dia", "Dia"),
            ("comet", "Comet"),
            ("tabbit", "Tabbit"),
            ("qq browser", "QQBrowser"),
            ("yandex browser", "Yandex"),
            ("arc", "Arc"),
        ];
        for (app_lower, expected_target) in cases {
            let (script, _) = browser_url_script_macos(app_lower)
                .unwrap_or_else(|| panic!("应为 {app_lower} 生成脚本"));
            assert!(
                script.contains(&format!(
                    r#"if application "{expected_target}" is running then"#
                )),
                "{app_lower} 应定向到 {expected_target}"
            );
        }
        assert!(browser_url_script_macos("arch linux").is_none());
        assert_eq!(
            browser_url_system_events_process_name_macos("librewolf"),
            Some("LibreWolf")
        );
        assert_eq!(
            browser_url_system_events_process_name_macos("floorp"),
            Some("Floorp")
        );
        assert_eq!(
            browser_url_system_events_process_name_macos("duckduckgo"),
            Some("DuckDuckGo")
        );
        assert_eq!(
            browser_url_system_events_process_name_macos("citizen"),
            None
        );
    }
}

#[cfg(target_os = "macos")]
pub fn get_active_window() -> Result<ActiveWindow> {
    get_active_window_with_options(true)
}

#[cfg(target_os = "macos")]
pub fn get_active_window_fast() -> Result<ActiveWindow> {
    get_active_window_with_options(false)
}

/// AXUIElement / HIServices 最小绑定：仅覆盖前台窗口的标题与几何信息。
/// 权限要求与原 System Events 脚本一致（辅助功能），不新增授权弹窗。
/// 见 #181：每次 fork osascript 会被 LaunchServices 按 bundle 环境登记成短命的
/// "Work_Review" 应用，导致 Dock 图标每轮闪烁，故改为进程内原生采集。
#[cfg(target_os = "macos")]
mod macos_ax {
    use core_foundation::base::CFTypeRef;
    use core_foundation::string::CFStringRef;

    pub type AXUIElementRef = CFTypeRef;
    pub type AXValueRef = CFTypeRef;
    /// 0 = kAXErrorSuccess
    pub type AXError = i32;

    // kAXValueCGPointType / kAXValueCGSizeType
    #[repr(i32)]
    pub enum AXValueType {
        CGPointType = 1,
        CGSizeType = 2,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct AxPoint {
        pub x: f64,
        pub y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct AxSize {
        pub width: f64,
        pub height: f64,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        pub fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        pub fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout: f64) -> AXError;
        pub fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        pub fn AXValueGetValue(
            value: AXValueRef,
            the_type: AXValueType,
            value_ptr: *mut core::ffi::c_void,
        ) -> bool;
    }

    // AX 属性常量在现代 macOS SDK 中是宏而非导出符号：
    //   #define kAXFocusedWindowAttribute CFSTR("AXFocusedWindow")
    // （见 ApplicationServices/HIServices 的 AXAttributeConstants.h）。
    // HIServices 既不导出同名符号，SDK 的 .tbd 中也没有该符号，因此把
    // `extern "C" { static kAXFooAttribute: CFStringRef; }` 写成外部静态会在链接期
    // 报 `Undefined symbols for architecture arm64: _kAXFocusedWindowAttribute`。
    // 这里用与宏完全相同的字面量在进程内构造等值 CFString 传给 AX API。
    pub const ATTR_FOCUSED_WINDOW: &str = "AXFocusedWindow";
    pub const ATTR_TITLE: &str = "AXTitle";
    pub const ATTR_POSITION: &str = "AXPosition";
    pub const ATTR_SIZE: &str = "AXSize";
}

/// NSRunningApplication 信息：(localizedName, bundleIdentifier, executableURL.path, pid)
#[cfg(target_os = "macos")]
fn frontmost_running_app_identity() -> Option<(String, Option<String>, Option<String>, i32)> {
    use cocoa::base::{id, nil};

    unsafe {
        // 后台线程需自带 autorelease pool，避免 localizedName 等临时对象累积
        let pool: id = msg_send![class!(NSAutoreleasePool), new];
        let identity = (|| {
            let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let front: id = msg_send![workspace, frontmostApplication];
            if front == nil {
                return None;
            }

            let name = nsstring_to_string(msg_send![front, localizedName])?;
            let bundle_identifier = nsstring_to_string(msg_send![front, bundleIdentifier]);
            let executable_url: id = msg_send![front, executableURL];
            let app_path = if executable_url != nil {
                nsstring_to_string(msg_send![executable_url, path])
            } else {
                None
            };
            let pid: i32 = msg_send![front, processIdentifier];

            Some((name, bundle_identifier, app_path, pid))
        })();
        let _: () = msg_send![pool, drain];
        identity
    }
}

#[cfg(target_os = "macos")]
fn nsstring_to_string(value: cocoa::base::id) -> Option<String> {
    use std::ffi::CStr;

    if value == cocoa::base::nil {
        return None;
    }
    unsafe {
        let utf8: *const std::os::raw::c_char = msg_send![value, UTF8String];
        if utf8.is_null() {
            return None;
        }
        Some(CStr::from_ptr(utf8).to_string_lossy().into_owned())
    }
}

/// 读取 AX 属性值（Copy 规则，返回 +1 引用，调用方负责 CFRelease）
#[cfg(target_os = "macos")]
unsafe fn copy_ax_attribute(
    element: macos_ax::AXUIElementRef,
    attribute: core_foundation::string::CFStringRef,
) -> Option<core_foundation::base::CFTypeRef> {
    let mut value: core_foundation::base::CFTypeRef = std::ptr::null();
    if macos_ax::AXUIElementCopyAttributeValue(element, attribute, &mut value) != 0 {
        return None;
    }
    if value.is_null() {
        None
    } else {
        Some(value)
    }
}

#[cfg(target_os = "macos")]
unsafe fn with_ax_value<T>(
    element: macos_ax::AXUIElementRef,
    attribute: core_foundation::string::CFStringRef,
    extract: impl FnOnce(macos_ax::AXValueRef) -> Option<T>,
) -> Option<T> {
    let value = copy_ax_attribute(element, attribute)?;
    let result = extract(value as macos_ax::AXValueRef);
    core_foundation::base::CFRelease(value);
    result
}

/// 读取 pid 应用前台窗口的 (标题, bounds)。Accessibility 未授权或无窗口时静默降级为 ("", None)。
#[cfg(target_os = "macos")]
fn ax_focused_window_info(pid: i32) -> (String, Option<WindowBounds>) {
    use core_foundation::base::CFRelease;
    use core_foundation::base::TCFType;
    use core_foundation::string::CFString;

    unsafe {
        let app_element = macos_ax::AXUIElementCreateApplication(pid);
        if app_element.is_null() {
            return (String::new(), None);
        }

        // 前台应用无响应时，同步 AX 调用默认可阻塞约 6 秒（AXSwift 记录的系统默认），
        // 会拖住 750ms 头像循环与 1500ms 截图循环。限定单次消息超时为一个头像
        // 采样周期：超时后返回 kAXErrorCannotComplete，走既有的静默降级路径。
        let _ = macos_ax::AXUIElementSetMessagingTimeout(app_element, 0.75);

        let focused_window_attribute = CFString::from_static_string(macos_ax::ATTR_FOCUSED_WINDOW);
        let window =
            match copy_ax_attribute(app_element, focused_window_attribute.as_concrete_TypeRef()) {
                Some(window) => window,
                None => {
                    CFRelease(app_element);
                    return (String::new(), None);
                }
            };

        let title_attribute = CFString::from_static_string(macos_ax::ATTR_TITLE);
        let title = copy_ax_attribute(window, title_attribute.as_concrete_TypeRef())
            .map(|value| CFString::wrap_under_create_rule(value as _).to_string());

        let position_attribute = CFString::from_static_string(macos_ax::ATTR_POSITION);
        let position = with_ax_value(window, position_attribute.as_concrete_TypeRef(), |value| {
            let mut point = macos_ax::AxPoint { x: 0.0, y: 0.0 };
            macos_ax::AXValueGetValue(
                value,
                macos_ax::AXValueType::CGPointType,
                &mut point as *mut _ as *mut core::ffi::c_void,
            )
            .then_some((point.x, point.y))
        });

        let size_attribute = CFString::from_static_string(macos_ax::ATTR_SIZE);
        let size = with_ax_value(window, size_attribute.as_concrete_TypeRef(), |value| {
            let mut size = macos_ax::AxSize {
                width: 0.0,
                height: 0.0,
            };
            macos_ax::AXValueGetValue(
                value,
                macos_ax::AXValueType::CGSizeType,
                &mut size as *mut _ as *mut core::ffi::c_void,
            )
            .then_some((size.width, size.height))
        });

        CFRelease(window);
        CFRelease(app_element);

        let bounds = match (position, size) {
            (Some((x, y)), Some((width, height))) if width > 0.0 && height > 0.0 => {
                Some(WindowBounds {
                    x: x.round() as i32,
                    y: y.round() as i32,
                    width: width.round() as u32,
                    height: height.round() as u32,
                })
            }
            _ => None,
        };

        (title.unwrap_or_default(), bounds)
    }
}

#[cfg(target_os = "macos")]
fn get_active_window_with_options(include_browser_url: bool) -> Result<ActiveWindow> {
    let Some((raw_app_name, bundle_identifier, app_path, pid)) = frontmost_running_app_identity()
    else {
        return Err(AppError::Screenshot("获取活动窗口失败".to_string()));
    };

    let (raw_window_title, ax_bounds) = ax_focused_window_info(pid);

    // 对 Electron / Helper 类通用进程做名称还原，优先使用 app path / bundle id。
    let app_name = normalize_macos_frontmost_app_name(
        &raw_app_name,
        &raw_window_title,
        bundle_identifier.as_deref(),
        app_path.as_deref(),
    );

    let is_private =
        work_review_core::privacy::is_private_browser_window_title(&app_name, &raw_window_title);
    let window_title = clean_browser_window_title(&raw_window_title, &app_name);

    let window_bounds =
        ax_bounds.or_else(|| find_frontmost_window_bounds(&raw_app_name, &raw_window_title));

    // 如果是浏览器，尝试获取 URL（使用原始标题，清理后的标题可能丢失 URL 信息；无痕窗口不抓 URL）
    let browser_url = if include_browser_url && !is_private {
        get_browser_url(&app_name, &raw_window_title)
    } else {
        None
    };

    Ok(ActiveWindow {
        app_name,
        window_title,
        browser_url,
        executable_path: app_path,
        window_bounds,
        is_minimized: false,
        is_private,
    })
}

#[cfg(target_os = "macos")]
fn find_frontmost_window_bounds(owner_name: &str, window_title: &str) -> Option<WindowBounds> {
    use core_foundation::array::{CFArrayGetCount, CFArrayGetValueAtIndex};
    use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
    use core_foundation::dictionary::CFDictionaryRef;
    use core_foundation::number::CFNumberRef;
    use core_foundation::string::CFString;
    use core_graphics::display::{
        kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
        CGWindowListCopyWindowInfo,
    };

    let owner_name = owner_name.trim();
    if owner_name.is_empty() {
        return None;
    }

    let target_owner = owner_name.to_lowercase();
    let target_title = window_title.trim();

    unsafe {
        let window_list = CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            kCGNullWindowID,
        );
        if window_list.is_null() {
            return None;
        }

        let count = CFArrayGetCount(window_list as _);
        let mut fallback_match: Option<WindowBounds> = None;

        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(window_list as _, i) as CFDictionaryRef;
            if dict.is_null() {
                continue;
            }

            let owner_key = CFString::new("kCGWindowOwnerName");
            let mut owner_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                owner_key.as_CFTypeRef() as *const _,
                &mut owner_ref,
            ) == 0
                || owner_ref.is_null()
            {
                continue;
            }

            let owner_cfstr =
                core_foundation::string::CFString::wrap_under_get_rule(owner_ref as _);
            let candidate_owner = owner_cfstr.to_string();
            if candidate_owner.trim().to_lowercase() != target_owner {
                continue;
            }

            let layer_key = CFString::new("kCGWindowLayer");
            let mut layer_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                layer_key.as_CFTypeRef() as *const _,
                &mut layer_ref,
            ) == 0
                || layer_ref.is_null()
            {
                continue;
            }

            let mut layer: i32 = 0;
            if !core_foundation::number::CFNumberGetValue(
                layer_ref as CFNumberRef,
                core_foundation::number::kCFNumberSInt32Type,
                &mut layer as *mut i32 as *mut _,
            ) || layer != 0
            {
                continue;
            }

            let bounds_key = CFString::new("kCGWindowBounds");
            let mut bounds_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                bounds_key.as_CFTypeRef() as *const _,
                &mut bounds_ref,
            ) == 0
                || bounds_ref.is_null()
            {
                continue;
            }

            let bounds_dict = bounds_ref as CFDictionaryRef;
            let x = get_cf_dict_number(bounds_dict, "X").unwrap_or(0.0) as i32;
            let y = get_cf_dict_number(bounds_dict, "Y").unwrap_or(0.0) as i32;
            let width = get_cf_dict_number(bounds_dict, "Width")
                .unwrap_or(0.0)
                .max(0.0) as u32;
            let height = get_cf_dict_number(bounds_dict, "Height")
                .unwrap_or(0.0)
                .max(0.0) as u32;
            if width == 0 || height == 0 {
                continue;
            }

            let candidate_bounds = WindowBounds {
                x,
                y,
                width,
                height,
            };

            let name_key = CFString::new("kCGWindowName");
            let mut name_ref: CFTypeRef = std::ptr::null();
            let candidate_title = if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                name_key.as_CFTypeRef() as *const _,
                &mut name_ref,
            ) != 0
                && !name_ref.is_null()
            {
                let name_cfstr =
                    core_foundation::string::CFString::wrap_under_get_rule(name_ref as _);
                name_cfstr.to_string()
            } else {
                String::new()
            };

            if !target_title.is_empty() && candidate_title.trim() == target_title {
                CFRelease(window_list as _);
                return Some(candidate_bounds);
            }

            fallback_match.get_or_insert(candidate_bounds);
        }

        CFRelease(window_list as _);
        fallback_match
    }
}

/// 规范化 Electron 应用名称
/// 对于一些基于 Electron 的应用，进程名可能是 Electron 或 xxxx Helper
/// 需要根据窗口标题或其他特征识别真实应用名
#[cfg(any(target_os = "macos", test))]
fn normalize_electron_app_name(process_name: &str, window_title: &str) -> String {
    let process_lower = process_name.to_lowercase();
    let title_lower = window_title.to_lowercase();

    let process_aliases = [
        ("work-review", "Work Review"),
        ("work_review", "Work Review"),
        ("workreview", "Work Review"),
    ];

    for (pattern, real_name) in process_aliases.iter() {
        if process_lower == *pattern {
            log::debug!("进程名归一化命中映射表");
            return real_name.to_string();
        }
    }

    // 仅对 Electron / Helper 类通用进程（进程名本身无法识别具体应用）才用窗口标题推断。
    // 否则标题里的普通关键词（如文件名 test_edge_cloud.py 含 "edge"）会覆盖明确的进程名，
    // 把 PyCharm / VS Code 等误判成浏览器（曾导致 PyCharm 活动被记录为 Microsoft Edge）。
    if !process_lower.contains("electron") && !process_lower.contains("helper") {
        return process_name.to_string();
    }

    // 优先检查窗口标题是否包含浏览器名称。
    // 这对于 Chrome 等浏览器至关重要，因为它们的 Helper 进程名是通用的，需用标题还原。
    let browser_patterns = [
        ("google chrome", "Google Chrome"),
        ("chrome", "Google Chrome"),
        ("safari", "Safari"),
        ("firefox", "Firefox"),
        ("microsoft edge", "Microsoft Edge"),
        ("edge", "Microsoft Edge"),
        ("arc", "Arc"),
        ("brave", "Brave Browser"),
        ("opera", "Opera"),
        ("vivaldi", "Vivaldi"),
        ("chromium", "Chromium"),
        ("orion", "Orion"),
        ("zen browser", "Zen Browser"),
        ("sidekick", "Sidekick"),
    ];

    for (pattern, browser_name) in browser_patterns.iter() {
        if title_lower.contains(pattern) {
            log::debug!("通用进程通过窗口标题识别为浏览器");
            return browser_name.to_string();
        }
    }

    // Electron 应用映射表：通过窗口标题关键词识别
    let electron_apps = [
        // 编辑器/IDE
        ("cursor", "Cursor"),
        ("visual studio code", "VS Code"),
        ("vscode", "VS Code"),
        ("code - ", "VS Code"), // VS Code 窗口标题常见格式
        // AI 工具
        ("antigravity", "Antigravity"),
        ("work review", "Work Review"),
        ("copilot", "GitHub Copilot"),
        ("claude", "Claude Desktop"),
        // 通讯工具
        ("slack", "Slack"),
        ("discord", "Discord"),
        ("teams", "Microsoft Teams"),
        ("telegram", "Telegram Desktop"),
        ("whatsapp", "WhatsApp"),
        // 笔记/知识管理
        ("notion", "Notion"),
        ("obsidian", "Obsidian"),
        ("logseq", "Logseq"),
        ("roam", "Roam Research"),
        ("craft", "Craft"),
        // 其他开发工具
        ("postman", "Postman"),
        ("insomnia", "Insomnia"),
        ("figma", "Figma"),
        ("1password", "1Password"),
        ("bitwarden", "Bitwarden"),
        // 其他常见应用
        ("spotify", "Spotify"),
        ("todoist", "Todoist"),
        ("linear", "Linear"),
        ("raycast", "Raycast"),
    ];

    // 遍历映射表查找匹配
    for (keyword, real_name) in electron_apps.iter() {
        if title_lower.contains(keyword) {
            log::debug!("Electron 通用进程通过窗口标题识别为已知应用");
            return real_name.to_string();
        }
    }

    // 如果窗口标题有明确的应用名格式（如 "AppName - Document"）
    // 尝试提取第一个部分作为应用名
    if let Some(first_part) = window_title.split(" - ").last() {
        let trimmed = first_part.trim();
        if !trimmed.is_empty() && trimmed.len() < 30 && !trimmed.contains('/') {
            // 检查是否像是应用名（首字母大写或全英文）
            if trimmed
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
                || trimmed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
            {
                log::debug!("Electron 通用进程已从窗口标题推断应用名");
                return trimmed.to_string();
            }
        }
    }

    // 无法识别，返回原始进程名
    log::debug!("无法识别 Electron 通用进程，回退原始进程名");
    process_name.to_string()
}

#[cfg(any(target_os = "macos", test))]
fn is_generic_frontmost_process_name(process_name: &str) -> bool {
    let normalized = process_name.trim().to_lowercase();
    normalized.contains("electron")
        || normalized == "helper"
        || normalized.ends_with(" helper")
        || normalized.contains(" helper (")
}

#[cfg(any(target_os = "macos", test))]
fn trim_macos_helper_suffix(name: &str) -> String {
    let trimmed = name.trim();
    let lower = trimmed.to_lowercase();

    if let Some(index) = lower.find(" helper (") {
        return trimmed[..index].trim().to_string();
    }
    if let Some(stripped) = trimmed.strip_suffix(" Helper") {
        return stripped.trim().to_string();
    }
    if let Some(stripped) = trimmed.strip_suffix(" helper") {
        return stripped.trim().to_string();
    }

    trimmed.to_string()
}

#[cfg(any(target_os = "macos", test))]
fn is_generic_app_display_name(name: &str) -> bool {
    let normalized = trim_macos_helper_suffix(name).trim().to_lowercase();
    normalized.is_empty()
        || normalized == "electron"
        || normalized == "helper"
        || normalized == "application"
}

#[cfg(any(target_os = "macos", test))]
fn display_name_from_macos_app_path(app_path: &str) -> Option<String> {
    let path = Path::new(app_path);
    let bundle_name = path
        .ancestors()
        .filter(|ancestor| {
            ancestor
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("app"))
                .unwrap_or(false)
        })
        .filter_map(|ancestor| ancestor.file_stem().and_then(|name| name.to_str()))
        .last()?;
    let candidate = trim_macos_helper_suffix(bundle_name);
    if is_generic_app_display_name(&candidate) {
        None
    } else {
        Some(candidate)
    }
}

#[cfg(any(target_os = "macos", test))]
fn humanize_bundle_identifier_token(token: &str) -> Option<String> {
    let trimmed = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_lowercase();
    let rendered = if lower.len() <= 3 && lower.chars().all(|ch| ch.is_ascii_alphabetic()) {
        lower.to_uppercase()
    } else {
        let mut chars = lower.chars();
        let first = chars.next()?;
        let mut value = String::new();
        value.extend(first.to_uppercase());
        value.push_str(chars.as_str());
        value
    };

    Some(rendered)
}

#[cfg(any(target_os = "macos", test))]
fn display_name_from_bundle_identifier(bundle_identifier: &str) -> Option<String> {
    let generic_segments = ["com", "cn", "net", "org", "io", "app", "desktop", "helper"];

    let segments = bundle_identifier
        .split('.')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    if segments.is_empty() {
        return None;
    }

    let start = segments
        .iter()
        .position(|segment| !generic_segments.contains(&segment.to_ascii_lowercase().as_str()))
        .unwrap_or(segments.len());
    if start >= segments.len() {
        return None;
    }

    let mut tail = segments[start..].to_vec();
    if tail.len() >= 3 {
        tail.remove(0);
    }
    while tail.len() > 1 {
        let Some(last) = tail.last() else {
            break;
        };
        let lower = last.to_ascii_lowercase();
        if matches!(lower.as_str(), "app" | "desktop" | "helper") {
            tail.pop();
        } else {
            break;
        }
    }

    let candidate = tail
        .into_iter()
        .filter_map(humanize_bundle_identifier_token)
        .collect::<Vec<_>>()
        .join(" ");
    if is_generic_app_display_name(&candidate) {
        None
    } else {
        Some(candidate)
    }
}

#[cfg(any(target_os = "macos", test))]
fn normalize_macos_frontmost_app_name(
    process_name: &str,
    window_title: &str,
    bundle_identifier: Option<&str>,
    app_path: Option<&str>,
) -> String {
    let legacy_name = normalize_electron_app_name(process_name, window_title);

    if !is_generic_frontmost_process_name(process_name) {
        return normalize_display_app_name(&legacy_name);
    }

    if let Some(candidate) = app_path
        .and_then(display_name_from_macos_app_path)
        .or_else(|| bundle_identifier.and_then(display_name_from_bundle_identifier))
    {
        let normalized = normalize_display_app_name(&candidate);
        log::debug!("macOS 通用前台进程已通过包信息归一化");
        return normalized;
    }

    normalize_display_app_name(&legacy_name)
}

/// 获取浏览器当前 URL (macOS)
/// 使用 window 1 获取最前面窗口的活动标签页 URL
#[cfg(any(target_os = "macos", test))]
fn build_running_guarded_browser_script_macos(app_name: &str, inner: &str) -> String {
    format!(
        "with timeout of 1 second\nif application \"{app_name}\" is running then\n    tell application \"{app_name}\"\n{inner}\n    end tell\nelse\n    return \"\"\nend if\nend timeout"
    )
}

#[cfg(any(target_os = "macos", test))]
fn build_chromium_active_tab_script_macos(app_name: &str) -> String {
    build_running_guarded_browser_script_macos(
        app_name,
        r#"        if (count of windows) > 0 then
            return URL of active tab of front window
        else
            return ""
        end if"#,
    )
}

#[cfg(any(target_os = "macos", test))]
fn browser_url_script_macos(app_lower: &str) -> Option<(String, &'static str)> {
    let app_trimmed = app_lower.trim();
    if app_trimmed.contains("chrome canary") {
        Some((
            build_chromium_active_tab_script_macos("Google Chrome Canary"),
            "Chrome Canary",
        ))
    } else if app_trimmed.contains("chrome beta") {
        Some((
            build_chromium_active_tab_script_macos("Google Chrome Beta"),
            "Chrome Beta",
        ))
    } else if app_trimmed.contains("chrome dev") {
        Some((
            build_chromium_active_tab_script_macos("Google Chrome Dev"),
            "Chrome Dev",
        ))
    } else if app_trimmed.contains("chrome") || app_trimmed.contains("google chrome") {
        // Chrome: 使用 front window 获取最近激活的窗口
        Some((
            build_chromium_active_tab_script_macos("Google Chrome"),
            "Chrome",
        ))
    } else if app_trimmed.contains("safari technology preview") {
        Some((
            build_running_guarded_browser_script_macos(
                "Safari Technology Preview",
                r#"        if (count of windows) > 0 then
            return URL of current tab of front window
        else
            return ""
        end if"#,
            ),
            "Safari Technology Preview",
        ))
    } else if app_trimmed.contains("safari") {
        Some((
            build_running_guarded_browser_script_macos(
                "Safari",
                r#"        if (count of windows) > 0 then
            return URL of current tab of front window
        else
            return ""
        end if"#,
            ),
            "Safari",
        ))
    } else if app_trimmed.contains("firefox") {
        // Firefox 对 AppleScript 支持有限，但仍保持未运行守卫避免意外拉起
        Some((
            build_running_guarded_browser_script_macos(
                "Firefox",
                r#"        return URL of front document"#,
            ),
            "Firefox",
        ))
    } else if app_trimmed.contains("edge beta") {
        Some((
            build_chromium_active_tab_script_macos("Microsoft Edge Beta"),
            "Edge Beta",
        ))
    } else if app_trimmed.contains("edge dev") {
        Some((
            build_chromium_active_tab_script_macos("Microsoft Edge Dev"),
            "Edge Dev",
        ))
    } else if app_trimmed.contains("edge canary") {
        Some((
            build_chromium_active_tab_script_macos("Microsoft Edge Canary"),
            "Edge Canary",
        ))
    } else if app_trimmed.contains("msedge")
        || app_trimmed.contains("microsoft edge")
        || app_trimmed == "edge"
    {
        Some((
            build_chromium_active_tab_script_macos("Microsoft Edge"),
            "Edge",
        ))
    } else if app_trimmed == "arc" {
        Some((build_chromium_active_tab_script_macos("Arc"), "Arc"))
    } else if app_trimmed.contains("brave browser beta") {
        Some((
            build_chromium_active_tab_script_macos("Brave Browser Beta"),
            "Brave Beta",
        ))
    } else if app_trimmed.contains("brave browser nightly") {
        Some((
            build_chromium_active_tab_script_macos("Brave Browser Nightly"),
            "Brave Nightly",
        ))
    } else if app_trimmed.contains("brave") {
        Some((
            build_chromium_active_tab_script_macos("Brave Browser"),
            "Brave",
        ))
    } else if app_trimmed.contains("opera gx") {
        Some((
            build_chromium_active_tab_script_macos("Opera GX"),
            "Opera GX",
        ))
    } else if app_trimmed.contains("opera") {
        Some((build_chromium_active_tab_script_macos("Opera"), "Opera"))
    } else if app_trimmed.contains("vivaldi") {
        Some((build_chromium_active_tab_script_macos("Vivaldi"), "Vivaldi"))
    } else if app_trimmed.contains("chromium") {
        Some((
            build_chromium_active_tab_script_macos("Chromium"),
            "Chromium",
        ))
    } else if app_trimmed.contains("orion") {
        Some((
            build_running_guarded_browser_script_macos(
                "Orion",
                r#"        if (count of documents) > 0 then
            return URL of front document
        else
            return ""
        end if"#,
            ),
            "Orion",
        ))
    } else if app_trimmed.contains("sidekick") {
        // Sidekick 基于 Chromium
        Some((
            build_chromium_active_tab_script_macos("Sidekick"),
            "Sidekick",
        ))
    } else if app_trimmed == "dia" {
        Some((build_chromium_active_tab_script_macos("Dia"), "Dia"))
    } else if app_trimmed == "comet" {
        Some((build_chromium_active_tab_script_macos("Comet"), "Comet"))
    } else if app_trimmed.contains("tabbit") {
        Some((build_chromium_active_tab_script_macos("Tabbit"), "Tabbit"))
    } else if app_trimmed.contains("wavebox") {
        Some((build_chromium_active_tab_script_macos("Wavebox"), "Wavebox"))
    } else if app_trimmed.contains("yandex") {
        Some((build_chromium_active_tab_script_macos("Yandex"), "Yandex"))
    } else if app_trimmed == "whale" || app_trimmed.contains("naver whale") {
        Some((build_chromium_active_tab_script_macos("Whale"), "Whale"))
    } else if app_trimmed.contains("qq browser")
        || app_trimmed.contains("qqbrowser")
        || app_trimmed.contains("qq浏览器")
    {
        Some((
            build_chromium_active_tab_script_macos("QQBrowser"),
            "QQ Browser",
        ))
    } else if app_trimmed == "quark"
        || app_trimmed.contains("quark browser")
        || app_trimmed.contains("夸克浏览器")
    {
        Some((build_chromium_active_tab_script_macos("Quark"), "Quark"))
    } else if app_trimmed == "cent" || app_trimmed == "cent browser" || app_trimmed == "centbrowser"
    {
        // Cent Browser 基于 Chromium
        Some((
            build_chromium_active_tab_script_macos("Cent Browser"),
            "Cent Browser",
        ))
    } else {
        None
    }
}

#[cfg(any(target_os = "macos", test))]
fn browser_url_system_events_process_name_macos(app_lower: &str) -> Option<&'static str> {
    if app_lower.contains("firefox") {
        Some("Firefox")
    } else if is_zen_browser_name(app_lower) {
        Some("Zen")
    } else if app_lower.contains("librewolf") {
        Some("LibreWolf")
    } else if app_lower.contains("waterfox") {
        Some("Waterfox")
    } else if app_lower.contains("floorp") {
        Some("Floorp")
    } else if app_lower.contains("duckduckgo") {
        Some("DuckDuckGo")
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrowserUrlCandidateSource {
    Value,
    Description,
    Title,
    Name,
    Unknown,
}

#[cfg(target_os = "macos")]
fn parse_browser_url_candidate_line(raw_line: &str) -> (BrowserUrlCandidateSource, &str) {
    let trimmed = raw_line.trim();

    if let Some((prefix, value)) = trimmed.split_once('\t') {
        let source = match prefix.trim() {
            "value" => BrowserUrlCandidateSource::Value,
            "description" => BrowserUrlCandidateSource::Description,
            "title" => BrowserUrlCandidateSource::Title,
            "name" => BrowserUrlCandidateSource::Name,
            _ => BrowserUrlCandidateSource::Unknown,
        };

        if source != BrowserUrlCandidateSource::Unknown {
            return (source, value.trim());
        }
    }

    (BrowserUrlCandidateSource::Unknown, trimmed)
}

#[cfg(target_os = "macos")]
fn browser_url_candidate_source_bonus(source: BrowserUrlCandidateSource) -> i32 {
    match source {
        BrowserUrlCandidateSource::Value => 80,
        BrowserUrlCandidateSource::Description => 35,
        BrowserUrlCandidateSource::Title => 10,
        BrowserUrlCandidateSource::Name => 5,
        BrowserUrlCandidateSource::Unknown => 0,
    }
}

#[cfg(target_os = "macos")]
fn http_url_rest(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    if let Some(index) = rest.find(|c| ['/', '?', '#'].contains(&c)) {
        Some(&rest[index..])
    } else {
        Some("")
    }
}

#[cfg(target_os = "macos")]
fn browser_url_ui_script_macos(process_name: &str) -> String {
    format!(
        r#"with timeout of 1 second
set output to ""
tell application "System Events"
    tell process "{process_name}"
        if (count of windows) is 0 then return ""
        set frontWin to front window
        try
            set output to my collect_url_candidates(toolbar 1 of frontWin)
        end try
        if output is not "" then return output
        return my collect_url_candidates(frontWin)
    end tell
end tell
end timeout

on collect_url_candidates(rootElem)
    with timeout of 1 second
    using terms from application "System Events"
        tell application "System Events"
            set output to ""
            set allElems to {{}}
            try
                set allElems to entire contents of rootElem
            on error
                return ""
            end try

            repeat with elem in allElems
                try
                    set roleName to (role of elem) as text
                    if roleName is "AXTextField" or roleName is "AXTextArea" or roleName is "AXComboBox" then
                        try
                            set candidateValue to (value of elem) as text
                            if candidateValue is not "" then set output to output & "value" & tab & candidateValue & linefeed
                        end try
                        try
                            set candidateValue to (description of elem) as text
                            if candidateValue is not "" then set output to output & "description" & tab & candidateValue & linefeed
                        end try
                        try
                            set candidateValue to (title of elem) as text
                            if candidateValue is not "" then set output to output & "title" & tab & candidateValue & linefeed
                        end try
                        try
                            set candidateValue to (name of elem) as text
                            if candidateValue is not "" then set output to output & "name" & tab & candidateValue & linefeed
                        end try
                    end if
                end try
            end repeat

            return output
        end tell
    end using terms from
    end timeout
end collect_url_candidates"#
    )
}

#[cfg(target_os = "macos")]
fn best_browser_url_candidate_from_output(output: &str) -> Option<String> {
    let mut best_match: Option<(i32, String)> = None;

    for raw_line in output.lines() {
        let (source, raw) = parse_browser_url_candidate_line(raw_line);
        if raw.is_empty() {
            continue;
        }

        let Some(url) = normalize_browser_url_candidate(raw) else {
            continue;
        };

        if source != BrowserUrlCandidateSource::Value && is_merged_domain(&url) {
            continue;
        }

        let mut score = 40 + browser_url_candidate_source_bonus(source);
        if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with("file://") {
            score += 40;
        }
        if raw.contains("://") {
            score += 20;
        }
        if let Some(rest) = http_url_rest(&url) {
            if !rest.is_empty() {
                score += 18;
            }
            if rest.contains('?') || rest.contains('#') {
                score += 8;
            }
        } else if raw.contains('/') || raw.contains('?') || raw.contains('#') {
            score += 10;
        }
        if url.len() > 24 {
            score += 5;
        }

        let replace = best_match
            .as_ref()
            .map(|(best_score, best_url)| {
                score > *best_score || (score == *best_score && url.len() > best_url.len())
            })
            .unwrap_or(true);

        if replace {
            best_match = Some((score, url));
        }
    }

    best_match.map(|(_, url)| url)
}

// 每轮启动 osascript 会反复向 WindowServer 注册短生命周期的应用（见 #181）。
// 在同一后台线程内执行两种 URL 脚本，避免阻塞主线程或积压失效的窗口查询。
#[cfg(target_os = "macos")]
mod macos_browser_script {
    use super::{nsstring_to_string, MAX_MONITOR_COMMAND_OUTPUT_BYTES, MONITOR_COMMAND_TIMEOUT};
    use cocoa::base::{id, nil};
    use cocoa::foundation::NSString;
    use objc::rc::{autoreleasepool, StrongPtr};
    use once_cell::sync::Lazy;
    use std::{sync::mpsc, thread, time::Instant};

    struct Request {
        source: String,
        deadline: Instant,
        reply: mpsc::Sender<Option<String>>,
    }

    static WORKER: Lazy<Option<mpsc::SyncSender<Request>>> = Lazy::new(|| {
        let (tx, rx) = mpsc::sync_channel::<Request>(1);
        thread::Builder::new()
            .name("browser-applescript".into())
            .spawn(move || {
                for request in rx {
                    if Instant::now() < request.deadline {
                        let _ = request.reply.send(execute(&request.source));
                    }
                }
            })
            .ok()?;
        Some(tx)
    });

    pub(super) fn run(source: String) -> Option<String> {
        let (reply, result) = mpsc::channel();
        let deadline = Instant::now() + MONITOR_COMMAND_TIMEOUT;
        WORKER
            .as_ref()?
            .try_send(Request {
                source,
                deadline,
                reply,
            })
            .ok()?;
        // 超时只结束本次等待，不会取消已发送的 Apple Event。独立通道隔离迟到的回复。
        result
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?
    }

    fn execute(source: &str) -> Option<String> {
        // SAFETY: alloc/init 返回的两个对象由 StrongPtr 释放。自动释放的描述符和
        // NSString 仅在本轮池内访问，跨线程只传递已拷贝的 Rust 字符串。
        autoreleasepool(|| unsafe {
            let text = StrongPtr::new(NSString::alloc(nil).init_str(source));
            let alloc: id = msg_send![class!(NSAppleScript), alloc];
            let script = StrongPtr::new(msg_send![alloc, initWithSource: *text]);
            if *script == nil {
                return None;
            }
            let reply: id = msg_send![*script, executeAndReturnError: std::ptr::null_mut::<id>()];
            if reply == nil {
                return None;
            }
            let value: id = msg_send![reply, stringValue];
            if value == nil || value.len() as u64 > MAX_MONITOR_COMMAND_OUTPUT_BYTES {
                return None;
            }
            nsstring_to_string(value)
        })
    }
}

#[cfg(target_os = "macos")]
fn get_browser_url_via_system_events(process_name: &str) -> Option<String> {
    let output = macos_browser_script::run(browser_url_ui_script_macos(process_name))?;
    best_browser_url_candidate_from_output(&output)
}

#[cfg(target_os = "macos")]
type MacosBrowserUrlCacheKey = (String, String);

#[cfg(target_os = "macos")]
type MacosBrowserUrlCacheEntry = (Instant, Option<String>);

#[cfg(target_os = "macos")]
type MacosBrowserUrlCache = HashMap<MacosBrowserUrlCacheKey, MacosBrowserUrlCacheEntry>;

#[cfg(target_os = "macos")]
static MACOS_BROWSER_URL_CACHE: Lazy<Mutex<MacosBrowserUrlCache>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[cfg(target_os = "macos")]
const MACOS_BROWSER_URL_CACHE_TTL: Duration = Duration::from_secs(3);

#[cfg(target_os = "macos")]
fn get_browser_url(app_name: &str, window_title: &str) -> Option<String> {
    if !is_browser_app(app_name) {
        return None;
    }

    let cache_key = (app_name.to_string(), window_title.to_string());
    if let Ok(cache) = MACOS_BROWSER_URL_CACHE.lock() {
        if let Some((cached_at, cached_url)) = cache.get(&cache_key) {
            if cached_at.elapsed() < MACOS_BROWSER_URL_CACHE_TTL {
                return cached_url.clone();
            }
        }
    }

    let resolved = get_browser_url_uncached_macos(app_name, window_title);

    if let Ok(mut cache) = MACOS_BROWSER_URL_CACHE.lock() {
        if cache.len() >= 32 {
            cache.retain(|_, (cached_at, _)| cached_at.elapsed() < MACOS_BROWSER_URL_CACHE_TTL);
        }
        cache.insert(cache_key, (Instant::now(), resolved.clone()));
    }

    resolved
}

#[cfg(target_os = "macos")]
fn get_browser_url_uncached_macos(app_name: &str, window_title: &str) -> Option<String> {
    if !is_browser_app(app_name) {
        return None;
    }

    let app_lower = app_name.to_lowercase();

    if matches_firefox_family_browser(&app_lower) {
        if let Some(url) = firefox_family_session_store_url(app_name, window_title) {
            return Some(url);
        }
    }

    if let Some(process_name) = browser_url_system_events_process_name_macos(&app_lower) {
        if let Some(url) = get_browser_url_via_system_events(process_name) {
            return Some(url);
        }
        log::debug!("未从辅助功能树中提取到浏览器 URL，尝试窗口标题兜底");
        return infer_browser_page_hint(window_title);
    }

    let Some((script, _)) = browser_url_script_macos(&app_lower) else {
        log::debug!("当前浏览器未配置 AppleScript，尝试窗口标题兜底");
        return infer_browser_page_hint(window_title);
    };

    macos_browser_script::run(script)
        .and_then(|raw| normalize_browser_url_candidate(raw.trim()))
        .filter(|u| {
            u.starts_with("http://") || u.starts_with("https://") || u.starts_with("file://")
        })
        .or_else(|| infer_browser_page_hint(window_title))
}

#[cfg(any(target_os = "linux", test))]
fn get_browser_url_linux(app_name: &str, window_title: &str) -> Option<String> {
    if !is_browser_app(app_name) {
        return None;
    }

    let app_lower = app_name.to_lowercase();

    if matches_firefox_family_browser(&app_lower) {
        if let Some(url) = firefox_family_session_store_url(app_name, window_title) {
            return Some(url);
        }
    }

    infer_browser_page_hint(window_title)
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn matches_firefox_family_browser(app_lower: &str) -> bool {
    app_lower.contains("firefox")
        || is_zen_browser_name(app_lower)
        || app_lower.contains("librewolf")
        || app_lower.contains("waterfox")
        || app_lower.contains("floorp")
}

#[cfg(target_os = "macos")]
pub fn resolve_browser_url_for_window(app_name: &str, window_title: &str) -> Option<String> {
    get_browser_url(app_name, window_title)
}

#[cfg(target_os = "linux")]
pub fn resolve_browser_url_for_window(app_name: &str, window_title: &str) -> Option<String> {
    resolve_browser_url_for_window_linux(app_name, window_title)
}

#[cfg(any(target_os = "linux", test))]
fn resolve_browser_url_for_window_linux(app_name: &str, window_title: &str) -> Option<String> {
    get_browser_url_linux(app_name, window_title)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn resolve_browser_url_for_window(app_name: &str, window_title: &str) -> Option<String> {
    if !is_browser_app(app_name) {
        return None;
    }
    // 获取前台窗口 hwnd 并尝试读取浏览器 URL
    let hwnd = unsafe { winapi::um::winuser::GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    get_browser_url_windows(app_name, window_title, hwnd as isize)
}

/// 获取当前活动窗口信息 (Linux X11，使用 xdotool + xprop)
#[cfg(target_os = "linux")]
pub fn get_active_window() -> Result<ActiveWindow> {
    match current_linux_desktop_session() {
        LinuxDesktopSession::X11 => get_active_window_linux_x11(),
        LinuxDesktopSession::Wayland => {
            get_active_window_linux_wayland(current_linux_desktop_environment())
        }
        LinuxDesktopSession::Unknown => Err(AppError::Unknown(
            "无法识别当前 Linux 会话类型，活动窗口追踪不可用".to_string(),
        )),
    }
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_wayland(
    desktop_environment: LinuxDesktopEnvironment,
) -> Result<ActiveWindow> {
    let mut errors = Vec::new();

    let providers: &[fn() -> Result<ActiveWindow>] = match desktop_environment {
        LinuxDesktopEnvironment::Gnome => &[
            get_active_window_linux_wayland_gnome,
            get_active_window_linux_wayland_sway,
            get_active_window_linux_wayland_hyprland,
            get_active_window_linux_wayland_kde,
        ],
        LinuxDesktopEnvironment::Kde => &[
            get_active_window_linux_wayland_kde,
            get_active_window_linux_wayland_gnome,
            get_active_window_linux_wayland_sway,
            get_active_window_linux_wayland_hyprland,
        ],
        LinuxDesktopEnvironment::Sway => &[
            get_active_window_linux_wayland_sway,
            get_active_window_linux_wayland_hyprland,
            get_active_window_linux_wayland_gnome,
            get_active_window_linux_wayland_kde,
        ],
        LinuxDesktopEnvironment::Hyprland => &[
            get_active_window_linux_wayland_hyprland,
            get_active_window_linux_wayland_sway,
            get_active_window_linux_wayland_gnome,
            get_active_window_linux_wayland_kde,
        ],
        LinuxDesktopEnvironment::Unknown => &[
            get_active_window_linux_wayland_hyprland,
            get_active_window_linux_wayland_sway,
            get_active_window_linux_wayland_gnome,
            get_active_window_linux_wayland_kde,
        ],
    };

    for provider in providers {
        match provider() {
            Ok(window) => return Ok(window),
            Err(error) => errors.push(error.to_string()),
        }
    }

    Err(AppError::Unknown(format!(
        "Wayland 活动窗口追踪失败，已尝试 {} provider: {}",
        desktop_environment.as_str(),
        errors.join(" | ")
    )))
}

#[cfg(target_os = "linux")]
pub fn current_linux_active_window_provider(
    session: LinuxDesktopSession,
    desktop_environment: LinuxDesktopEnvironment,
) -> Option<&'static str> {
    type ProviderAvailabilityProbe = (&'static str, fn() -> bool);

    let providers: &[ProviderAvailabilityProbe] = match session {
        LinuxDesktopSession::X11 => &[("xdotool", is_x11_active_window_provider_available)],
        LinuxDesktopSession::Wayland => match desktop_environment {
            LinuxDesktopEnvironment::Gnome => &[
                (
                    "focused-window-dbus",
                    is_gnome_wayland_active_window_provider_available,
                ),
                ("swaymsg", is_sway_active_window_provider_available),
                ("hyprctl", is_hyprland_active_window_provider_available),
                ("kdotool", is_kde_wayland_active_window_provider_available),
            ],
            LinuxDesktopEnvironment::Kde => &[
                ("kdotool", is_kde_wayland_active_window_provider_available),
                (
                    "focused-window-dbus",
                    is_gnome_wayland_active_window_provider_available,
                ),
                ("swaymsg", is_sway_active_window_provider_available),
                ("hyprctl", is_hyprland_active_window_provider_available),
            ],
            LinuxDesktopEnvironment::Sway => &[
                ("swaymsg", is_sway_active_window_provider_available),
                ("hyprctl", is_hyprland_active_window_provider_available),
                (
                    "focused-window-dbus",
                    is_gnome_wayland_active_window_provider_available,
                ),
                ("kdotool", is_kde_wayland_active_window_provider_available),
            ],
            LinuxDesktopEnvironment::Hyprland => &[
                ("hyprctl", is_hyprland_active_window_provider_available),
                ("swaymsg", is_sway_active_window_provider_available),
                (
                    "focused-window-dbus",
                    is_gnome_wayland_active_window_provider_available,
                ),
                ("kdotool", is_kde_wayland_active_window_provider_available),
            ],
            LinuxDesktopEnvironment::Unknown => &[
                ("hyprctl", is_hyprland_active_window_provider_available),
                ("swaymsg", is_sway_active_window_provider_available),
                (
                    "focused-window-dbus",
                    is_gnome_wayland_active_window_provider_available,
                ),
                ("kdotool", is_kde_wayland_active_window_provider_available),
            ],
        },
        LinuxDesktopSession::Unknown => &[],
    };

    providers
        .iter()
        .find_map(|(name, probe)| probe().then_some(*name))
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn build_linux_x11_active_window(
    raw_app_name: String,
    raw_window_title: String,
    executable_path: Option<String>,
    window_bounds: Option<WindowBounds>,
) -> ActiveWindow {
    let app_name = normalize_display_app_name(&raw_app_name);
    let is_private =
        work_review_core::privacy::is_private_browser_window_title(&app_name, &raw_window_title);
    let browser_url = if is_private {
        None
    } else {
        resolve_browser_url_for_window_linux(&app_name, &raw_window_title)
    };
    let window_title = clean_browser_window_title(&raw_window_title, &app_name);

    ActiveWindow {
        app_name,
        window_title,
        browser_url,
        executable_path,
        window_bounds,
        is_minimized: false,
        is_private,
    }
}

/// Linux X11 原生协议直连读取活动窗口信息，零子进程派生；失败时回退 xdotool。
#[cfg(target_os = "linux")]
fn get_active_window_linux_x11_native() -> Result<ActiveWindow> {
    use std::ffi::CString;
    use std::os::raw::{c_int, c_long, c_uchar, c_ulong, c_void};
    use x11::xlib;

    const C_LONG_SIZE: usize = std::mem::size_of::<c_long>();

    unsafe {
        let display = xlib::XOpenDisplay(std::ptr::null());
        if display.is_null() {
            return Err(AppError::Unknown("无法连接 X11 Display".to_string()));
        }

        struct XDisplayGuard(*mut xlib::Display);
        impl Drop for XDisplayGuard {
            fn drop(&mut self) {
                unsafe {
                    xlib::XCloseDisplay(self.0);
                }
            }
        }
        let _guard = XDisplayGuard(display);

        let root = xlib::XDefaultRootWindow(display);
        let intern = |name: &str| -> xlib::Atom {
            let c_name = CString::new(name).expect("X11 atom name has no NUL");
            xlib::XInternAtom(display, c_name.as_ptr(), xlib::False)
        };

        let atom_active = intern("_NET_ACTIVE_WINDOW");
        let atom_utf8 = intern("UTF8_STRING");
        let atom_net_wm_name = intern("_NET_WM_NAME");
        let atom_net_wm_pid = intern("_NET_WM_PID");
        let atom_wm_class = intern("WM_CLASS");

        let read_window_prop = |win: xlib::Window,
                                prop: xlib::Atom,
                                req_type: xlib::Atom,
                                max_longs: c_long|
         -> Option<(xlib::Atom, c_int, Vec<u8>)> {
            let mut actual_type: xlib::Atom = 0;
            let mut actual_format: c_int = 0;
            let mut nitems: c_ulong = 0;
            let mut bytes_after: c_ulong = 0;
            let mut data: *mut c_uchar = std::ptr::null_mut();
            let status = xlib::XGetWindowProperty(
                display,
                win,
                prop,
                0,
                max_longs,
                xlib::False,
                req_type,
                &mut actual_type,
                &mut actual_format,
                &mut nitems,
                &mut bytes_after,
                &mut data,
            );
            if status != c_int::from(xlib::Success) || data.is_null() || nitems == 0 {
                if !data.is_null() {
                    xlib::XFree(data as *mut c_void);
                }
                return None;
            }
            let byte_len = match actual_format {
                8 => nitems as usize,
                16 => (nitems as usize) * 2,
                32 => (nitems as usize) * C_LONG_SIZE,
                _ => 0,
            };
            let bytes = std::slice::from_raw_parts(data, byte_len).to_vec();
            xlib::XFree(data as *mut c_void);
            Some((actual_type, actual_format, bytes))
        };

        let (_, fmt, bytes) = read_window_prop(root, atom_active, xlib::XA_WINDOW, 1)
            .ok_or_else(|| AppError::Unknown("X11 _NET_ACTIVE_WINDOW 不可用".to_string()))?;
        if fmt != 32 || bytes.len() < C_LONG_SIZE {
            return Err(AppError::Unknown("X11 活动窗口 ID 格式异常".to_string()));
        }
        let mut raw_long = [0u8; C_LONG_SIZE];
        raw_long.copy_from_slice(&bytes[..C_LONG_SIZE]);
        let active_win = c_long::from_ne_bytes(raw_long) as xlib::Window;
        if active_win == 0 {
            return Err(AppError::Unknown("没有活动窗口".to_string()));
        }

        // 窗口标题：优先 _NET_WM_NAME (UTF-8)，回退 WM_NAME
        let window_title = read_window_prop(active_win, atom_net_wm_name, atom_utf8, 1024)
            .or_else(|| {
                read_window_prop(
                    active_win,
                    xlib::XA_WM_NAME,
                    xlib::AnyPropertyType as xlib::Atom,
                    1024,
                )
            })
            .map(|(_, _, b)| {
                let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                String::from_utf8_lossy(&b[..end]).trim().to_string()
            })
            .unwrap_or_default();

        // PID：读 _NET_WM_PID
        let pid = read_window_prop(active_win, atom_net_wm_pid, xlib::XA_CARDINAL, 1).and_then(
            |(_, pid_fmt, pid_bytes)| {
                if pid_fmt == 32 && pid_bytes.len() >= C_LONG_SIZE {
                    let mut buf = [0u8; C_LONG_SIZE];
                    buf.copy_from_slice(&pid_bytes[..C_LONG_SIZE]);
                    let val = c_long::from_ne_bytes(buf);
                    u32::try_from(val).ok().filter(|&p| p > 0)
                } else {
                    None
                }
            },
        );

        let (app_name, executable_path) = if let Some(pid) = pid {
            let exe_path = std::fs::read_link(format!("/proc/{pid}/exe"))
                .ok()
                .map(|p| p.to_string_lossy().to_string());
            let comm = std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let name = if !comm.is_empty() {
                comm
            } else if let Some(ref ep) = exe_path {
                std::path::Path::new(ep)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".to_string())
            } else {
                "Unknown".to_string()
            };
            (name, exe_path)
        } else {
            let class_name = read_window_prop(active_win, atom_wm_class, xlib::XA_STRING, 256)
                .and_then(|(_, _, b)| {
                    let parts: Vec<&str> = b
                        .split(|&byte| byte == 0)
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| std::str::from_utf8(s).ok())
                        .collect();
                    parts
                        .get(1)
                        .or_else(|| parts.first())
                        .copied()
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Unknown".to_string());
            (class_name, None)
        };

        let mut attrs: xlib::XWindowAttributes = std::mem::zeroed();
        let window_bounds = if xlib::XGetWindowAttributes(display, active_win, &mut attrs) != 0
            && attrs.width > 0
            && attrs.height > 0
        {
            let mut abs_x: c_int = 0;
            let mut abs_y: c_int = 0;
            let mut child: xlib::Window = 0;
            if xlib::XTranslateCoordinates(
                display, active_win, root, 0, 0, &mut abs_x, &mut abs_y, &mut child,
            ) != 0
            {
                Some(WindowBounds {
                    x: abs_x,
                    y: abs_y,
                    width: attrs.width as u32,
                    height: attrs.height as u32,
                })
            } else {
                None
            }
        } else {
            None
        };

        Ok(build_linux_x11_active_window(
            app_name,
            window_title,
            executable_path,
            window_bounds,
        ))
    }
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_x11() -> Result<ActiveWindow> {
    if let Ok(window) = get_active_window_linux_x11_native() {
        return Ok(window);
    }

    // 原生 X11 不可用时回退 xdotool
    let wid_output = run_monitor_command_with_timeout(
        Command::new("xdotool").arg("getactivewindow"),
        "xdotool getactivewindow",
    )?;

    let wid_str = String::from_utf8_lossy(&wid_output.stdout)
        .trim()
        .to_string();
    if wid_str.is_empty() {
        return Err(AppError::Unknown("没有活动窗口".to_string()));
    }

    // 获取窗口标题
    let title_output = run_monitor_command_with_timeout(
        Command::new("xdotool").args(["getwindowname", &wid_str]),
        "xdotool getwindowname",
    )?;
    let window_title = String::from_utf8_lossy(&title_output.stdout)
        .trim()
        .to_string();

    // 获取窗口 PID
    let pid_output = run_monitor_command_with_timeout(
        Command::new("xdotool").args(["getwindowpid", &wid_str]),
        "xdotool getwindowpid",
    )?;
    let pid_str = String::from_utf8_lossy(&pid_output.stdout)
        .trim()
        .to_string();

    // 通过 PID 获取进程名和可执行路径
    let (app_name, executable_path) = if let Ok(pid) = pid_str.parse::<u32>() {
        let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
            .ok()
            .map(|p| p.to_string_lossy().to_string());

        let comm = std::fs::read_to_string(format!("/proc/{}/comm", pid))
            .unwrap_or_default()
            .trim()
            .to_string();

        let name = if !comm.is_empty() {
            comm
        } else if let Some(ref ep) = exe_path {
            std::path::Path::new(ep)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| "Unknown".to_string())
        } else {
            "Unknown".to_string()
        };

        (name, exe_path)
    } else {
        // PID 解析失败，尝试从 xprop 获取 WM_CLASS
        let class_output = run_monitor_command_with_timeout(
            Command::new("xprop").args(["-id", &wid_str, "WM_CLASS"]),
            "xprop WM_CLASS",
        );
        let app_name = if let Ok(output) = class_output {
            let stdout = String::from_utf8_lossy(&output.stdout);
            // WM_CLASS 格式: WM_CLASS(STRING) = "instance", "class"
            // 取第二个值（class name）作为应用名
            parse_wm_class(&stdout).unwrap_or_else(|| "Unknown".to_string())
        } else {
            "Unknown".to_string()
        };
        (app_name, None)
    };

    let geometry_output = run_monitor_command_with_timeout(
        Command::new("xdotool").args(["getwindowgeometry", "--shell", &wid_str]),
        "xdotool getwindowgeometry --shell",
    )
    .ok();
    let window_bounds = geometry_output.as_ref().and_then(|output| {
        parse_xdotool_geometry_shell_output(&String::from_utf8_lossy(&output.stdout))
    });

    Ok(build_linux_x11_active_window(
        app_name,
        window_title,
        executable_path,
        window_bounds,
    ))
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_wayland_gnome() -> Result<ActiveWindow> {
    let output = run_gnome_focused_window_dbus_call()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Unknown(format!(
            "GNOME Wayland 活动窗口 provider 调用失败，请确认已安装 Focused Window D-Bus 扩展: {}",
            stderr.trim()
        )));
    }

    parse_gnome_focused_window_dbus_output(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_wayland_kde() -> Result<ActiveWindow> {
    let window_id_output = run_monitor_command_with_timeout(
        Command::new("kdotool").arg("getactivewindow"),
        "kdotool getactivewindow",
    )?;
    let window_id = String::from_utf8_lossy(&window_id_output.stdout)
        .trim()
        .to_string();
    if window_id.is_empty() {
        return Err(AppError::Unknown(
            "KDE provider 未返回活动窗口 ID".to_string(),
        ));
    }

    let title_output = run_monitor_command_with_timeout(
        Command::new("kdotool").args(["getwindowname", &window_id]),
        "kdotool getwindowname",
    )?;
    let class_output = run_monitor_command_with_timeout(
        Command::new("kdotool").args(["getwindowclassname", &window_id]),
        "kdotool getwindowclassname",
    )?;
    let pid_output = run_monitor_command_with_timeout(
        Command::new("kdotool").args(["getwindowpid", &window_id]),
        "kdotool getwindowpid",
    )
    .ok();
    let geometry_output = run_monitor_command_with_timeout(
        Command::new("kdotool").args(["getwindowgeometry", &window_id]),
        "kdotool getwindowgeometry",
    )
    .ok();

    build_linux_wayland_active_window(
        String::from_utf8_lossy(&title_output.stdout).trim(),
        String::from_utf8_lossy(&class_output.stdout).trim(),
        pid_output.as_ref().and_then(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .parse::<u32>()
                .ok()
        }),
        geometry_output.as_ref().and_then(|output| {
            parse_kdotool_geometry_output(&String::from_utf8_lossy(&output.stdout))
        }),
    )
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_wayland_sway() -> Result<ActiveWindow> {
    let output = run_monitor_command_with_timeout(
        Command::new("swaymsg").args(["-t", "get_tree", "-r"]),
        "swaymsg -t get_tree",
    )?;
    let tree: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| AppError::Unknown(format!("解析 sway tree 失败: {e}")))?;
    let focused = find_focused_sway_node(&tree)
        .ok_or_else(|| AppError::Unknown("Sway provider 未找到 focused 节点".to_string()))?;

    let title = focused
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let app_name = focused
        .get("app_id")
        .and_then(|v| v.as_str())
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            focused
                .get("window_properties")
                .and_then(|v| v.get("class"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or_default()
        .trim()
        .to_string();
    let pid = focused
        .get("pid")
        .and_then(|v| v.as_u64())
        .and_then(|value| u32::try_from(value).ok());
    let rect = focused
        .get("rect")
        .and_then(parse_sway_rect_to_window_bounds);

    build_linux_wayland_active_window(&title, &app_name, pid, rect)
}

#[cfg(target_os = "linux")]
fn get_active_window_linux_wayland_hyprland() -> Result<ActiveWindow> {
    let output = run_monitor_command_with_timeout(
        Command::new("hyprctl").args(["activewindow", "-j"]),
        "hyprctl activewindow -j",
    )?;
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| AppError::Unknown(format!("解析 hyprctl activewindow 失败: {e}")))?;

    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let app_name = value
        .get("class")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let pid = value
        .get("pid")
        .and_then(|v| v.as_i64())
        .filter(|pid| *pid > 0)
        .and_then(|pid| u32::try_from(pid).ok());
    let rect = parse_hyprland_window_bounds(&value);

    build_linux_wayland_active_window(&title, &app_name, pid, rect)
}

#[cfg(target_os = "linux")]
fn run_gnome_focused_window_dbus_call() -> Result<Output> {
    run_monitor_command_with_timeout(
        Command::new("gdbus").args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell",
            "--object-path",
            "/org/gnome/shell/extensions/FocusedWindow",
            "--method",
            "org.gnome.shell.extensions.FocusedWindow.Get",
        ]),
        "gdbus FocusedWindow.Get",
    )
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn build_linux_wayland_active_window(
    window_title: &str,
    raw_app_name: &str,
    pid: Option<u32>,
    window_bounds: Option<WindowBounds>,
) -> Result<ActiveWindow> {
    let trimmed_title = window_title.trim();
    let trimmed_app_name = raw_app_name.trim();

    if trimmed_title.is_empty() || trimmed_app_name.is_empty() {
        return Err(AppError::Unknown(
            "Wayland provider 返回的窗口标题或应用名为空".to_string(),
        ));
    }

    let app_name = normalize_display_app_name(trimmed_app_name);
    let executable_path = pid.and_then(read_executable_path_from_pid);
    let is_private =
        work_review_core::privacy::is_private_browser_window_title(&app_name, trimmed_title);
    let browser_url = if is_private {
        None
    } else {
        resolve_browser_url_for_window_linux(&app_name, trimmed_title)
    };
    let cleaned_title = clean_browser_window_title(trimmed_title, &app_name);

    Ok(ActiveWindow {
        app_name,
        window_title: cleaned_title,
        browser_url,
        executable_path,
        window_bounds,
        is_minimized: false,
        is_private,
    })
}

#[cfg(target_os = "linux")]
pub fn is_gnome_wayland_active_window_provider_available() -> bool {
    run_gnome_focused_window_dbus_call()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| {
            let stdout = String::from_utf8_lossy(&output.stdout);
            stdout.contains('{') && stdout.contains('}')
        })
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_x11_active_window_provider_available() -> bool {
    run_monitor_command_with_timeout(
        Command::new("xdotool").arg("getactivewindow"),
        "xdotool getactivewindow",
    )
    .map(|output| output.status.success())
    .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_kde_wayland_active_window_provider_available() -> bool {
    run_monitor_command_with_timeout(
        Command::new("kdotool").arg("getactivewindow"),
        "kdotool getactivewindow",
    )
    .map(|output| output.status.success())
    .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_sway_active_window_provider_available() -> bool {
    run_monitor_command_with_timeout(
        Command::new("swaymsg").args(["-t", "get_tree", "-r"]),
        "swaymsg -t get_tree",
    )
    .map(|output| output.status.success())
    .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_hyprland_active_window_provider_available() -> bool {
    run_monitor_command_with_timeout(
        Command::new("hyprctl").args(["activewindow", "-j"]),
        "hyprctl activewindow -j",
    )
    .map(|output| output.status.success())
    .unwrap_or(false)
}

#[cfg(any(target_os = "linux", test))]
fn parse_gnome_focused_window_dbus_output(output: &str) -> Result<ActiveWindow> {
    let json_start = output
        .find('{')
        .ok_or_else(|| AppError::Unknown("GNOME Wayland provider 未返回窗口 JSON".to_string()))?;
    let json_end = output
        .rfind('}')
        .ok_or_else(|| AppError::Unknown("GNOME Wayland provider 返回内容不完整".to_string()))?;

    let payload = &output[json_start..=json_end];
    let value: Value = serde_json::from_str(payload)
        .map_err(|e| AppError::Unknown(format!("解析 GNOME Wayland 窗口 JSON 失败: {e}")))?;

    let window_title = value
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .ok_or_else(|| AppError::Unknown("GNOME Wayland provider 未返回窗口标题".to_string()))?
        .to_string();

    let raw_app_name = value
        .get("wm_class")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|app| !app.is_empty())
        .or_else(|| {
            value
                .get("wm_class_instance")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|app| !app.is_empty())
        })
        .ok_or_else(|| AppError::Unknown("GNOME Wayland provider 未返回应用名".to_string()))?;
    let window_bounds = parse_window_bounds_from_json(&value);
    let executable_path = value
        .get("pid")
        .and_then(|v| v.as_i64())
        .filter(|pid| *pid > 0)
        .and_then(|pid| read_executable_path_from_pid(pid as u32));

    let app_name = normalize_display_app_name(raw_app_name);
    let is_private =
        work_review_core::privacy::is_private_browser_window_title(&app_name, &window_title);
    let browser_url = if is_private {
        None
    } else {
        resolve_browser_url_for_window_linux(&app_name, &window_title)
    };
    let cleaned_title = clean_browser_window_title(&window_title, &app_name);

    Ok(ActiveWindow {
        app_name,
        window_title: cleaned_title,
        browser_url,
        executable_path,
        window_bounds,
        is_minimized: false,
        is_private,
    })
}

#[cfg(any(target_os = "linux", test))]
fn parse_window_bounds_from_json(value: &Value) -> Option<WindowBounds> {
    let x = value.get("x")?.as_i64()?;
    let y = value.get("y")?.as_i64()?;
    let width = value.get("width")?.as_u64()?;
    let height = value.get("height")?.as_u64()?;
    if width == 0 || height == 0 {
        return None;
    }

    Some(WindowBounds {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
    })
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_sway_rect_to_window_bounds(value: &Value) -> Option<WindowBounds> {
    Some(WindowBounds {
        x: i32::try_from(value.get("x")?.as_i64()?).ok()?,
        y: i32::try_from(value.get("y")?.as_i64()?).ok()?,
        width: u32::try_from(value.get("width")?.as_u64()?).ok()?,
        height: u32::try_from(value.get("height")?.as_u64()?).ok()?,
    })
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn find_focused_sway_node(value: &Value) -> Option<&Value> {
    if value
        .get("focused")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        && (value.get("pid").is_some() || value.get("app_id").is_some())
    {
        return Some(value);
    }

    for key in ["nodes", "floating_nodes"] {
        if let Some(nodes) = value.get(key).and_then(|v| v.as_array()) {
            for node in nodes {
                if let Some(found) = find_focused_sway_node(node) {
                    return Some(found);
                }
            }
        }
    }

    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_kdotool_geometry_output(output: &str) -> Option<WindowBounds> {
    static POSITION_REGEX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static GEOMETRY_REGEX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let position_regex = POSITION_REGEX.get_or_init(|| {
        Regex::new(r"Position:\s*(-?\d+),\s*(-?\d+)").expect("kdotool 位置 regex 应可编译")
    });
    let geometry_regex = GEOMETRY_REGEX.get_or_init(|| {
        Regex::new(r"Geometry:\s*(\d+)x(\d+)").expect("kdotool 尺寸 regex 应可编译")
    });

    let position = position_regex.captures(output)?;
    let geometry = geometry_regex.captures(output)?;

    Some(WindowBounds {
        x: position.get(1)?.as_str().parse::<i32>().ok()?,
        y: position.get(2)?.as_str().parse::<i32>().ok()?,
        width: geometry.get(1)?.as_str().parse::<u32>().ok()?,
        height: geometry.get(2)?.as_str().parse::<u32>().ok()?,
    })
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_hyprland_window_bounds(value: &Value) -> Option<WindowBounds> {
    let at = value.get("at")?.as_array()?;
    let size = value.get("size")?.as_array()?;

    Some(WindowBounds {
        x: i32::try_from(at.first()?.as_i64()?).ok()?,
        y: i32::try_from(at.get(1)?.as_i64()?).ok()?,
        width: u32::try_from(size.first()?.as_u64()?).ok()?,
        height: u32::try_from(size.get(1)?.as_u64()?).ok()?,
    })
}

#[cfg(target_os = "linux")]
fn read_executable_path_from_pid(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|path| path.to_string_lossy().to_string())
}

#[cfg(all(test, not(target_os = "linux")))]
fn read_executable_path_from_pid(_pid: u32) -> Option<String> {
    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_xdotool_geometry_shell_output(output: &str) -> Option<WindowBounds> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;

    for line in output.lines() {
        let (key, value) = line.split_once('=')?;
        match key.trim() {
            "X" => x = value.trim().parse::<i32>().ok(),
            "Y" => y = value.trim().parse::<i32>().ok(),
            "WIDTH" => width = value.trim().parse::<u32>().ok(),
            "HEIGHT" => height = value.trim().parse::<u32>().ok(),
            _ => {}
        }
    }

    let width = width?;
    let height = height?;
    if width == 0 || height == 0 {
        return None;
    }

    Some(WindowBounds {
        x: x?,
        y: y?,
        width,
        height,
    })
}

/// 从 WM_CLASS 属性解析应用名称
#[cfg(target_os = "linux")]
fn parse_wm_class(xprop_output: &str) -> Option<String> {
    // 格式: WM_CLASS(STRING) = "instance", "class"
    let parts: Vec<&str> = xprop_output.split('"').collect();
    if parts.len() >= 4 {
        // 取 class name（第二个引号值）
        Some(parts[3].to_string())
    } else if parts.len() >= 2 {
        Some(parts[1].to_string())
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
pub fn get_active_window_fast() -> Result<ActiveWindow> {
    // Linux 没有单独的原生 fast provider；复用完整 provider，并由桌宠低频采样、
    // 录制循环复用 state.cached_active_window，避免重复启动窗口查询命令。
    get_active_window()
}

/// 其他平台的后备实现
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn get_active_window() -> Result<ActiveWindow> {
    get_active_window_fast()
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub fn get_active_window_fast() -> Result<ActiveWindow> {
    Ok(ActiveWindow {
        app_name: "Unknown".to_string(),
        window_title: "Unknown".to_string(),
        browser_url: None,
        executable_path: None,
        window_bounds: None,
        is_minimized: false,
        is_private: false,
    })
}

/// 判断窗口所有者 PID 是否属于当前 Work Review 进程。
#[cfg(any(target_os = "macos", test))]
fn is_current_process_owner(owner_pid: Option<f64>, current_process_id: u32) -> bool {
    owner_pid == Some(f64::from(current_process_id))
}

/// 获取浮动/overlay 窗口（如 PiP 画中画小窗）
/// 通过 CGWindowListCopyWindowInfo 枚举屏幕上所有窗口，
/// 过滤出 layer > 0 的浮动窗口（排除当前前台应用和系统进程）
#[cfg(target_os = "macos")]
pub fn get_overlay_windows(frontmost_app: &str) -> Vec<ActiveWindow> {
    use core_foundation::array::{CFArrayGetCount, CFArrayGetValueAtIndex};
    use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
    use core_foundation::dictionary::CFDictionaryRef;
    use core_foundation::number::CFNumberRef;
    use core_foundation::string::CFString;
    use core_graphics::display::{
        kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
        CGWindowListCopyWindowInfo,
    };

    // 系统进程排除列表（覆盖英文和中文 macOS 系统下的进程名）
    const SYSTEM_PROCESSES: &[&str] = &[
        "Window Server",
        "Dock",
        "程序坞",
        "SystemUIServer",
        "Control Center",
        "控制中心",
        "Spotlight",
        "聚焦",
        "NotificationCenter",
        "通知中心",
        "Finder",
        "访达",
        "TextInputMenuAgent",
        "Wallpaper",
        "WindowManager",
        "AirPlayUIAgent",
        "Siri",
        "loginwindow",
        "ControlStrip",
        "CoreServicesUIAgent",
        "ScreenSaverEngine",
        "universalAccessAuthWarn",
    ];

    // 已知会产生无用浮动工具栏/面板的应用
    // 这些应用的浮动窗口（非前台时）几乎一定是悬浮工具栏，不应计为独立使用时长
    const TOOLBAR_APPS: &[&str] = &[
        "WPS Office",
        "wpsoffice",
        "WPS",
        "Microsoft Word",
        "Microsoft Excel",
        "Microsoft PowerPoint",
    ];

    let mut results: Vec<ActiveWindow> = Vec::new();
    let current_process_id = std::process::id();

    unsafe {
        let window_list = CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            kCGNullWindowID,
        );
        if window_list.is_null() {
            return results;
        }

        let count = CFArrayGetCount(window_list as _);

        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(window_list as _, i) as CFDictionaryRef;
            if dict.is_null() {
                continue;
            }

            // 读取 kCGWindowLayer
            let layer_key = CFString::new("kCGWindowLayer");
            let mut layer_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                layer_key.as_CFTypeRef() as *const _,
                &mut layer_ref,
            ) == 0
                || layer_ref.is_null()
            {
                continue;
            }
            let mut layer: i32 = 0;
            if !core_foundation::number::CFNumberGetValue(
                layer_ref as CFNumberRef,
                core_foundation::number::kCFNumberSInt32Type,
                &mut layer as *mut i32 as *mut _,
            ) {
                continue;
            }

            // 只取浮动窗口 (layer > 0)
            if layer <= 0 {
                continue;
            }

            // 读取 kCGWindowOwnerName
            let owner_key = CFString::new("kCGWindowOwnerName");
            let mut owner_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                owner_key.as_CFTypeRef() as *const _,
                &mut owner_ref,
            ) == 0
                || owner_ref.is_null()
            {
                continue;
            }
            let owner_cfstr =
                core_foundation::string::CFString::wrap_under_get_rule(owner_ref as _);
            let owner_name = owner_cfstr.to_string();

            // 排除当前前台应用（避免重复计时）
            if owner_name == frontmost_app {
                continue;
            }

            // 桌宠、通知气泡等当前进程的置顶窗口不代表用户正在使用 Work Review，
            // 使用窗口所有者 PID 精确排除，避免应用名称变化或同名程序造成误判。
            let owner_pid = get_cf_dict_number(dict, "kCGWindowOwnerPID");
            if is_current_process_owner(owner_pid, current_process_id) {
                log::debug!(
                    "🪟 排除 Work Review 自身浮动窗口 (pid={current_process_id}, layer={layer})"
                );
                continue;
            }

            // 排除系统进程（使用包含匹配，兼容中英文系统名称差异）
            if SYSTEM_PROCESSES
                .iter()
                .any(|&sys| owner_name == sys || owner_name.contains(sys))
            {
                continue;
            }

            // 排除已知悬浮工具栏应用的浮动窗口
            if TOOLBAR_APPS.iter().any(|&app| owner_name.contains(app)) {
                log::debug!("🪟 排除工具栏浮动窗口 (layer={layer})");
                continue;
            }

            // 读取窗口尺寸 kCGWindowBounds
            let bounds_key = CFString::new("kCGWindowBounds");
            let mut bounds_ref: CFTypeRef = std::ptr::null();
            if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                bounds_key.as_CFTypeRef() as *const _,
                &mut bounds_ref,
            ) == 0
                || bounds_ref.is_null()
            {
                continue;
            }
            // kCGWindowBounds 是一个 CFDictionary: {Height, Width, X, Y}
            let bounds_dict = bounds_ref as CFDictionaryRef;

            let width = get_cf_dict_number(bounds_dict, "Width").unwrap_or(0.0);
            let height = get_cf_dict_number(bounds_dict, "Height").unwrap_or(0.0);

            // 排除小图标/指示器/工具栏类窗口
            // WPS Office 等应用常驻的悬浮工具栏尺寸较小，需要提高阈值
            if width <= 200.0 || height <= 150.0 {
                continue;
            }

            // 读取 kCGWindowName（可选）
            let win_name_key = CFString::new("kCGWindowName");
            let mut win_name_ref: CFTypeRef = std::ptr::null();
            let window_title = if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
                dict,
                win_name_key.as_CFTypeRef() as *const _,
                &mut win_name_ref,
            ) != 0
                && !win_name_ref.is_null()
            {
                let name_cfstr =
                    core_foundation::string::CFString::wrap_under_get_rule(win_name_ref as _);
                name_cfstr.to_string()
            } else {
                String::new()
            };

            // 无窗口标题的浮动窗口大概率是工具栏/面板/悬浮球，用更严格的阈值
            if window_title.is_empty() && (width <= 400.0 || height <= 300.0) {
                continue;
            }

            log::debug!(
                "🪟 检测到浮动窗口 (layer={}, {}x{})",
                layer,
                width as i32,
                height as i32
            );

            let is_private = work_review_core::privacy::is_private_browser_window_title(
                &owner_name,
                &window_title,
            );
            results.push(ActiveWindow {
                app_name: owner_name,
                window_title,
                browser_url: None,
                executable_path: None,
                window_bounds: None,
                is_minimized: false,
                is_private,
            });
        }

        CFRelease(window_list as _);
    }

    // 去重：同一应用可能有多个浮动窗口，只保留第一个
    results.dedup_by(|a, b| a.app_name == b.app_name);

    results
}

/// 从 CFDictionary 读取一个数值字段
#[cfg(target_os = "macos")]
unsafe fn get_cf_dict_number(
    dict: core_foundation::dictionary::CFDictionaryRef,
    key: &str,
) -> Option<f64> {
    use core_foundation::base::{CFTypeRef, TCFType};
    use core_foundation::string::CFString;

    let cf_key = CFString::new(key);
    let mut val_ref: CFTypeRef = std::ptr::null();
    if core_foundation::dictionary::CFDictionaryGetValueIfPresent(
        dict,
        cf_key.as_CFTypeRef() as *const _,
        &mut val_ref,
    ) == 0
        || val_ref.is_null()
    {
        return None;
    }
    let mut value: f64 = 0.0;
    if core_foundation::number::CFNumberGetValue(
        val_ref as core_foundation::number::CFNumberRef,
        core_foundation::number::kCFNumberFloat64Type,
        &mut value as *mut f64 as *mut _,
    ) {
        Some(value)
    } else {
        None
    }
}

/// 非 macOS 平台：返回空 Vec
#[cfg(not(target_os = "macos"))]
pub fn get_overlay_windows(_frontmost_app: &str) -> Vec<ActiveWindow> {
    Vec::new()
}
