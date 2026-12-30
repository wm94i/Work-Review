//! macOS 本机固定代码签名证书管理与应用内更新自动续签。
//!
//! - 公开安装包仍保持默认临时签名（ad-hoc）；
//! - 用户可在「设置 → 系统 → 权限设置」或权限引导弹窗中自愿开启「升级免重授权限」：
//!   在本机登录钥匙串随机生成仅限 `codeSigning` 用途的自签证书（`CA:FALSE`），
//!   在独立临时目录复制并重签当前 `.app` 后原子替换；
//! - 后续应用内更新通过官方 Minisign + SHA-256 校验后，自动按当前应用的根证书 SHA-1 指纹
//!   续签新版本副本并原子替换，避免 macOS TCC（录屏 / 辅助功能 / 输入监控）失效；
//! - 任意重签或校验步骤失败均自动回退到未改动的官方安装包，绝不阻塞更新。

use serde::Serialize;
#[cfg(any(target_os = "macos", test))]
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use work_review_core::error::AppError;

#[cfg(any(target_os = "macos", test))]
pub const LOCAL_SIGNER_COMMON_NAME: &str = "Work Review Local Signer";
#[cfg(target_os = "macos")]
const LOCAL_SIGNER_ORG: &str = "Work Review Local Development";
#[cfg(any(target_os = "macos", test))]
const DEVELOPER_ID_PREFIX: &str = "Developer ID Application:";
#[cfg(any(target_os = "macos", test))]
const APPLE_DEVELOPMENT_PREFIX: &str = "Apple Development:";
#[cfg(any(target_os = "macos", test))]
const DEFAULT_ENTITLEMENTS_PLIST: &str = include_str!("../entitlements.plist");
#[cfg(target_os = "macos")]
const MACOS_TCC_SERVICES: &[&str] = &["ScreenCapture", "Accessibility", "ListenEvent"];

#[cfg(target_os = "macos")]
static LOCAL_SIGNING_OP_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
struct LocalSigningOpGuard;

#[cfg(target_os = "macos")]
impl LocalSigningOpGuard {
    fn try_acquire() -> Result<Self, AppError> {
        LOCAL_SIGNING_OP_IN_PROGRESS
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| AppError::Unknown("正在执行本机签名证书操作，请稍候完成".to_string()))
    }
}

#[cfg(target_os = "macos")]
impl Drop for LocalSigningOpGuard {
    fn drop(&mut self) {
        LOCAL_SIGNING_OP_IN_PROGRESS.store(false, Ordering::Release);
    }
}

/// 代码签名身份类别，精确区分官方 Developer ID、本机固定证书与临时 ad-hoc。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CodeSignatureKind {
    AdHoc,
    DeveloperId,
    LocalCertificate,
    Unknown,
}

/// 解析自 `codesign -dvvv` 与 `codesign -dr -` 的完整签名信息。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSignatureInfo {
    pub kind: CodeSignatureKind,
    pub leaf_authority: Option<String>,
    pub team_identifier: Option<String>,
    pub cd_hash: Option<String>,
    /// `codesign -dr -` 中 `certificate root = H"<40位SHA-1>"` 的大写根证书指纹。
    pub designated_root_sha1: Option<String>,
}

#[cfg(any(target_os = "macos", test))]
impl CodeSignatureInfo {
    pub fn unknown() -> Self {
        Self {
            kind: CodeSignatureKind::Unknown,
            leaf_authority: None,
            team_identifier: None,
            cd_hash: None,
            designated_root_sha1: None,
        }
    }

    pub fn is_ad_hoc(&self) -> bool {
        self.kind == CodeSignatureKind::AdHoc
    }

    pub fn is_developer_id(&self) -> bool {
        self.kind == CodeSignatureKind::DeveloperId
    }

    pub fn is_local_certificate(&self) -> bool {
        self.kind == CodeSignatureKind::LocalCertificate
    }

    pub fn is_stable_certificate(&self) -> bool {
        matches!(
            self.kind,
            CodeSignatureKind::DeveloperId | CodeSignatureKind::LocalCertificate
        )
    }

    #[cfg(target_os = "macos")]
    pub fn log_tag(&self) -> &'static str {
        match self.kind {
            CodeSignatureKind::AdHoc => "adhoc",
            CodeSignatureKind::DeveloperId => "devid",
            CodeSignatureKind::LocalCertificate => "local",
            CodeSignatureKind::Unknown => "unknown",
        }
    }
}

/// 登录钥匙串中的有效代码签名身份（来自 `security find-identity -v -p codesigning`）。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigningIdentity {
    pub sha1: String,
    pub name: String,
}

/// 暴露给前端的 macOS 本机签名状态 DTO。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacosLocalSigningStatus {
    pub supported: bool,
    pub can_enable: bool,
    pub can_replace_bundle: bool,
    pub signature_kind: CodeSignatureKind,
    pub is_local_signed: bool,
    pub is_managed_local_signer: bool,
    pub has_keychain_identity: bool,
    pub leaf_authority: Option<String>,
    pub bundle_path: Option<String>,
    pub unavailable_reason: Option<String>,
}

impl MacosLocalSigningStatus {
    #[cfg(not(target_os = "macos"))]
    pub fn unsupported() -> Self {
        Self {
            supported: false,
            can_enable: false,
            can_replace_bundle: false,
            signature_kind: CodeSignatureKind::Unknown,
            is_local_signed: false,
            is_managed_local_signer: false,
            has_keychain_identity: false,
            leaf_authority: None,
            bundle_path: None,
            unavailable_reason: Some("not_macos".to_string()),
        }
    }
}

/// 开启/移除本机签名证书操作结果 DTO。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacosLocalSigningActionResult {
    /// `"enabled"` | `"cancelled"` | `"failed"` | `"removed"`
    pub status: String,
    pub requires_relaunch: bool,
    pub message: String,
}

/// macOS 应用内更新接入本机续签后的安装结果。
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacosLocalUpdateInstallOutcome {
    /// 未使用本机续签（未开启、路径不可写或重签失败），由调用方回退走默认官方安装器。
    FallbackToDefaultInstaller,
    /// 已通过本机固定证书续签并完成原子替换。
    InstalledWithLocalSigning { tcc_preserved: bool },
}

#[cfg(any(target_os = "macos", test))]
fn normalize_hex(
    input: &str,
    uppercase: bool,
    exact_len: Option<usize>,
    min_len: usize,
    skip_separators: bool,
) -> Option<String> {
    let mut out = String::with_capacity(exact_len.unwrap_or(min_len));
    for ch in input.chars() {
        if skip_separators && matches!(ch, ':' | ' ' | '\t' | '\r' | '\n') {
            continue;
        }
        if ch.is_ascii_hexdigit() {
            out.push(if uppercase {
                ch.to_ascii_uppercase()
            } else {
                ch.to_ascii_lowercase()
            });
        } else {
            return None;
        }
    }
    if let Some(exact) = exact_len {
        (out.len() == exact).then_some(out)
    } else {
        (out.len() >= min_len).then_some(out)
    }
}

#[cfg(any(target_os = "macos", test))]
fn normalize_hex40(input: &str) -> Option<String> {
    normalize_hex(input, true, Some(40), 40, true)
}

/// 从 `codesign -dr -` 输出中提取 `certificate root = H"<40位SHA-1>"` 的大写指纹。
#[cfg(any(target_os = "macos", test))]
pub fn parse_designated_root_sha1(designated_output: &str) -> Option<String> {
    const MARKER: &str = "certificate root = H\"";
    let start = designated_output.find(MARKER)? + MARKER.len();
    let rest = &designated_output[start..];
    let end = rest.find('"')?;
    normalize_hex40(&rest[..end])
}

/// 解析 `codesign -dvvv`（stderr）与 `codesign -dr -`（stdout）输出。
#[cfg(any(target_os = "macos", test))]
pub fn parse_code_signature(
    codesign_dvvv_stderr: &str,
    codesign_dr_stdout: &str,
) -> CodeSignatureInfo {
    let mut leaf_authority: Option<String> = None;
    let mut team_identifier: Option<String> = None;
    let mut cd_hash: Option<String> = None;
    let mut has_ad_hoc = false;

    for raw_line in codesign_dvvv_stderr.lines() {
        let line = raw_line.trim();
        if line == "Signature=adhoc" {
            has_ad_hoc = true;
        } else if leaf_authority.is_none() {
            if let Some(auth) = line.strip_prefix("Authority=") {
                let trimmed = auth.trim();
                if !trimmed.is_empty() {
                    leaf_authority = Some(trimmed.to_string());
                }
            }
        }
        if team_identifier.is_none() {
            if let Some(team) = line.strip_prefix("TeamIdentifier=") {
                let trimmed = team.trim();
                if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("not set") {
                    team_identifier = Some(trimmed.to_string());
                }
            }
        }
        if cd_hash.is_none() {
            if let Some(hash) = line.strip_prefix("CDHash=") {
                if let Some(normalized) = normalize_hex(hash.trim(), false, None, 20, false) {
                    cd_hash = Some(normalized);
                }
            }
        }
    }

    let kind = if let Some(ref leaf) = leaf_authority {
        if leaf.starts_with(DEVELOPER_ID_PREFIX) {
            if team_identifier.is_some() {
                CodeSignatureKind::DeveloperId
            } else {
                CodeSignatureKind::Unknown
            }
        } else {
            CodeSignatureKind::LocalCertificate
        }
    } else if has_ad_hoc {
        CodeSignatureKind::AdHoc
    } else {
        CodeSignatureKind::Unknown
    };

    let designated_root_sha1 = parse_designated_root_sha1(codesign_dr_stdout);

    CodeSignatureInfo {
        kind,
        leaf_authority,
        team_identifier,
        cd_hash,
        designated_root_sha1,
    }
}

/// 解析 `security find-identity -v -p codesigning` 的有效身份列表，排除含 `CSSMERR_` 的无效条目。
#[cfg(any(target_os = "macos", test))]
pub fn parse_signing_identities(security_output: &str) -> Vec<SigningIdentity> {
    let mut identities = Vec::new();
    for raw_line in security_output.lines() {
        let line = raw_line.trim();
        if line.contains("(CSSMERR_") {
            continue;
        }
        let Some(paren_idx) = line.find(") ") else {
            continue;
        };
        let rest = &line[paren_idx + 2..];
        let Some(q1) = rest.find('"') else {
            continue;
        };
        let Some(q2) = rest.rfind('"') else {
            continue;
        };
        if q2 <= q1 {
            continue;
        }
        let Some(sha1) = normalize_hex40(&rest[..q1]) else {
            continue;
        };
        let name = rest[q1 + 1..q2].trim();
        if !name.is_empty() {
            identities.push(SigningIdentity {
                sha1,
                name: name.to_string(),
            });
        }
    }
    identities
}

/// 从 `openssl x509 -noout -fingerprint -sha1` 输出中提取 40 位大写 SHA-1。
#[cfg(any(target_os = "macos", test))]
pub fn parse_certificate_sha1_from_openssl(openssl_output: &str) -> Option<String> {
    let eq = openssl_output.find('=')?;
    normalize_hex40(&openssl_output[eq + 1..])
}

/// 从 `security find-certificate -a -Z` 输出中提取所有证书的 40 位大写 SHA-1。
#[cfg(any(target_os = "macos", test))]
pub fn parse_certificate_sha1s_from_find_cert(security_output: &str) -> Vec<String> {
    let mut hashes = Vec::new();
    for raw_line in security_output.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("SHA-1 hash:") {
            if let Some(hex) = normalize_hex40(rest) {
                hashes.push(hex);
            }
        }
    }
    hashes
}

/// 从 `security login-keychain` 输出中提取登录钥匙串绝对路径。
#[cfg(any(target_os = "macos", test))]
pub fn parse_login_keychain_path(security_output: &str) -> Option<String> {
    for raw_line in security_output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let unquoted = line
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(line);
        if unquoted.starts_with('/') {
            return Some(unquoted.to_string());
        }
    }
    None
}

/// 判断 `security add-trusted-cert` 或 `codesign` 是否由用户主动取消授权弹窗引起。
#[cfg(any(target_os = "macos", test))]
pub fn is_user_cancelled_error(status: Option<i32>, stderr: &str) -> bool {
    if status == Some(0) {
        return false;
    }
    if status == Some(128) {
        return true;
    }
    let lower = stderr.to_ascii_lowercase();
    lower.contains("cancel") || lower.contains("errsecusercanceled")
}

/// 判断 `.app` 路径是否允许原地原子替换（排除 DMG 只读挂载卷、AppTranslocation 与非 `.app` 路径）。
#[cfg(any(target_os = "macos", test))]
pub fn is_self_replaceable_bundle_path(bundle_path: &Path) -> Result<(), &'static str> {
    let path_str = bundle_path.to_string_lossy();
    if bundle_path.extension().and_then(|s| s.to_str()) != Some("app") {
        return Err("not_app_bundle");
    }
    if path_str.contains("/AppTranslocation/") {
        return Err("translocated");
    }
    if path_str.starts_with("/Volumes/") {
        return Err("readonly_volume");
    }
    Ok(())
}

/// 校验新包签名是否允许替换当前运行包：
/// 仅当当前运行包为真正的官方 `Developer ID Application:` 时要求严格同 Team ID 防降级；
/// 本机固定证书与 ad-hoc 可接收已通过 Minisign + SHA-256 校验的官方包。
#[cfg(any(target_os = "macos", test))]
pub fn validate_update_signature(current: &CodeSignatureInfo, staged: &CodeSignatureInfo) -> bool {
    !current.is_developer_id()
        || (staged.is_developer_id()
            && current.team_identifier.is_some()
            && staged.team_identifier == current.team_identifier)
}

/// 计算应用内更新时用于续签的候选本机证书列表（优先精确匹配当前根证书 SHA-1）。
#[cfg(any(target_os = "macos", test))]
pub fn resign_identity_candidates(
    current: &CodeSignatureInfo,
    staged: &CodeSignatureInfo,
    available_identities: &[SigningIdentity],
) -> Vec<SigningIdentity> {
    if staged.is_developer_id() {
        return Vec::new();
    }

    let target_name = match current.kind {
        CodeSignatureKind::LocalCertificate => current.leaf_authority.as_deref(),
        CodeSignatureKind::AdHoc => Some(LOCAL_SIGNER_COMMON_NAME),
        _ => None,
    };
    let Some(target_name) = target_name else {
        return Vec::new();
    };

    let mut exact = Vec::new();
    let mut same_name = Vec::new();
    for item in available_identities
        .iter()
        .filter(|id| id.name == target_name)
    {
        if current.designated_root_sha1.as_deref() == Some(item.sha1.as_str()) {
            exact.push(item.clone());
        } else {
            same_name.push(item.clone());
        }
    }
    exact.extend(same_name);
    exact
}

/// 一键开启升级免重授权限时，从钥匙串中按优先级筛选可用本机证书。
#[cfg(any(target_os = "macos", test))]
pub fn preferred_local_identity_candidates(
    available_identities: &[SigningIdentity],
    preferred_sha1: Option<&str>,
) -> Vec<SigningIdentity> {
    let mut pinned = Vec::new();
    let mut primary = Vec::new();
    let mut secondary = Vec::new();

    for item in available_identities {
        if preferred_sha1 == Some(item.sha1.as_str()) {
            pinned.push(item.clone());
        } else if item.name == LOCAL_SIGNER_COMMON_NAME {
            primary.push(item.clone());
        } else if item.name.starts_with(APPLE_DEVELOPMENT_PREFIX) {
            secondary.push(item.clone());
        }
    }

    pinned.extend(primary);
    pinned.extend(secondary);
    pinned
}

/// 替换 `.app` 后是否需要重置 TCC 权限记录：
/// - 同一张本机固定证书（名称、Team ID、根证书 SHA-1 均一致）或同一 Developer ID → 返回 `false`（100% 保留权限）；
/// - 任意切换（如 ad-hoc → 本机证书、本机证书指纹变化、或回退 ad-hoc）→ 返回 `true`（清掉旧僵尸项）。
#[cfg(any(target_os = "macos", test))]
pub fn should_reset_tcc_after_replace(
    previous: &CodeSignatureInfo,
    final_sig: &CodeSignatureInfo,
) -> bool {
    if final_sig.is_ad_hoc() {
        return true;
    }
    if previous.is_local_certificate() && final_sig.is_local_certificate() {
        if previous.leaf_authority != final_sig.leaf_authority
            || previous.team_identifier != final_sig.team_identifier
        {
            return true;
        }
        if previous.designated_root_sha1.is_some() || final_sig.designated_root_sha1.is_some() {
            return previous.designated_root_sha1 != final_sig.designated_root_sha1;
        }
        return false;
    }
    if previous.is_developer_id() && final_sig.is_developer_id() {
        return previous.team_identifier != final_sig.team_identifier
            || previous.team_identifier.is_none();
    }
    true
}

/// 解析重签时使用的 Entitlements XML：优先保留原包合法 plist，否则兜底使用项目内置 `entitlements.plist`。
#[cfg(any(target_os = "macos", test))]
pub fn resolve_entitlements_xml(extracted: Option<&[u8]>) -> Vec<u8> {
    if let Some(raw) = extracted {
        if let Ok(text) = std::str::from_utf8(raw) {
            let trimmed = text.trim();
            if trimmed.contains("<plist") && trimmed.contains("<dict") {
                return raw.to_vec();
            }
        }
    }
    DEFAULT_ENTITLEMENTS_PLIST.as_bytes().to_vec()
}

/// 安全校验归档内单个条目路径，拒绝绝对路径、`..` 与前缀跳出。
#[cfg(any(target_os = "macos", test))]
fn validate_archive_rel_path(path: &Path) -> Result<PathBuf, AppError> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => clean.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::Unknown(format!(
                    "更新归档包含非法路径: {}",
                    path.display()
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(AppError::Unknown("更新归档包含空路径条目".to_string()));
    }
    Ok(clean)
}

/// 安全校验归档内符号链接目标，确保解析后不逃出解压根目录。
#[cfg(any(target_os = "macos", test))]
fn validate_archive_symlink_target(
    entry_rel_path: &Path,
    link_target: &Path,
) -> Result<(), AppError> {
    if link_target.is_absolute() {
        return Err(AppError::Unknown(format!(
            "更新归档包含绝对路径符号链接: {}",
            link_target.display()
        )));
    }
    let mut resolved = entry_rel_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    for component in link_target.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => resolved.push(part),
            Component::ParentDir => {
                if !resolved.pop() {
                    return Err(AppError::Unknown(format!(
                        "更新归档符号链接越界: {} -> {}",
                        entry_rel_path.display(),
                        link_target.display()
                    )));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::Unknown(format!(
                    "更新归档包含非法符号链接目标: {}",
                    link_target.display()
                )));
            }
        }
    }
    Ok(())
}

/// 安全解压 macOS `.app.tar.gz` 到 `dest_dir`，校验单顶层 `.app` 且杜绝路径穿越与符号链接逃逸。
#[cfg(any(target_os = "macos", test))]
pub fn extract_macos_app_from_tar_gz(bytes: &[u8], dest_dir: &Path) -> Result<PathBuf, AppError> {
    use flate2::read::GzDecoder;
    use std::collections::HashSet;
    use std::io::Cursor;

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| AppError::Unknown(format!("创建更新解压目录失败: {e}")))?;

    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = tar::Archive::new(decoder);
    archive.set_preserve_permissions(true);
    archive.set_unpack_xattrs(false);

    let mut top_level_dirs: HashSet<String> = HashSet::new();

    for entry_result in archive
        .entries()
        .map_err(|e| AppError::Unknown(format!("读取更新压缩包失败: {e}")))?
    {
        let mut entry =
            entry_result.map_err(|e| AppError::Unknown(format!("解析更新压缩包条目失败: {e}")))?;
        let raw_path = entry
            .path()
            .map_err(|e| AppError::Unknown(format!("读取更新条目路径失败: {e}")))?
            .into_owned();
        let entry_type = entry.header().entry_type();
        if matches!(
            entry_type,
            tar::EntryType::XGlobalHeader | tar::EntryType::XHeader | tar::EntryType::GNULongName
        ) {
            continue;
        }
        let rel_path = validate_archive_rel_path(&raw_path)?;
        let Some(first_component) = rel_path.components().next() else {
            continue;
        };
        let top_name = first_component.as_os_str().to_string_lossy().into_owned();
        if top_name == "." {
            continue;
        }
        if !top_name.ends_with(".app") {
            return Err(AppError::Unknown(format!(
                "更新压缩包包含非 .app 顶层条目: {top_name}"
            )));
        }
        top_level_dirs.insert(top_name);
        if top_level_dirs.len() > 1 {
            return Err(AppError::Unknown(
                "更新压缩包包含多个顶层 .app 目录，已拒绝安装".to_string(),
            ));
        }

        let target_path = dest_dir.join(&rel_path);
        if let Some(parent) = target_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Unknown(format!("创建解压父目录失败: {e}")))?;
        }

        if entry_type.is_symlink() {
            let link_name = entry
                .link_name()
                .map_err(|e| AppError::Unknown(format!("读取符号链接目标失败: {e}")))?
                .ok_or_else(|| AppError::Unknown("符号链接条目缺少目标路径".to_string()))?;
            validate_archive_symlink_target(&rel_path, &link_name)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(link_name.as_ref(), &target_path)
                .map_err(|e| AppError::Unknown(format!("解压符号链接失败: {e}")))?;
        } else if entry_type.is_dir() {
            std::fs::create_dir_all(&target_path)
                .map_err(|e| AppError::Unknown(format!("创建解压目录失败: {e}")))?;
        } else if entry_type.is_file() {
            entry
                .unpack(&target_path)
                .map_err(|e| AppError::Unknown(format!("解压更新文件失败: {e}")))?;
        } else {
            return Err(AppError::Unknown(format!(
                "更新压缩包包含不支持的条目类型: {:?}",
                entry_type
            )));
        }
    }

    let app_dir_name = top_level_dirs
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Unknown("更新压缩包中未找到 .app 目录".to_string()))?;
    let app_path = dest_dir.join(app_dir_name);
    if !app_path.is_dir() {
        return Err(AppError::Unknown("解压出的 .app 路径无效".to_string()));
    }
    Ok(app_path)
}

#[cfg(target_os = "macos")]
fn make_private_temp_dir(tag: &str) -> Result<tempfile::TempDir, AppError> {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::Builder::new()
        .prefix(&format!("work-review-{tag}-"))
        .tempdir()
        .map_err(|e| AppError::Unknown(format!("创建临时目录失败: {e}")))?;
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .map_err(|e| AppError::Unknown(format!("设置临时目录权限失败: {e}")))?;
    Ok(dir)
}

#[cfg(target_os = "macos")]
fn is_path_writable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if metadata.permissions().readonly() {
        return false;
    }
    if path.is_dir() {
        let probe = path.join(format!(".wr-write-probe-{}", uuid::Uuid::new_v4()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    } else {
        std::fs::OpenOptions::new().append(true).open(path).is_ok()
    }
}

#[cfg(target_os = "macos")]
fn can_replace_bundle_at(bundle_path: &Path) -> Result<(), &'static str> {
    is_self_replaceable_bundle_path(bundle_path)?;
    let Some(parent) = bundle_path.parent() else {
        return Err("not_writable");
    };
    if !is_path_writable(bundle_path) || !is_path_writable(parent) {
        return Err("not_writable");
    }
    Ok(())
}

/// 获取当前运行进程所在的 `.app` 路径（开发期 `target/debug` 返回 `None`）。
#[cfg(target_os = "macos")]
pub fn current_app_bundle_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| crate::screenshot::macos_app_bundle_path_from_exe(&exe))
}

/// 检查指定 `.app` 包的完整代码签名信息。
#[cfg(target_os = "macos")]
pub fn inspect_signature(app_bundle: &Path) -> CodeSignatureInfo {
    let dv_output = Command::new("/usr/bin/codesign")
        .arg("-dvvv")
        .arg(app_bundle)
        .output();
    let dr_output = Command::new("/usr/bin/codesign")
        .args(["-dr", "-"])
        .arg(app_bundle)
        .output();

    let dv_stderr = dv_output
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    let dr_stdout = dr_output
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    parse_code_signature(&dv_stderr, &dr_stdout)
}

/// 获取当前运行 `.app` 的代码签名信息（进程运行期缓存）。
#[cfg(target_os = "macos")]
pub fn current_app_signature() -> CodeSignatureInfo {
    static CURRENT_SIG: std::sync::OnceLock<CodeSignatureInfo> = std::sync::OnceLock::new();
    CURRENT_SIG
        .get_or_init(|| {
            current_app_bundle_path()
                .map(|bundle| inspect_signature(&bundle))
                .unwrap_or_else(CodeSignatureInfo::unknown)
        })
        .clone()
}

#[cfg(target_os = "macos")]
fn login_keychain_path() -> String {
    if let Ok(output) = Command::new("/usr/bin/security")
        .arg("login-keychain")
        .output()
    {
        if output.status.success() {
            if let Some(parsed) =
                parse_login_keychain_path(&String::from_utf8_lossy(&output.stdout))
            {
                return parsed;
            }
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{home}/Library/Keychains/login.keychain-db")
}

#[cfg(target_os = "macos")]
fn list_valid_identities() -> Vec<SigningIdentity> {
    match Command::new("/usr/bin/security")
        .args(["find-identity", "-v", "-p", "codesigning"])
        .output()
    {
        Ok(output) if output.status.success() => {
            parse_signing_identities(&String::from_utf8_lossy(&output.stdout))
        }
        _ => Vec::new(),
    }
}

#[cfg(target_os = "macos")]
fn find_local_signer_hashes(keychain: &str) -> Vec<String> {
    match Command::new("/usr/bin/security")
        .args([
            "find-certificate",
            "-a",
            "-Z",
            "-c",
            LOCAL_SIGNER_COMMON_NAME,
            keychain,
        ])
        .output()
    {
        Ok(output) if output.status.success() => {
            parse_certificate_sha1s_from_find_cert(&String::from_utf8_lossy(&output.stdout))
        }
        _ => Vec::new(),
    }
}

#[cfg(target_os = "macos")]
fn has_installed_local_signer_in_keychain() -> bool {
    list_valid_identities()
        .iter()
        .any(|id| id.name == LOCAL_SIGNER_COMMON_NAME)
}

#[cfg(target_os = "macos")]
fn delete_certificate_identity(sha1: &str, keychain: &str) -> bool {
    let del_identity = Command::new("/usr/bin/security")
        .args(["delete-identity", "-Z", sha1, keychain])
        .status()
        .is_ok_and(|s| s.success());
    if del_identity {
        return true;
    }
    Command::new("/usr/bin/security")
        .args(["delete-certificate", "-Z", sha1, keychain])
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "macos")]
fn clean_untrusted_local_signer_certs(keychain: &str) {
    let valid = list_valid_identities();
    for sha in find_local_signer_hashes(keychain) {
        if !valid.iter().any(|id| id.sha1 == sha) {
            let _ = delete_certificate_identity(&sha, keychain);
        }
    }
}

/// 通过在私有临时目录对 `/usr/bin/true` 副本执行一次真实 `codesign`，筛选私钥可用且受信任的签名身份。
#[cfg(target_os = "macos")]
fn find_verified_identity(candidates: &[SigningIdentity]) -> Option<SigningIdentity> {
    if candidates.is_empty() {
        return None;
    }
    let dir = make_private_temp_dir("probe").ok()?;
    let probe_path = dir.path().join("probe");
    std::fs::copy("/usr/bin/true", &probe_path).ok()?;

    for item in candidates {
        let sign_ok = Command::new("/usr/bin/codesign")
            .args(["-f", "-s", &item.sha1])
            .arg(&probe_path)
            .status()
            .is_ok_and(|s| s.success());
        if !sign_ok {
            continue;
        }
        let verify_ok = Command::new("/usr/bin/codesign")
            .args(["-v", "--strict"])
            .arg(&probe_path)
            .status()
            .is_ok_and(|s| s.success());
        if verify_ok {
            return Some(item.clone());
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn read_bundle_info_plist_json(app_bundle: &Path) -> Result<serde_json::Value, AppError> {
    let plist_path = app_bundle.join("Contents/Info.plist");
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(&plist_path)
        .output()
        .map_err(|e| AppError::Unknown(format!("读取 Info.plist 失败: {e}")))?;
    if !output.status.success() {
        return Err(AppError::Unknown("解析 Info.plist 失败".to_string()));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| AppError::Unknown(format!("反序列化 Info.plist JSON 失败: {e}")))
}

#[cfg(target_os = "macos")]
fn sign_nested_code_inside_out(app_bundle: &Path, identity_sha1: &str) -> Result<(), AppError> {
    let main_executable = read_bundle_info_plist_json(app_bundle).ok().and_then(|v| {
        v.get("CFBundleExecutable")
            .and_then(|val| val.as_str())
            .map(str::to_string)
    });

    let frameworks_dir = app_bundle.join("Contents/Frameworks");
    if frameworks_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&frameworks_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path.extension().and_then(|s| s.to_str());
                if matches!(ext, Some("dylib") | Some("framework")) {
                    let status = Command::new("/usr/bin/codesign")
                        .args(["-f", "-s", identity_sha1])
                        .arg(&path)
                        .status()
                        .map_err(|e| AppError::Unknown(format!("签名内嵌框架失败: {e}")))?;
                    if !status.success() {
                        return Err(AppError::Unknown(format!(
                            "签名内嵌组件失败: {}",
                            path.display()
                        )));
                    }
                }
            }
        }
    }

    let macos_dir = app_bundle.join("Contents/MacOS");
    if macos_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if main_executable.as_deref() == Some(name.as_str()) {
                    continue;
                }
                let status = Command::new("/usr/bin/codesign")
                    .args(["-f", "-s", identity_sha1])
                    .arg(&path)
                    .status()
                    .map_err(|e| AppError::Unknown(format!("签名辅助可执行文件失败: {e}")))?;
                if !status.success() {
                    return Err(AppError::Unknown(format!(
                        "签名辅助可执行文件失败: {}",
                        path.display()
                    )));
                }
            }
        }
    }

    Ok(())
}

/// 在独立临时目录复制并重签 `.app`（绝不原地重签运行中的 Bundle），返回 `(重签后的路径, 是否用户取消)`。
#[cfg(target_os = "macos")]
fn stage_and_resign(
    source_app: &Path,
    identity: &SigningIdentity,
    bundle_id: &str,
    stage_dir: &Path,
) -> (Option<PathBuf>, bool) {
    let app_name = source_app
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Work Review.app");
    let staged_app = stage_dir.join(app_name);

    let ditto_ok = Command::new("/usr/bin/ditto")
        .arg(source_app)
        .arg(&staged_app)
        .status()
        .is_ok_and(|s| s.success());
    if !ditto_ok {
        log::warn!("本机重签阶段 ditto 复制应用副本失败");
        return (None, false);
    }

    // 清除隔离属性，防止重签改变 CDHash 后重启被 Gatekeeper 拦住
    let _ = Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&staged_app)
        .status();

    let extracted_ent = Command::new("/usr/bin/codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(&staged_app)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout);
    let ent_data = resolve_entitlements_xml(extracted_ent.as_deref());
    let ent_path = stage_dir.join("entitlements.plist");
    if std::fs::write(&ent_path, &ent_data).is_err() {
        log::warn!("写入重签 entitlements.plist 失败");
        return (None, false);
    }

    if let Err(err) = sign_nested_code_inside_out(&staged_app, &identity.sha1) {
        log::warn!("重签内嵌组件失败: {err}");
        return (None, false);
    }

    // 保持不使用 -o runtime，避免阻断 AppleEvents 浏览器 URL 获取与 WKWebView
    let sign_output = match Command::new("/usr/bin/codesign")
        .args(["-f", "--entitlements"])
        .arg(&ent_path)
        .args(["-i", bundle_id, "-s", &identity.sha1])
        .arg(&staged_app)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            log::warn!("调用 codesign 失败: {e}");
            return (None, false);
        }
    };

    if !sign_output.status.success() {
        let stderr = String::from_utf8_lossy(&sign_output.stderr);
        let cancelled = is_user_cancelled_error(sign_output.status.code(), &stderr);
        if !cancelled {
            log::warn!(
                "本机重签失败 (status={}): {}",
                sign_output.status,
                stderr.trim()
            );
        }
        return (None, cancelled);
    }

    let verify_ok = Command::new("/usr/bin/codesign")
        .args(["-v", "--deep", "--strict"])
        .arg(&staged_app)
        .status()
        .is_ok_and(|s| s.success());
    if !verify_ok {
        log::warn!("重签后 codesign --verify --deep --strict 校验未通过");
        return (None, false);
    }

    let info = inspect_signature(&staged_app);
    if !info.is_stable_certificate()
        || info.leaf_authority.as_deref() != Some(identity.name.as_str())
    {
        log::warn!(
            "重签后证书属性不符: kind={:?}, authority={:?}",
            info.kind,
            info.leaf_authority
        );
        return (None, false);
    }
    if let Some(ref root_sha1) = info.designated_root_sha1 {
        if root_sha1 != &identity.sha1 {
            log::warn!(
                "重签后根证书指纹不符: expected={}, actual={root_sha1}",
                identity.sha1
            );
            return (None, false);
        }
    }

    (Some(staged_app), false)
}

/// 同目录暂存 + 备份 + 原子替换 `.app`（避免跨卷 EXDEV 失败），并按签名指纹变化决定是否清理旧 TCC 记录。
#[cfg(target_os = "macos")]
fn atomic_replace_and_reset_tcc(
    target_app: &Path,
    staged_app: &Path,
    bundle_id: &str,
    previous_sig: &CodeSignatureInfo,
    final_sig: &CodeSignatureInfo,
) -> Result<bool, AppError> {
    let parent = target_app
        .parent()
        .ok_or_else(|| AppError::Unknown("无法确定目标 .app 父目录".to_string()))?;
    let suffix = uuid::Uuid::new_v4();
    let same_dir_staged = parent.join(format!(".work-review-staged-{suffix}.app"));
    let backup_app = parent.join(format!(".work-review-backup-{suffix}.app"));

    // 先拷贝到目标同级目录，确保随后两次 rename 都在同一挂载卷上原子完成
    let ditto_ok = Command::new("/usr/bin/ditto")
        .arg(staged_app)
        .arg(&same_dir_staged)
        .status()
        .is_ok_and(|s| s.success());
    if !ditto_ok {
        let _ = std::fs::remove_dir_all(&same_dir_staged);
        return Err(AppError::Unknown(
            "将重签应用暂存到安装目录失败".to_string(),
        ));
    }

    if let Err(err) = std::fs::rename(target_app, &backup_app) {
        let _ = std::fs::remove_dir_all(&same_dir_staged);
        return Err(AppError::Unknown(format!("备份当前应用失败: {err}")));
    }

    if let Err(err) = std::fs::rename(&same_dir_staged, target_app) {
        // 立刻回滚恢复原应用
        let _ = std::fs::rename(&backup_app, target_app);
        let _ = std::fs::remove_dir_all(&same_dir_staged);
        return Err(AppError::Unknown(format!(
            "替换应用包失败（已回滚原版本）: {err}"
        )));
    }

    let _ = std::fs::remove_dir_all(&backup_app);
    let _ = Command::new("/usr/bin/touch").arg(target_app).status();

    let reset_tcc = should_reset_tcc_after_replace(previous_sig, final_sig);
    if reset_tcc {
        for service in MACOS_TCC_SERVICES {
            let _ = Command::new("/usr/bin/tccutil")
                .args(["reset", service, bundle_id])
                .status();
        }
    }

    Ok(!reset_tcc)
}

#[cfg(target_os = "macos")]
fn create_and_trust_local_signer_certificate() -> (Option<SigningIdentity>, bool) {
    use std::os::unix::fs::PermissionsExt;

    let keychain = login_keychain_path();
    let Ok(tmp_dir) = make_private_temp_dir("certgen") else {
        return (None, false);
    };

    clean_untrusted_local_signer_certs(&keychain);

    let conf_path = tmp_dir.path().join("cert.cnf");
    let key_path = tmp_dir.path().join("key.pem");
    let cert_path = tmp_dir.path().join("cert.pem");
    let p12_path = tmp_dir.path().join("cert.p12");
    let pass_path = tmp_dir.path().join("pass.txt");
    let passphrase = uuid::Uuid::new_v4().to_string();

    let cnf = format!(
        "[req]\ndistinguished_name=d\nx509_extensions=e\nprompt=no\n[d]\nCN={LOCAL_SIGNER_COMMON_NAME}\nO={LOCAL_SIGNER_ORG}\n[e]\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning\nsubjectKeyIdentifier=hash\n"
    );

    if std::fs::write(&conf_path, cnf.as_bytes()).is_err()
        || std::fs::write(&pass_path, passphrase.as_bytes()).is_err()
        || std::fs::set_permissions(&pass_path, std::fs::Permissions::from_mode(0o600)).is_err()
    {
        return (None, false);
    }

    let req_ok = Command::new("/usr/bin/openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "3650", "-keyout",
        ])
        .arg(&key_path)
        .arg("-out")
        .arg(&cert_path)
        .arg("-config")
        .arg(&conf_path)
        .status()
        .is_ok_and(|s| s.success());
    if !req_ok {
        log::warn!("openssl 生成本机自签证书失败");
        return (None, false);
    }

    let fp_out = Command::new("/usr/bin/openssl")
        .args(["x509", "-noout", "-fingerprint", "-sha1", "-in"])
        .arg(&cert_path)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let created_sha1 = parse_certificate_sha1_from_openssl(&fp_out);

    let passout_arg = format!("file:{}", pass_path.display());
    let p12_ok = Command::new("/usr/bin/openssl")
        .args(["pkcs12", "-export", "-legacy", "-inkey"])
        .arg(&key_path)
        .arg("-in")
        .arg(&cert_path)
        .arg("-out")
        .arg(&p12_path)
        .args(["-passout", &passout_arg])
        .status()
        .is_ok_and(|s| s.success())
        || Command::new("/usr/bin/openssl")
            .args(["pkcs12", "-export", "-inkey"])
            .arg(&key_path)
            .arg("-in")
            .arg(&cert_path)
            .arg("-out")
            .arg(&p12_path)
            .args(["-passout", &passout_arg])
            .status()
            .is_ok_and(|s| s.success());

    if !p12_ok {
        log::warn!("openssl 导出 PKCS#12 证书失败");
        return (None, false);
    }

    let import_ok = Command::new("/usr/bin/security")
        .arg("import")
        .arg(&p12_path)
        .args([
            "-k",
            &keychain,
            "-P",
            &passphrase,
            "-T",
            "/usr/bin/codesign",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if !import_ok {
        log::warn!("security import 导入登录钥匙串失败");
        return (None, false);
    }

    let trust_out = match Command::new("/usr/bin/security")
        .args([
            "add-trusted-cert",
            "-r",
            "trustRoot",
            "-p",
            "codeSign",
            "-k",
            &keychain,
        ])
        .arg(&cert_path)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            log::warn!("调用 security add-trusted-cert 失败: {e}");
            if let Some(ref sha) = created_sha1 {
                let _ = delete_certificate_identity(sha, &keychain);
            }
            return (None, false);
        }
    };

    if !trust_out.status.success() {
        if let Some(ref sha) = created_sha1 {
            let _ = delete_certificate_identity(sha, &keychain);
        }
        let stderr = String::from_utf8_lossy(&trust_out.stderr);
        let cancelled = is_user_cancelled_error(trust_out.status.code(), &stderr);
        if !cancelled {
            log::warn!(
                "信任本机代码签名证书失败 (status={}): {}",
                trust_out.status,
                stderr.trim()
            );
        }
        return (None, cancelled);
    }

    let candidates =
        preferred_local_identity_candidates(&list_valid_identities(), created_sha1.as_deref());
    if let Some(matched) = candidates
        .into_iter()
        .find(|id| created_sha1.as_deref().is_none_or(|sha| id.sha1 == sha))
    {
        return (Some(matched), false);
    }

    if let Some(ref sha) = created_sha1 {
        let _ = delete_certificate_identity(sha, &keychain);
    }
    log::warn!("证书已导入信任但未在可用 codesigning 身份中找到");
    (None, false)
}

/// 查询当前 macOS 本机固定证书签名的完整状态（同步阻塞函数，需在 spawn_blocking 中调用）。
#[cfg(target_os = "macos")]
pub fn get_status() -> MacosLocalSigningStatus {
    let bundle_path = current_app_bundle_path();
    let sig = current_app_signature();
    let has_keychain_identity = has_installed_local_signer_in_keychain();
    let is_local_signed = sig.is_local_certificate();
    let is_managed_local_signer =
        is_local_signed && sig.leaf_authority.as_deref() == Some(LOCAL_SIGNER_COMMON_NAME);

    let (can_replace_bundle, unavailable_reason) = match bundle_path.as_deref() {
        None => (false, Some("not_app_bundle".to_string())),
        Some(path) => match can_replace_bundle_at(path) {
            Ok(()) => (
                true,
                if sig.is_developer_id() {
                    Some("developer_id".to_string())
                } else {
                    None
                },
            ),
            Err(reason) => (false, Some(reason.to_string())),
        },
    };

    let can_enable = can_replace_bundle
        && (sig.is_ad_hoc() || (is_managed_local_signer && !has_keychain_identity));

    MacosLocalSigningStatus {
        supported: true,
        can_enable,
        can_replace_bundle,
        signature_kind: sig.kind,
        is_local_signed,
        is_managed_local_signer,
        has_keychain_identity,
        leaf_authority: sig.leaf_authority,
        bundle_path: bundle_path.map(|p| p.display().to_string()),
        unavailable_reason,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn get_status() -> MacosLocalSigningStatus {
    MacosLocalSigningStatus::unsupported()
}

/// 一键开启「升级免重授权限」：生成/复用本机自签代码签名证书并重签替换当前 `.app`。
#[cfg(target_os = "macos")]
pub fn enable_local_signing(bundle_id: &str) -> Result<MacosLocalSigningActionResult, AppError> {
    let _guard = LocalSigningOpGuard::try_acquire()?;

    let target_app = current_app_bundle_path().ok_or_else(|| {
        AppError::Unknown("当前不是正式 macOS .app 安装包，无法启用本机签名".to_string())
    })?;
    can_replace_bundle_at(&target_app).map_err(|reason| {
        AppError::Unknown(format!("当前安装位置不可写或不支持原地替换 ({reason})"))
    })?;

    let current_sig = inspect_signature(&target_app);
    if current_sig.is_developer_id() {
        return Err(AppError::Unknown(
            "当前应用已使用正式 Apple Developer ID 签名，无需启用本机证书".to_string(),
        ));
    }

    let existing = preferred_local_identity_candidates(&list_valid_identities(), None);
    let mut newly_created_sha1: Option<String> = None;
    let identity = if let Some(verified) = find_verified_identity(&existing) {
        verified
    } else {
        let (created, cancelled) = create_and_trust_local_signer_certificate();
        if cancelled {
            return Ok(MacosLocalSigningActionResult {
                status: "cancelled".to_string(),
                requires_relaunch: false,
                message: "已取消配置本机签名证书".to_string(),
            });
        }
        let Some(created) = created else {
            return Ok(MacosLocalSigningActionResult {
                status: "failed".to_string(),
                requires_relaunch: false,
                message: "创建或信任本机签名证书失败，请检查钥匙串权限后重试".to_string(),
            });
        };
        newly_created_sha1 = Some(created.sha1.clone());
        created
    };

    let stage_dir = match make_private_temp_dir("resign") {
        Ok(dir) => dir,
        Err(err) => {
            if let Some(ref sha) = newly_created_sha1 {
                let _ = delete_certificate_identity(sha, &login_keychain_path());
            }
            return Err(err);
        }
    };

    let (staged_app, sign_cancelled) =
        stage_and_resign(&target_app, &identity, bundle_id, stage_dir.path());
    let Some(staged_app) = staged_app else {
        if let Some(ref sha) = newly_created_sha1 {
            let _ = delete_certificate_identity(sha, &login_keychain_path());
        }
        return Ok(MacosLocalSigningActionResult {
            status: if sign_cancelled {
                "cancelled".to_string()
            } else {
                "failed".to_string()
            },
            requires_relaunch: false,
            message: if sign_cancelled {
                "已取消本机证书签名授权".to_string()
            } else {
                "使用本机证书重签应用失败，请检查钥匙串授权后重试".to_string()
            },
        });
    };

    let final_sig = inspect_signature(&staged_app);
    if let Err(err) = atomic_replace_and_reset_tcc(
        &target_app,
        &staged_app,
        bundle_id,
        &current_sig,
        &final_sig,
    ) {
        if let Some(ref sha) = newly_created_sha1 {
            let _ = delete_certificate_identity(sha, &login_keychain_path());
        }
        return Err(err);
    }

    log::info!(
        "已开启 macOS 本机固定证书签名: sig={}, root={:?}",
        final_sig.log_tag(),
        final_sig.designated_root_sha1
    );

    Ok(MacosLocalSigningActionResult {
        status: "enabled".to_string(),
        requires_relaunch: true,
        message: "已开启升级免重授权限，正在重启应用".to_string(),
    })
}

#[cfg(not(target_os = "macos"))]
pub fn enable_local_signing(_bundle_id: &str) -> Result<MacosLocalSigningActionResult, AppError> {
    Err(AppError::Unknown(
        "仅 macOS 支持本机固定证书签名".to_string(),
    ))
}

/// 移除登录钥匙串中的 `Work Review Local Signer` 证书与私钥（保留当前权限，下次更新回退默认签名）。
#[cfg(target_os = "macos")]
pub fn remove_local_signing() -> Result<MacosLocalSigningActionResult, AppError> {
    let _guard = LocalSigningOpGuard::try_acquire()?;
    let keychain = login_keychain_path();
    let hashes = find_local_signer_hashes(&keychain);
    if hashes.is_empty() {
        return Ok(MacosLocalSigningActionResult {
            status: "removed".to_string(),
            requires_relaunch: false,
            message: "未发现本机签名证书".to_string(),
        });
    }

    let mut all_ok = true;
    for sha in hashes {
        if !delete_certificate_identity(&sha, &keychain) {
            all_ok = false;
        }
    }

    let still_present = has_installed_local_signer_in_keychain();
    if all_ok && !still_present {
        log::info!("已从登录钥匙串移除 Work Review Local Signer 证书");
        Ok(MacosLocalSigningActionResult {
            status: "removed".to_string(),
            requires_relaunch: false,
            message: "已移除本机签名证书".to_string(),
        })
    } else {
        Ok(MacosLocalSigningActionResult {
            status: "failed".to_string(),
            requires_relaunch: false,
            message: "移除本机签名证书失败，可在「钥匙串访问」中手动删除".to_string(),
        })
    }
}

#[cfg(not(target_os = "macos"))]
pub fn remove_local_signing() -> Result<MacosLocalSigningActionResult, AppError> {
    Err(AppError::Unknown(
        "仅 macOS 支持本机固定证书签名".to_string(),
    ))
}

/// macOS 应用内更新接入本机续签：
/// - 仅在当前包为本机证书、或钥匙串已有可用 `Work Review Local Signer` 时介入；
/// - 若当前为正式 Developer ID，严格校验新包不发生降级；
/// - 任意续签步骤失败自动返回 `FallbackToDefaultInstaller`，保证更新不中断。
#[cfg(target_os = "macos")]
pub fn try_install_macos_update_with_local_signing(
    bytes: &[u8],
    expected_version: &str,
    bundle_id: &str,
) -> Result<MacosLocalUpdateInstallOutcome, AppError> {
    let Some(target_app) = current_app_bundle_path() else {
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    };
    let current_sig = inspect_signature(&target_app);

    // 非 Developer ID 且既不是本机签名又没有本机钥匙串证书时，直接走默认安装器零额外开销
    let available = list_valid_identities();
    let has_managed = available
        .iter()
        .any(|id| id.name == LOCAL_SIGNER_COMMON_NAME);
    if !current_sig.is_developer_id() && !current_sig.is_local_certificate() && !has_managed {
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    }

    let _guard = LocalSigningOpGuard::try_acquire()?;
    if can_replace_bundle_at(&target_app).is_err() {
        log::warn!("macOS 更新目标路径不可直接写入，回退默认安装流程");
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    }

    let stage_dir = make_private_temp_dir("upd")?;
    let extract_dir = stage_dir.path().join("extract");
    let staged_app = extract_macos_app_from_tar_gz(bytes, &extract_dir)?;

    // 核验解包后的 Info.plist 身份与版本号
    let plist = read_bundle_info_plist_json(&staged_app)?;
    let actual_bundle_id = plist
        .get("CFBundleIdentifier")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if actual_bundle_id != bundle_id {
        return Err(AppError::Unknown(format!(
            "更新包 Bundle ID 不匹配（期望 {bundle_id}，实际 {actual_bundle_id}）"
        )));
    }
    let actual_version = plist
        .get("CFBundleShortVersionString")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_start_matches(['v', 'V']))
        .unwrap_or_default();
    let normalized_expected = expected_version.trim().trim_start_matches(['v', 'V']);
    if !actual_version.is_empty() && actual_version != normalized_expected {
        return Err(AppError::Unknown(format!(
            "更新包版本号不匹配（期望 {normalized_expected}，实际 {actual_version}）"
        )));
    }

    let staged_sig = inspect_signature(&staged_app);
    if !validate_update_signature(&current_sig, &staged_sig) {
        return Err(AppError::Unknown(
            "更新包签名不符合官方 Developer ID 防降级要求，已拒绝安装".to_string(),
        ));
    }

    let candidates = resign_identity_candidates(&current_sig, &staged_sig, &available);
    let Some(identity) = find_verified_identity(&candidates) else {
        log::warn!("未找到可用于续签的有效本机证书，回退官方默认安装流程");
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    };

    let resign_dir = stage_dir.path().join("resigned");
    if std::fs::create_dir_all(&resign_dir).is_err() {
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    }

    let (resigned_app, _cancelled) =
        stage_and_resign(&staged_app, &identity, bundle_id, &resign_dir);
    let Some(resigned_app) = resigned_app else {
        log::warn!("应用内更新本机重签失败，安全回退官方默认安装流程");
        return Ok(MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller);
    };

    let final_sig = inspect_signature(&resigned_app);
    let tcc_preserved = atomic_replace_and_reset_tcc(
        &target_app,
        &resigned_app,
        bundle_id,
        &current_sig,
        &final_sig,
    )?;

    log::info!(
        "macOS 应用内更新已使用本机证书续签并替换完成: sig={}, tcc_preserved={tcc_preserved}",
        final_sig.log_tag()
    );

    Ok(MacosLocalUpdateInstallOutcome::InstalledWithLocalSigning { tcc_preserved })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn 应准确区分临时签名_本机证书与官方developer_id() {
        let adhoc = parse_code_signature(
            "Executable=/Applications/Work Review.app/Contents/MacOS/Work_Review\nSignature=adhoc\nTeamIdentifier=not set\nCDHash=a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f80910\n",
            "designated => cdhash H\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f80910\"\n",
        );
        assert_eq!(adhoc.kind, CodeSignatureKind::AdHoc);
        assert!(adhoc.is_ad_hoc());
        assert_eq!(
            adhoc.cd_hash.as_deref(),
            Some("a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f80910")
        );

        let local = parse_code_signature(
            "Authority=Work Review Local Signer\nTeamIdentifier=not set\nCDHash=0123456789abcdef0123456789abcdef01234567\n",
            "designated => identifier \"com.workreview.app\" and certificate root = H\"0123456789abcdef0123456789abcdef01234567\"\n",
        );
        assert_eq!(local.kind, CodeSignatureKind::LocalCertificate);
        assert_eq!(
            local.leaf_authority.as_deref(),
            Some(LOCAL_SIGNER_COMMON_NAME)
        );
        assert_eq!(
            local.designated_root_sha1.as_deref(),
            Some("0123456789ABCDEF0123456789ABCDEF01234567")
        );

        let dev_id = parse_code_signature(
            "Authority=Developer ID Application: Example Studio (ABCDE12345)\nAuthority=Developer ID Certification Authority\nTeamIdentifier=ABCDE12345\n",
            "designated => identifier \"com.workreview.app\" and anchor apple generic\n",
        );
        assert_eq!(dev_id.kind, CodeSignatureKind::DeveloperId);
        assert_eq!(dev_id.team_identifier.as_deref(), Some("ABCDE12345"));

        // 缺少 TeamIdentifier 的伪造 Developer ID 必须识别为 Unknown
        let fake_dev_id = parse_code_signature(
            "Authority=Developer ID Application: Fake\nTeamIdentifier=not set\n",
            "",
        );
        assert_eq!(fake_dev_id.kind, CodeSignatureKind::Unknown);
    }

    #[test]
    fn 应正确解析钥匙串身份列表与证书指纹并过滤无效条目() {
        let security_out = r#"
  1) 0123456789ABCDEF0123456789ABCDEF01234567 "Work Review Local Signer"
  2) FEDCBA9876543210FEDCBA9876543210FEDCBA98 "Work Review Local Signer" (CSSMERR_TP_NOT_TRUSTED)
  3) AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA "Apple Development: Test (TEAM123456)"
     2 valid identities found
"#;
        let ids = parse_signing_identities(security_out);
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0].sha1, "0123456789ABCDEF0123456789ABCDEF01234567");
        assert_eq!(ids[0].name, LOCAL_SIGNER_COMMON_NAME);
        assert_eq!(ids[1].sha1, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");

        assert_eq!(
            parse_certificate_sha1_from_openssl(
                "SHA1 Fingerprint=01:23:45:67:89:ab:cd:ef:01:23:45:67:89:ab:cd:ef:01:23:45:67\n"
            )
            .as_deref(),
            Some("0123456789ABCDEF0123456789ABCDEF01234567")
        );

        let find_cert_out =
            "SHA-1 hash: 0123456789abcdef0123456789abcdef01234567\nSHA-1 hash: invalid\n";
        assert_eq!(
            parse_certificate_sha1s_from_find_cert(find_cert_out),
            vec!["0123456789ABCDEF0123456789ABCDEF01234567".to_string()]
        );

        assert_eq!(
            parse_login_keychain_path("    \"/Users/demo/Library/Keychains/login.keychain-db\"\n")
                .as_deref(),
            Some("/Users/demo/Library/Keychains/login.keychain-db")
        );
    }

    #[test]
    fn developer_id_应严格防降级且不被本机证书覆写() {
        let dev_a = CodeSignatureInfo {
            kind: CodeSignatureKind::DeveloperId,
            leaf_authority: Some("Developer ID Application: A".to_string()),
            team_identifier: Some("TEAMAAAAAA".to_string()),
            cd_hash: None,
            designated_root_sha1: None,
        };
        let dev_b = CodeSignatureInfo {
            team_identifier: Some("TEAMBBBBBB".to_string()),
            ..dev_a.clone()
        };
        let adhoc = CodeSignatureInfo {
            kind: CodeSignatureKind::AdHoc,
            leaf_authority: None,
            team_identifier: None,
            cd_hash: Some("0123456789abcdef0123456789abcdef01234567".to_string()),
            designated_root_sha1: None,
        };
        let local = CodeSignatureInfo {
            kind: CodeSignatureKind::LocalCertificate,
            leaf_authority: Some(LOCAL_SIGNER_COMMON_NAME.to_string()),
            team_identifier: None,
            cd_hash: None,
            designated_root_sha1: Some("1111111111111111111111111111111111111111".to_string()),
        };

        assert!(validate_update_signature(&dev_a, &dev_a));
        assert!(!validate_update_signature(&dev_a, &dev_b));
        assert!(!validate_update_signature(&dev_a, &adhoc));
        assert!(validate_update_signature(&local, &adhoc));
        assert!(validate_update_signature(&adhoc, &dev_a));

        let ids = vec![SigningIdentity {
            sha1: "1111111111111111111111111111111111111111".to_string(),
            name: LOCAL_SIGNER_COMMON_NAME.to_string(),
        }];
        // 官方 Developer ID 新包绝不被本机证书覆写
        assert!(resign_identity_candidates(&local, &dev_a, &ids).is_empty());
        // 本机证书更新官方 ad-hoc 包时，优先精确匹配当前根证书 SHA-1
        let ids_two = vec![
            SigningIdentity {
                sha1: "2222222222222222222222222222222222222222".to_string(),
                name: LOCAL_SIGNER_COMMON_NAME.to_string(),
            },
            ids[0].clone(),
        ];
        let picked = resign_identity_candidates(&local, &adhoc, &ids_two);
        assert_eq!(picked[0].sha1, "1111111111111111111111111111111111111111");
    }

    #[test]
    fn tcc_重置决策应仅在签名指纹一致时保留权限() {
        let local_a = CodeSignatureInfo {
            kind: CodeSignatureKind::LocalCertificate,
            leaf_authority: Some(LOCAL_SIGNER_COMMON_NAME.to_string()),
            team_identifier: None,
            cd_hash: None,
            designated_root_sha1: Some("1111111111111111111111111111111111111111".to_string()),
        };
        let local_b = CodeSignatureInfo {
            designated_root_sha1: Some("2222222222222222222222222222222222222222".to_string()),
            ..local_a.clone()
        };
        let adhoc = CodeSignatureInfo {
            kind: CodeSignatureKind::AdHoc,
            leaf_authority: None,
            team_identifier: None,
            cd_hash: None,
            designated_root_sha1: None,
        };

        assert!(!should_reset_tcc_after_replace(&local_a, &local_a));
        assert!(should_reset_tcc_after_replace(&local_a, &local_b));
        assert!(should_reset_tcc_after_replace(&adhoc, &local_a));
        assert!(should_reset_tcc_after_replace(&local_a, &adhoc));
    }

    #[test]
    fn 可替换路径检查应排除只读挂载卷_转译沙盒与非app路径() {
        assert!(
            is_self_replaceable_bundle_path(Path::new("/Applications/Work Review.app")).is_ok()
        );
        assert_eq!(
            is_self_replaceable_bundle_path(Path::new("/Volumes/Work Review/Work Review.app")),
            Err("readonly_volume")
        );
        assert_eq!(
            is_self_replaceable_bundle_path(Path::new(
                "/private/var/folders/xx/AppTranslocation/ABC/d/Work Review.app"
            )),
            Err("translocated")
        );
        assert_eq!(
            is_self_replaceable_bundle_path(Path::new("/Users/demo/target/debug/work-review")),
            Err("not_app_bundle")
        );
    }

    fn build_test_tar_gz(build: impl FnOnce(&mut tar::Builder<GzEncoder<Vec<u8>>>)) -> Vec<u8> {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = tar::Builder::new(encoder);
        build(&mut builder);
        builder.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn tar_gz_安全解压应接受合法app包并拒绝路径穿越与越界符号链接() {
        // 1. 合法 .app.tar.gz
        let valid_bytes = build_test_tar_gz(|builder| {
            let mut header = tar::Header::new_gnu();
            let content = b"plist-data";
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(
                    &mut header,
                    "Work Review.app/Contents/Info.plist",
                    &content[..],
                )
                .unwrap();
        });
        let tmp = tempfile::tempdir().unwrap();
        let app_dir = extract_macos_app_from_tar_gz(&valid_bytes, tmp.path()).unwrap();
        assert_eq!(app_dir, tmp.path().join("Work Review.app"));
        assert!(app_dir.join("Contents/Info.plist").is_file());

        // 2. 拒绝非 .app 顶层文件
        let bad_top = build_test_tar_gz(|builder| {
            let mut header = tar::Header::new_gnu();
            let content = b"evil";
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "evil.txt", &content[..])
                .unwrap();
        });
        let tmp2 = tempfile::tempdir().unwrap();
        assert!(extract_macos_app_from_tar_gz(&bad_top, tmp2.path()).is_err());

        // 3. 拒绝越界符号链接
        let bad_symlink = build_test_tar_gz(|builder| {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            header.set_cksum();
            builder
                .append_link(
                    &mut header,
                    "Work Review.app/Contents/escape",
                    "../../../etc/passwd",
                )
                .unwrap();
        });
        let tmp3 = tempfile::tempdir().unwrap();
        assert!(extract_macos_app_from_tar_gz(&bad_symlink, tmp3.path()).is_err());

        // 4. 直接校验路径穿越拦截函数
        assert!(validate_archive_rel_path(Path::new("../escape")).is_err());
        assert!(validate_archive_rel_path(Path::new("/abs/path")).is_err());
        let mut raw_tar = Vec::new();
        {
            let mut enc = GzEncoder::new(&mut raw_tar, Compression::default());
            enc.write_all(b"not-a-tar").unwrap();
            enc.finish().unwrap();
        }
        let tmp4 = tempfile::tempdir().unwrap();
        assert!(extract_macos_app_from_tar_gz(&raw_tar, tmp4.path()).is_err());
    }

    #[test]
    fn 应正确识别用户取消_首选本机证书优先级_稳定签名与兜底entitlements() {
        let unknown = CodeSignatureInfo::unknown();
        assert_eq!(unknown.kind, CodeSignatureKind::Unknown);
        assert!(!unknown.is_stable_certificate());

        let local = parse_code_signature(
            "Authority=Work Review Local Signer\nTeamIdentifier=not set\n",
            "",
        );
        assert!(local.is_stable_certificate());

        assert!(!is_user_cancelled_error(Some(0), "User canceled"));
        assert!(is_user_cancelled_error(Some(128), ""));
        assert!(is_user_cancelled_error(
            Some(1),
            "security: SecTrustSettingsSetTrustSettings: errSecUserCanceled"
        ));
        assert!(!is_user_cancelled_error(
            Some(1),
            "codesign: certificate revoked"
        ));

        let ids = vec![
            SigningIdentity {
                sha1: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
                name: "Apple Development: Dev (TEAM123456)".to_string(),
            },
            SigningIdentity {
                sha1: "1111111111111111111111111111111111111111".to_string(),
                name: LOCAL_SIGNER_COMMON_NAME.to_string(),
            },
            SigningIdentity {
                sha1: "2222222222222222222222222222222222222222".to_string(),
                name: LOCAL_SIGNER_COMMON_NAME.to_string(),
            },
            SigningIdentity {
                sha1: "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB".to_string(),
                name: "Unrelated Self-Signed".to_string(),
            },
        ];
        let ordered = preferred_local_identity_candidates(
            &ids,
            Some("2222222222222222222222222222222222222222"),
        );
        assert_eq!(
            ordered
                .iter()
                .map(|id| id.sha1.as_str())
                .collect::<Vec<_>>(),
            vec![
                "2222222222222222222222222222222222222222",
                "1111111111111111111111111111111111111111",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ]
        );

        let custom_plist = b"<plist version=\"1.0\"><dict><key>test</key><true/></dict></plist>";
        assert_eq!(resolve_entitlements_xml(Some(custom_plist)), custom_plist);

        let fallback_plist = resolve_entitlements_xml(Some(b"not-a-plist"));
        let fallback_text = String::from_utf8(fallback_plist).unwrap();
        assert!(fallback_text.contains("<plist"));
        assert!(fallback_text.contains("<dict"));
    }
}
