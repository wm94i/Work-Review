//! Auto-extracted from the historical `commands.rs`. Behavior unchanged.

use crate::AppState;
use reqwest::Url;
use semver::Version;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::UpdaterExt;
use work_review_core::error::AppError;

const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/wm94i/Work-Review/releases/latest";

const GITHUB_LATEST_RELEASE_PAGE: &str = "https://github.com/wm94i/Work-Review/releases/latest";
const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/wm94i/Work-Review/releases?per_page=100";

const UPDATE_STATUS_EVENT: &str = "update-status";

const GITHUB_RELEASE_URL_PREFIX: &str = "https://github.com/wm94i/Work-Review/releases/";
const GITHUB_RAW_RELEASE_NOTES_BASE: &str = "https://raw.githubusercontent.com/wm94i/Work-Review";

const UPDATER_JSON_ENDPOINTS: &[&str] = &[
    "https://github.com/wm94i/Work-Review/releases/latest/download/updater.json",
    "https://gh-proxy.com/https://github.com/wm94i/Work-Review/releases/latest/download/updater-ghp.json",
    "https://gh-proxy.cn/https://github.com/wm94i/Work-Review/releases/latest/download/updater-ghproxy.json",
];

// 仅用于检查更新（发现版本与说明）时的只读兜底镜像；安装校验锚点只信任官方 github.com / api.github.com。
const GITHUB_API_MIRROR_PREFIXES: &[&str] = &["https://gh-proxy.com/"];

const DEFAULT_UPDATE_CHECK_INTERVAL_HOURS: u64 = 24;

const UPDATE_REQUEST_TIMEOUT_SECS: u64 = 35;

const UPDATE_CONNECT_TIMEOUT_SECS: u64 = 12;

const LOCALIZED_NOTES_TIMEOUT_SECS: u64 = 6;

const MAX_LOCALIZED_NOTES_BYTES: usize = 256 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GithubUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub auto_update_ready: bool,
    pub prerelease: bool,
    pub release_url: String,
    pub body: Option<String>,
    pub source: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GithubUpdateInstallResult {
    pub updated: bool,
    pub available: bool,
    pub version: Option<String>,
    pub source: Option<String>,
    pub message: String,
    pub attempted_sources: Vec<String>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
struct GithubUpdateStatusPayload {
    stage: String,
    message: String,
    source: Option<String>,
    version: Option<String>,
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    percent: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    pub auto_check: bool,
    #[serde(default)]
    pub include_prerelease: bool,
    pub last_check_time: u64,
    #[serde(default = "default_update_check_interval")]
    pub check_interval_hours: u64,
}

#[derive(Deserialize, Debug)]
struct GithubReleaseResponse {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

#[derive(Deserialize, Debug)]
struct GithubReleaseAsset {
    browser_download_url: String,
    digest: Option<String>,
}

struct UpdateManifest {
    current_version: String,
    version: String,
    body: Option<String>,
    download_url: Url,
    signature: String,
    raw_json: serde_json::Value,
}

struct InstallableUpdateCandidate {
    info: GithubUpdateInfo,
    download_url: Option<Url>,
    from_official_manifest: bool,
    signature: Option<String>,
    raw_json: Option<serde_json::Value>,
}

#[async_trait::async_trait]
trait UpdateCheckNetwork: Sync {
    async fn check_manifest(&self, endpoint: Url) -> Result<Option<UpdateManifest>, String>;
    async fn fetch_releases(
        &self,
        endpoint: &str,
        list: bool,
    ) -> Result<Vec<GithubReleaseResponse>, AppError>;
    async fn fetch_localized_notes(&self, _version: &str, _lang: &str) -> Option<String> {
        None
    }
}

struct GithubUpdateNetwork<'a>(&'a AppHandle);

#[async_trait::async_trait]
impl UpdateCheckNetwork for GithubUpdateNetwork<'_> {
    async fn check_manifest(&self, endpoint: Url) -> Result<Option<UpdateManifest>, String> {
        check_updater_endpoint_with_direct_fallback(self.0, endpoint)
            .await
            .map(|update| {
                update.map(|update| UpdateManifest {
                    current_version: update.current_version,
                    version: update.version,
                    body: update.body,
                    download_url: update.download_url,
                    signature: update.signature,
                    raw_json: update.raw_json,
                })
            })
    }

    async fn fetch_releases(
        &self,
        endpoint: &str,
        list: bool,
    ) -> Result<Vec<GithubReleaseResponse>, AppError> {
        if list {
            fetch_github_json_with_direct_fallback(endpoint).await
        } else {
            fetch_github_json_with_direct_fallback::<GithubReleaseResponse>(endpoint)
                .await
                .map(|release| vec![release])
        }
    }

    async fn fetch_localized_notes(&self, version: &str, lang: &str) -> Option<String> {
        fetch_localized_release_notes_text(version, lang).await
    }
}

fn is_official_github_updater_endpoint(endpoint: &str) -> bool {
    endpoint.starts_with(GITHUB_RELEASE_URL_PREFIX)
}

fn localized_notes_lang(locale: Option<&str>) -> Option<&'static str> {
    let raw = locale?.trim().to_ascii_lowercase();
    if raw.starts_with("zh-tw") || raw.starts_with("zh-hk") {
        return Some("tw");
    }
    if raw.starts_with("en") || raw.starts_with("ar") {
        return Some("en");
    }
    None
}

fn extract_localized_manifest_notes(raw_json: &serde_json::Value, lang: &str) -> Option<String> {
    let field = match lang {
        "en" => "notes_en",
        "tw" => "notes_tw",
        _ => return None,
    };
    raw_json
        .get(field)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToString::to_string)
}

async fn fetch_text_with_direct_fallback(url: &str, timeout_secs: u64) -> Option<String> {
    let build_client = |no_proxy: bool| {
        let mut builder = reqwest::Client::builder()
            .user_agent("WorkReview-Updater")
            .timeout(Duration::from_secs(timeout_secs))
            .connect_timeout(Duration::from_secs(timeout_secs));
        if no_proxy {
            builder = builder.no_proxy();
        }
        builder.build().ok()
    };

    let first = build_client(false)?.get(url).send().await;
    let resp = match first {
        Ok(resp) => resp,
        Err(err) if should_retry_direct_without_proxy(&err) => {
            build_client(true)?.get(url).send().await.ok()?
        }
        Err(_) => return None,
    };
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_LOCALIZED_NOTES_BYTES {
        return None;
    }
    let text = String::from_utf8(bytes.to_vec()).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

async fn fetch_localized_release_notes_text(version: &str, lang: &str) -> Option<String> {
    let normalized = normalize_version(version);
    Version::parse(normalized).ok()?;
    if lang != "en" && lang != "tw" {
        return None;
    }
    let official_url = format!(
        "{GITHUB_RAW_RELEASE_NOTES_BASE}/v{normalized}/docs/release-notes/v{normalized}-{lang}.md"
    );
    if let Some(text) =
        fetch_text_with_direct_fallback(&official_url, LOCALIZED_NOTES_TIMEOUT_SECS).await
    {
        return Some(text);
    }
    for prefix in GITHUB_API_MIRROR_PREFIXES {
        let mirror_url = format!("{prefix}{official_url}");
        if let Some(text) =
            fetch_text_with_direct_fallback(&mirror_url, LOCALIZED_NOTES_TIMEOUT_SECS).await
        {
            return Some(text);
        }
    }
    None
}

async fn apply_localized_notes(
    network: &impl UpdateCheckNetwork,
    info: &mut GithubUpdateInfo,
    manifest_raw: Option<&serde_json::Value>,
    locale: Option<&str>,
) {
    if !info.available {
        return;
    }
    let Some(lang) = localized_notes_lang(locale) else {
        return;
    };
    if let Some(notes) = manifest_raw.and_then(|raw| extract_localized_manifest_notes(raw, lang)) {
        info.body = Some(notes);
        return;
    }
    if let Some(notes) = network
        .fetch_localized_notes(&info.latest_version, lang)
        .await
    {
        info.body = Some(notes);
    }
}

fn default_update_check_interval() -> u64 {
    DEFAULT_UPDATE_CHECK_INTERVAL_HOURS
}

fn update_source_label(endpoint: &str) -> String {
    Url::parse(endpoint)
        .ok()
        .and_then(|url| url.host_str().map(|host| host.to_string()))
        .unwrap_or_else(|| endpoint.to_string())
}

fn build_versioned_updater_endpoint(endpoint: &str, version: &str) -> Option<String> {
    let normalized_version = normalize_version(version);
    Version::parse(normalized_version).ok()?;

    endpoint.contains("releases/latest/download/").then(|| {
        endpoint.replacen(
            "releases/latest/download/",
            &format!("releases/download/v{normalized_version}/"),
            1,
        )
    })
}

fn build_updater_manifest_candidates(
    endpoint: &str,
    expected_version: Option<&str>,
) -> Vec<String> {
    // 确认过的版本只读对应 tag，不能在下载时悄悄回退到另一个 Latest。
    match expected_version {
        Some(version) => build_versioned_updater_endpoint(endpoint, version)
            .into_iter()
            .collect(),
        None => vec![endpoint.to_string()],
    }
}

fn update_asset_matches_manifest(asset: &Url, manifest: &str, version: &str) -> bool {
    let manifest =
        build_versioned_updater_endpoint(manifest, version).unwrap_or_else(|| manifest.to_string());
    let Some((directory, _)) = manifest.rsplit_once('/') else {
        return false;
    };
    asset
        .as_str()
        .strip_prefix(&format!("{directory}/"))
        .is_some_and(|filename| {
            !filename.is_empty()
                && !filename.contains('/')
                && !filename.to_ascii_lowercase().contains("%2f")
                && !filename.to_ascii_lowercase().contains("%5c")
        })
}

fn trusted_asset_digest<'a>(
    release: &'a GithubReleaseResponse,
    asset_url: &Url,
) -> Option<&'a str> {
    let mut official_url = asset_url.as_str();
    for prefix in ["https://gh-proxy.cn/", "https://gh-proxy.com/"] {
        if let Some(url) = official_url.strip_prefix(prefix) {
            official_url = url;
            break;
        }
    }
    release
        .assets
        .iter()
        .find(|asset| asset.browser_download_url == official_url)
        .and_then(|asset| asset.digest.as_deref())
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn verify_asset_digest(bytes: &[u8], expected: &str) -> Result<(), AppError> {
    if !hex::encode(Sha256::digest(bytes)).eq_ignore_ascii_case(expected) {
        return Err(AppError::Unknown(
            "安装包与 GitHub 官方版本摘要不符，已拒绝安装".to_string(),
        ));
    }
    Ok(())
}

fn build_update_http_client(no_proxy: bool) -> Result<reqwest::Client, AppError> {
    let mut builder = reqwest::Client::builder()
        .user_agent("WorkReview-Updater")
        .timeout(Duration::from_secs(UPDATE_REQUEST_TIMEOUT_SECS))
        .connect_timeout(Duration::from_secs(UPDATE_CONNECT_TIMEOUT_SECS));
    if no_proxy {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| AppError::Unknown(format!("创建更新检查客户端失败: {e}")))
}

fn is_connect_error_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("connection refused")
        || lower.contains("error trying to connect")
        || lower.contains("tcp connect error")
        || lower.contains("proxy connect")
        || lower.contains("os error 61")
        || lower.contains("os error 10061")
}

fn should_retry_direct_without_proxy(error: &reqwest::Error) -> bool {
    error.is_connect() || is_connect_error_message(&error.to_string())
}

fn build_github_api_mirror_urls(official_url: &str) -> Vec<String> {
    if !official_url.starts_with("https://api.github.com/repos/wm94i/Work-Review/") {
        return Vec::new();
    }
    GITHUB_API_MIRROR_PREFIXES
        .iter()
        .map(|prefix| format!("{prefix}{official_url}"))
        .collect()
}

fn canonical_official_release_url(html_url: &str, normalized_version: &str) -> String {
    let canonical = format!("{GITHUB_RELEASE_URL_PREFIX}tag/v{normalized_version}");
    let alt_without_v = format!("{GITHUB_RELEASE_URL_PREFIX}tag/{normalized_version}");
    let trimmed = html_url.trim();
    if trimmed == canonical || trimmed == alt_without_v {
        return trimmed.to_string();
    }
    canonical
}

/// 请求指定 GitHub API URL 并解析 JSON；若默认网络/系统代理出现连接拒绝（如本机残留失效代理），
/// 自动对同一官方/目标 URL 以 `.no_proxy()` 直连重试一次，不改变目标域名与 TLS 校验。
async fn fetch_github_json_with_direct_fallback<T: DeserializeOwned>(
    url: &str,
) -> Result<T, AppError> {
    let first_attempt = build_update_http_client(false)?
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await;

    let response = match first_attempt {
        Ok(resp) => resp,
        Err(first_err) if should_retry_direct_without_proxy(&first_err) => {
            log::warn!(
                "默认网络/代理连接更新接口失败 ({url})，尝试绕过系统代理直连重试: {first_err}"
            );
            build_update_http_client(true)?
                .get(url)
                .header(reqwest::header::ACCEPT, "application/vnd.github+json")
                .send()
                .await?
        }
        Err(first_err) => return Err(first_err.into()),
    };

    Ok(response.error_for_status()?.json::<T>().await?)
}

/// 仅用于检查更新（发现版本号与说明）：先尝试官方 api.github.com（含直连重试），
/// 若官方 API 仍不可达再降级到只读镜像发现版本；返回的 `bool` 标记官方 API 是否可达。
async fn fetch_releases_for_discovery(
    network: &impl UpdateCheckNetwork,
    official_endpoint: &str,
    include_prerelease: bool,
) -> Result<(Vec<GithubReleaseResponse>, bool), AppError> {
    // 测试版查询最近 100 个发行版；正式版查询 latest。
    let official_result = network
        .fetch_releases(official_endpoint, include_prerelease)
        .await;

    match official_result {
        Ok(releases) => Ok((releases, true)),
        Err(official_err) => {
            for mirror_url in build_github_api_mirror_urls(official_endpoint) {
                log::warn!(
                    "官方 GitHub API 检查更新失败，尝试只读镜像发现版本 ({mirror_url}): {official_err}"
                );
                let mirror_result = network
                    .fetch_releases(&mirror_url, include_prerelease)
                    .await;
                if let Ok(releases) = mirror_result {
                    return Ok((releases, false));
                }
            }
            Err(official_err)
        }
    }
}

fn updater_client_config(
    no_proxy: bool,
    read_timeout: Duration,
) -> tauri_plugin_updater::OnBeforeRequest {
    Arc::new(move |client| {
        // 插件下载时会重建客户端，只保留此回调；限制无数据进展时间而非总下载时长。
        let client = client
            .connect_timeout(Duration::from_secs(UPDATE_CONNECT_TIMEOUT_SECS))
            .read_timeout(read_timeout)
            .user_agent("WorkReview-Updater");
        if no_proxy {
            client.no_proxy()
        } else {
            client
        }
    })
}

async fn run_updater_check_once(
    app: &AppHandle,
    endpoint_url: Url,
    no_proxy: bool,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let configure_client =
        updater_client_config(no_proxy, Duration::from_secs(UPDATE_REQUEST_TIMEOUT_SECS));
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint_url])
        .map(|builder| {
            builder
                .timeout(Duration::from_secs(UPDATE_REQUEST_TIMEOUT_SECS))
                .configure_client(move |client| configure_client(client))
        })
        .and_then(|builder| builder.build())
        .map_err(|error| format!("构建更新器失败: {error}"))?;

    match updater.check().await {
        Ok(found) => Ok(found),
        Err(error) => Err(error.to_string()),
    }
}

async fn check_updater_endpoint_with_direct_fallback(
    app: &AppHandle,
    endpoint_url: Url,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    match run_updater_check_once(app, endpoint_url.clone(), false).await {
        Ok(found) => Ok(found),
        Err(err_text) if is_connect_error_message(&err_text) => {
            log::warn!(
                "默认网络/代理连接更新源失败 ({endpoint_url})，尝试绕过代理直连重试: {err_text}"
            );
            run_updater_check_once(app, endpoint_url, true).await
        }
        Err(err_text) => Err(err_text),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_update_status(
    app: &AppHandle,
    stage: &str,
    message: impl Into<String>,
    source: Option<String>,
    version: Option<String>,
    downloaded_bytes: Option<u64>,
    total_bytes: Option<u64>,
    percent: Option<u64>,
) {
    let _ = app.emit(
        UPDATE_STATUS_EVENT,
        GithubUpdateStatusPayload {
            stage: stage.to_string(),
            message: message.into(),
            source,
            version,
            downloaded_bytes,
            total_bytes,
            percent,
        },
    );
}

async fn check_installable_update(
    network: &impl UpdateCheckNetwork,
    expected_version: Option<&str>,
    include_prerelease: bool,
) -> Option<InstallableUpdateCandidate> {
    check_installable_update_from_endpoints(
        network,
        UPDATER_JSON_ENDPOINTS,
        expected_version,
        include_prerelease,
    )
    .await
}

async fn check_installable_update_from_endpoints(
    network: &impl UpdateCheckNetwork,
    endpoints: &[&str],
    expected_version: Option<&str>,
    include_prerelease: bool,
) -> Option<InstallableUpdateCandidate> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let mut last_failure = None;
    let mut no_update_source = None;

    for endpoint in endpoints {
        let source_label = update_source_label(endpoint);
        for manifest_endpoint in build_updater_manifest_candidates(endpoint, expected_version) {
            let endpoint_url = match Url::parse(&manifest_endpoint) {
                Ok(url) => url,
                Err(error) => {
                    last_failure = Some(format!("{source_label}: 解析更新源失败: {error}"));
                    continue;
                }
            };

            match network.check_manifest(endpoint_url).await {
                Ok(Some(update)) => {
                    if !is_update_allowed(
                        &current_version,
                        &update.version,
                        include_prerelease,
                        expected_version,
                    ) || !update_asset_matches_manifest(
                        &update.download_url,
                        &manifest_endpoint,
                        &update.version,
                    ) {
                        last_failure = Some(format!(
                            "{source_label}: 更新版本或包地址不符合所选渠道或目标"
                        ));
                        continue;
                    }
                    let from_official_manifest =
                        is_official_github_updater_endpoint(&manifest_endpoint);
                    return Some(InstallableUpdateCandidate {
                        info: GithubUpdateInfo {
                            current_version: update.current_version,
                            prerelease: parse_release_version(&update.version)
                                .is_some_and(|version| !version.pre.is_empty()),
                            release_url: format!(
                                "https://github.com/wm94i/Work-Review/releases/tag/v{}",
                                update.version
                            ),
                            latest_version: update.version,
                            available: true,
                            // 清单成功不代表可安装，必须再确认官方目标版本或官方直连签名锚点。
                            auto_update_ready: false,
                            body: update.body,
                            source: Some(source_label),
                        },
                        download_url: Some(update.download_url),
                        from_official_manifest,
                        signature: Some(update.signature),
                        raw_json: Some(update.raw_json),
                    });
                }
                Ok(None) if expected_version.is_none() => {
                    no_update_source = Some(source_label.clone());
                }
                Ok(None) => {
                    last_failure = Some(format!("{source_label}: 目标版本没有可安装更新包"));
                }
                Err(error) => {
                    last_failure = Some(format!("{source_label}: 检查可安装更新失败: {error}"));
                }
            }
        }
    }

    if let Some(source) = no_update_source {
        return Some(InstallableUpdateCandidate {
            info: GithubUpdateInfo {
                prerelease: parse_release_version(&current_version)
                    .is_some_and(|version| !version.pre.is_empty()),
                current_version: current_version.clone(),
                latest_version: current_version,
                available: false,
                auto_update_ready: false,
                release_url: GITHUB_LATEST_RELEASE_PAGE.to_string(),
                body: None,
                source: Some(source),
            },
            download_url: None,
            from_official_manifest: false,
            signature: None,
            raw_json: None,
        });
    }

    if let Some(failure) = last_failure {
        log::warn!("安装型更新检查未找到目标更新: {failure}");
    }

    None
}

async fn check_official_manifest_only(
    network: &impl UpdateCheckNetwork,
    expected_version: &str,
    include_prerelease: bool,
) -> Option<InstallableUpdateCandidate> {
    check_installable_update_from_endpoints(
        network,
        &UPDATER_JSON_ENDPOINTS[..1],
        Some(expected_version),
        include_prerelease,
    )
    .await
    .filter(|candidate| {
        candidate.info.available
            && candidate.from_official_manifest
            && candidate
                .signature
                .as_deref()
                .is_some_and(|sig| !sig.trim().is_empty())
    })
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            include_prerelease: false,
            last_check_time: 0,
            check_interval_hours: DEFAULT_UPDATE_CHECK_INTERVAL_HOURS,
        }
    }
}

fn normalize_version(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

fn parse_release_version(version: &str) -> Option<Version> {
    Version::parse(normalize_version(version)).ok()
}

fn is_update_allowed(
    current: &str,
    candidate: &str,
    include_prerelease: bool,
    expected: Option<&str>,
) -> bool {
    let (Some(current), Some(candidate)) = (
        parse_release_version(current),
        parse_release_version(candidate),
    ) else {
        return false;
    };
    (include_prerelease || candidate.pre.is_empty())
        && candidate.cmp_precedence(&current) == Ordering::Greater
        && expected.is_none_or(|expected| {
            parse_release_version(expected).is_some_and(|version| version == candidate)
        })
}

fn release_matches_update(
    release: &GithubReleaseResponse,
    expected: &str,
    include_prerelease: bool,
) -> bool {
    !release.draft
        && (include_prerelease || !release.prerelease)
        && parse_release_version(expected).is_some_and(|version| {
            (include_prerelease || version.pre.is_empty())
                && parse_release_version(&release.tag_name).as_ref() == Some(&version)
        })
}

// 只接收从官方 HTTPS API 获得的 release；镜像发现结果不得进入此信任判定。
fn confirm_candidate_readiness(
    mut candidate: InstallableUpdateCandidate,
    trusted_release: &GithubReleaseResponse,
    include_prerelease: bool,
) -> GithubUpdateInfo {
    if release_matches_update(
        trusted_release,
        &candidate.info.latest_version,
        include_prerelease,
    ) {
        candidate.info.prerelease |= trusted_release.prerelease;
        candidate.info.auto_update_ready = candidate.info.available
            && candidate
                .download_url
                .as_ref()
                .is_some_and(|url| trusted_asset_digest(trusted_release, url).is_some());
    }
    candidate.info
}

fn select_release(
    releases: &[GithubReleaseResponse],
    include_prerelease: bool,
) -> Option<&GithubReleaseResponse> {
    releases
        .iter()
        .filter_map(|release| {
            let version = parse_release_version(&release.tag_name)?;
            if release.draft
                || (!include_prerelease && (release.prerelease || !version.pre.is_empty()))
            {
                return None;
            }
            Some((release, version))
        })
        .max_by(|(_, left), (_, right)| left.cmp_precedence(right))
        .map(|(release, _)| release)
}

fn update_settings_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("update_settings.json")
}

fn load_update_settings_from_dir(data_dir: &Path) -> Result<UpdateSettings, AppError> {
    let settings_path = update_settings_path(data_dir);

    if !settings_path.exists() {
        return Ok(UpdateSettings::default());
    }

    let content = std::fs::read_to_string(&settings_path)
        .map_err(|e| AppError::Unknown(format!("读取更新设置失败: {e}")))?;

    serde_json::from_str(&content).map_err(|e| AppError::Unknown(format!("解析更新设置失败: {e}")))
}

fn save_update_settings_to_dir(data_dir: &Path, settings: &UpdateSettings) -> Result<(), AppError> {
    let settings_path = update_settings_path(data_dir);
    let content = serde_json::to_string_pretty(settings)
        .map_err(|e| AppError::Unknown(format!("序列化更新设置失败: {e}")))?;

    std::fs::write(&settings_path, content)
        .map_err(|e| AppError::Unknown(format!("保存更新设置失败: {e}")))?;

    Ok(())
}

fn should_check_for_updates(settings: &UpdateSettings) -> bool {
    if !settings.auto_check {
        return false;
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let interval_hours = if settings.check_interval_hours > 0 {
        settings.check_interval_hours
    } else {
        DEFAULT_UPDATE_CHECK_INTERVAL_HOURS
    };
    let elapsed_hours = now.saturating_sub(settings.last_check_time) / 3600;

    elapsed_hours >= interval_hours
}

/// 获取更新检查设置
#[tauri::command]
pub async fn get_update_settings(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<UpdateSettings, AppError> {
    let data_dir = {
        let state = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        state.data_dir.clone()
    };

    load_update_settings_from_dir(&data_dir)
}

/// 保存更新检查设置
#[tauri::command]
pub async fn save_update_settings(
    settings: UpdateSettings,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<(), AppError> {
    let data_dir = {
        let state = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        state.data_dir.clone()
    };

    save_update_settings_to_dir(&data_dir, &settings)
}

/// 判断当前是否应自动检查更新
#[tauri::command]
pub async fn should_check_updates(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<bool, AppError> {
    let data_dir = {
        let state = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        state.data_dir.clone()
    };
    let settings = load_update_settings_from_dir(&data_dir)?;

    Ok(should_check_for_updates(&settings))
}

/// 更新时间检查时间戳
#[tauri::command]
pub async fn update_last_check_time(
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<(), AppError> {
    let data_dir = {
        let state = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        state.data_dir.clone()
    };
    let mut settings = load_update_settings_from_dir(&data_dir)?;
    settings.last_check_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    save_update_settings_to_dir(&data_dir, &settings)
}

#[tauri::command]
pub async fn quit_app_for_update(app: AppHandle) -> Result<(), AppError> {
    app.exit(0);
    Ok(())
}

fn ensure_installer_update_allowed(portable_mode: bool) -> Result<(), AppError> {
    if portable_mode {
        return Err(AppError::Config(
            "便携模式不运行安装版更新器，请从发布页下载新版便携 ZIP，完全退出后替换 EXE 并保留 Data 目录".to_string(),
        ));
    }
    Ok(())
}

/// 正式版优先检查安装清单；测试版需本机启用，并按 SemVer 选择已发布的候选。
#[tauri::command]
pub async fn check_github_update(
    locale: Option<String>,
    app: AppHandle,
    state: State<'_, Arc<Mutex<AppState>>>,
) -> Result<GithubUpdateInfo, AppError> {
    let (data_dir, config_locale) = {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        (guard.data_dir.clone(), guard.config.locale.clone())
    };
    let settings = load_update_settings_from_dir(&data_dir)?;
    let portable_mode = crate::data_dir::is_portable_mode()?;
    let effective_locale = locale
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(config_locale.as_str());
    check_github_update_with_network(
        &GithubUpdateNetwork(&app),
        settings.include_prerelease,
        portable_mode,
        Some(effective_locale),
    )
    .await
}

async fn check_github_update_with_network(
    network: &impl UpdateCheckNetwork,
    include_prerelease: bool,
    portable_mode: bool,
    locale: Option<&str>,
) -> Result<GithubUpdateInfo, AppError> {
    let installer_allowed = ensure_installer_update_allowed(portable_mode).is_ok();
    if installer_allowed && !include_prerelease {
        if let Some(mut candidate) = check_installable_update(network, None, false).await {
            if !candidate.info.available {
                return Ok(candidate.info);
            }
            let manifest_raw = candidate.raw_json.clone();
            // 快速路径只请求一次目标 tag，不再请求 latest，也不将只读 API 镜像当作信任来源。
            let trusted_release_url = format!(
                "https://api.github.com/repos/wm94i/Work-Review/releases/tags/v{}",
                normalize_version(&candidate.info.latest_version)
            );
            let mut info = match network.fetch_releases(&trusted_release_url, false).await {
                Ok(releases) => {
                    if let Some(release) = releases.first() {
                        confirm_candidate_readiness(candidate, release, false)
                    } else {
                        candidate.info
                    }
                }
                Err(error) => {
                    // 官方 api.github.com 限流/不可达时：若清单本身直连自官方 github.com 且含有效 Minisign 签名，
                    // 可直接作为官方 HTTPS 信任锚点；镜像清单仍严格降级手动。
                    if candidate.from_official_manifest
                        && candidate
                            .signature
                            .as_deref()
                            .is_some_and(|sig| !sig.trim().is_empty())
                    {
                        log::warn!(
                            "官方 api.github.com 校验暂不可用（将使用官方 github.com 清单签名作为信任锚点）: {error}"
                        );
                        candidate.info.auto_update_ready = true;
                    } else {
                        log::warn!("官方目标版本校验不可用，降级手动更新: {error}");
                    }
                    candidate.info
                }
            };
            apply_localized_notes(network, &mut info, manifest_raw.as_ref(), locale).await;
            return Ok(info);
        }
    }

    let endpoint = if include_prerelease {
        GITHUB_RELEASES_API
    } else {
        GITHUB_LATEST_RELEASE_API
    };
    let (releases, official_api_reachable) =
        fetch_releases_for_discovery(network, endpoint, include_prerelease).await?;
    let release = select_release(&releases, include_prerelease)
        .ok_or_else(|| AppError::Unknown("未找到符合所选更新渠道的已发布版本".to_string()))?;
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let latest_version = normalize_version(&release.tag_name).to_string();
    let release_url = canonical_official_release_url(&release.html_url, &latest_version);
    let available = is_update_allowed(&current_version, &latest_version, include_prerelease, None);
    // 复用已获得的官方 release 及其资产摘要；若官方 api.github.com 限流但可直连官方 github.com 获取目标 tag 清单，
    // 同样以官方 HTTPS 清单签名作为信任锚点（绝不信任仅镜像返回的清单）。
    if available && installer_allowed {
        if official_api_reachable {
            if let Some(candidate) =
                check_installable_update(network, Some(&latest_version), include_prerelease).await
            {
                let manifest_raw = candidate.raw_json.clone();
                let mut info = confirm_candidate_readiness(candidate, release, include_prerelease);
                apply_localized_notes(network, &mut info, manifest_raw.as_ref(), locale).await;
                return Ok(info);
            }
        } else if let Some(mut candidate) =
            check_official_manifest_only(network, &latest_version, include_prerelease).await
        {
            let manifest_raw = candidate.raw_json.clone();
            candidate.info.prerelease |= release.prerelease;
            candidate.info.auto_update_ready = true;
            let mut info = candidate.info;
            apply_localized_notes(network, &mut info, manifest_raw.as_ref(), locale).await;
            return Ok(info);
        }
    }

    let mut info = GithubUpdateInfo {
        current_version,
        prerelease: release.prerelease
            || parse_release_version(&latest_version)
                .is_some_and(|version| !version.pre.is_empty()),
        latest_version,
        available,
        auto_update_ready: false,
        release_url,
        body: release.body.clone(),
        source: Some(
            if portable_mode {
                "portable-release-api"
            } else if !official_api_reachable {
                "github-release-mirror"
            } else {
                "github-release-api"
            }
            .to_string(),
        ),
    };
    apply_localized_notes(network, &mut info, None, locale).await;
    Ok(info)
}

enum TrustedInstallAnchor {
    ApiRelease(GithubReleaseResponse),
    OfficialManifestSignature(String),
}

/// 逐个尝试更新源进行在线更新，避免某个代理只返回 updater.json 但下载失败时直接中断。
#[tauri::command]
pub async fn download_and_install_github_update(
    app: AppHandle,
    state: State<'_, Arc<Mutex<AppState>>>,
    expected_version: Option<String>,
) -> Result<GithubUpdateInstallResult, AppError> {
    ensure_installer_update_allowed(crate::data_dir::is_portable_mode()?)?;
    let data_dir = state
        .lock()
        .map_err(|e| AppError::Unknown(e.to_string()))?
        .data_dir
        .clone();
    let settings = load_update_settings_from_dir(&data_dir)?;
    let expected = expected_version
        .as_deref()
        .ok_or_else(|| AppError::Unknown("必须先检查并确认目标更新版本".to_string()))?;
    if !is_update_allowed(
        env!("CARGO_PKG_VERSION"),
        expected,
        settings.include_prerelease,
        None,
    ) {
        return Err(AppError::Unknown(
            "目标版本不是新版本，或未启用接收测试版".to_string(),
        ));
    }
    // 镜像提供的有效旧签名不能证明目标版本；优先使用官方 api.github.com 摘要，
    // 若官方 API 遭遇限流/不可达，回退直连官方 github.com 目标 tag 的 updater.json 获取官方签名锚点。
    let trusted_release_url = format!(
        "https://api.github.com/repos/wm94i/Work-Review/releases/tags/v{}",
        normalize_version(expected)
    );
    let trusted_anchor = match fetch_github_json_with_direct_fallback::<GithubReleaseResponse>(
        &trusted_release_url,
    )
    .await
    {
        Ok(trusted_release) => {
            if !release_matches_update(&trusted_release, expected, settings.include_prerelease) {
                return Err(AppError::Unknown(
                    "官方发行版与确认版本或渠道不符".to_string(),
                ));
            }
            TrustedInstallAnchor::ApiRelease(trusted_release)
        }
        Err(api_err) => {
            log::warn!(
                "官方 api.github.com 校验失败，尝试直连官方 github.com 清单建立信任锚点: {api_err}"
            );
            let official_manifest_url = build_versioned_updater_endpoint(
                UPDATER_JSON_ENDPOINTS[0],
                expected,
            )
            .ok_or_else(|| {
                AppError::Unknown("目标版本号格式无效，无法构造官方更新清单地址".to_string())
            })?;
            let parsed_url = Url::parse(&official_manifest_url)
                .map_err(|e| AppError::Unknown(format!("解析官方更新清单地址失败: {e}")))?;
            let official_update = check_updater_endpoint_with_direct_fallback(&app, parsed_url)
                .await
                .map_err(|e| {
                    AppError::Unknown(format!(
                        "无法连接 GitHub 官方接口或官方清单完成安全校验（API: {api_err}；清单: {e}）"
                    ))
                })?
                .ok_or_else(|| {
                    AppError::Unknown("官方更新清单未返回适用于当前平台的可安装更新包".to_string())
                })?;
            if !is_update_allowed(
                env!("CARGO_PKG_VERSION"),
                &official_update.version,
                settings.include_prerelease,
                Some(expected),
            ) || !update_asset_matches_manifest(
                &official_update.download_url,
                &official_manifest_url,
                expected,
            ) || official_update.signature.trim().is_empty()
            {
                return Err(AppError::Unknown(
                    "官方更新清单返回的版本、包地址或签名与确认目标不符".to_string(),
                ));
            }
            TrustedInstallAnchor::OfficialManifestSignature(official_update.signature)
        }
    };
    let mut attempted_sources = Vec::new();
    let mut failures = Vec::new();

    for endpoint in UPDATER_JSON_ENDPOINTS {
        let source_label = update_source_label(endpoint);
        attempted_sources.push(source_label.clone());

        emit_update_status(
            &app,
            "checking",
            format!("正在检查更新源 {source_label}..."),
            Some(source_label.clone()),
            expected_version.clone(),
            None,
            None,
            None,
        );

        let manifest_candidates =
            build_updater_manifest_candidates(endpoint, expected_version.as_deref());

        let mut update = None;
        let mut last_check_error = None;

        for manifest_endpoint in manifest_candidates {
            let endpoint_url = Url::parse(&manifest_endpoint).map_err(|e| {
                AppError::Unknown(format!("解析更新源失败 ({manifest_endpoint}): {e}"))
            })?;

            match check_updater_endpoint_with_direct_fallback(&app, endpoint_url).await {
                Ok(Some(found_update)) => {
                    if !is_update_allowed(
                        env!("CARGO_PKG_VERSION"),
                        &found_update.version,
                        settings.include_prerelease,
                        Some(expected),
                    ) || !update_asset_matches_manifest(
                        &found_update.download_url,
                        &manifest_endpoint,
                        expected,
                    ) {
                        last_check_error = Some(format!(
                            "{source_label}: 返回版本 {} 与确认版本 {} 或所选渠道不符",
                            found_update.version, expected
                        ));
                        continue;
                    }
                    update = Some(found_update);
                    last_check_error = None;
                    break;
                }
                Ok(None) => {
                    last_check_error = Some(format!("{source_label}: 未返回可安装的更新包"));
                }
                Err(error) => {
                    last_check_error = Some(format!("{source_label}: 检查更新失败: {error}"));
                }
            }
        }

        let Some(update) = update else {
            if let Some(error) = last_check_error {
                failures.push(error);
            } else {
                failures.push(format!("{source_label}: 未返回可安装的更新包"));
            }
            continue;
        };

        let expected_digest = match &trusted_anchor {
            TrustedInstallAnchor::ApiRelease(trusted_release) => {
                let Some(digest) = trusted_asset_digest(trusted_release, &update.download_url)
                else {
                    failures.push(format!(
                        "{source_label}: 缺少 GitHub 官方 SHA-256 校验信息，已拒绝安装"
                    ));
                    continue;
                };
                Some(digest)
            }
            TrustedInstallAnchor::OfficialManifestSignature(official_signature) => {
                if update.signature.trim() != official_signature.trim() {
                    failures.push(format!(
                        "{source_label}: 镜像签名与 GitHub 官方清单签名不符，已拒绝安装"
                    ));
                    continue;
                }
                None
            }
        };

        emit_update_status(
            &app,
            "found",
            format!(
                "发现新版本 {}，准备从 {source_label} 下载...",
                update.version
            ),
            Some(source_label.clone()),
            Some(update.version.clone()),
            None,
            None,
            None,
        );

        let progress_app = app.clone();
        let progress_source = source_label.clone();
        let progress_version = update.version.clone();
        let mut downloaded_bytes = 0_u64;

        let downloaded = update
            .download(
                move |chunk_length, total_bytes| {
                    downloaded_bytes += chunk_length as u64;
                    let percent = total_bytes.and_then(|total| {
                        downloaded_bytes
                            .saturating_mul(100)
                            .checked_div(total)
                            .map(|percent| percent.min(100))
                    });

                    let message = if let Some(percent) = percent {
                        format!("正在下载更新 {percent}%（{progress_source}）")
                    } else {
                        let mb = ((downloaded_bytes as f64) / 1024.0 / 1024.0).max(0.1);
                        format!("正在下载更新 {mb:.1} MB（{progress_source}）")
                    };

                    emit_update_status(
                        &progress_app,
                        "downloading",
                        message,
                        Some(progress_source.clone()),
                        Some(progress_version.clone()),
                        Some(downloaded_bytes),
                        total_bytes,
                        percent,
                    );
                },
                || {},
            )
            .await;
        let installed = match downloaded {
            Ok(bytes) => {
                let digest_check = match expected_digest {
                    Some(digest) => verify_asset_digest(&bytes, digest),
                    None => Ok(()),
                };
                match digest_check {
                    Ok(()) => {
                        emit_update_status(
                            &app,
                            "installing",
                            format!("下载及校验完成，正在安装（{source_label}）..."),
                            Some(source_label.clone()),
                            Some(update.version.clone()),
                            None,
                            None,
                            Some(100),
                        );

                        #[cfg(target_os = "macos")]
                        {
                            let bundle_id = app.config().identifier.clone();
                            let version_for_install = update.version.clone();
                            match tokio::task::spawn_blocking(move || {
                                let outcome =
                                    crate::macos_signing::try_install_macos_update_with_local_signing(
                                        &bytes,
                                        &version_for_install,
                                        &bundle_id,
                                    );
                                (outcome, bytes)
                            })
                            .await
                            {
                                Ok((
                                    Ok(
                                        crate::macos_signing::MacosLocalUpdateInstallOutcome::InstalledWithLocalSigning { .. },
                                    ),
                                    _bytes,
                                )) => Ok(()),
                                Ok((
                                    Ok(
                                        crate::macos_signing::MacosLocalUpdateInstallOutcome::FallbackToDefaultInstaller,
                                    ),
                                    bytes,
                                )) => update
                                    .install(bytes)
                                    .map_err(|error| AppError::Unknown(error.to_string())),
                                Ok((Err(error), _bytes)) => Err(error),
                                Err(error) => {
                                    Err(AppError::Unknown(format!("macOS 更新安装任务异常: {error}")))
                                }
                            }
                        }

                        #[cfg(not(target_os = "macos"))]
                        {
                            update
                                .install(bytes)
                                .map_err(|error| AppError::Unknown(error.to_string()))
                        }
                    }
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(AppError::Unknown(error.to_string())),
        };
        match installed {
            Ok(()) => {
                emit_update_status(
                    &app,
                    "completed",
                    format!("更新安装完成，来源 {source_label}"),
                    Some(source_label.clone()),
                    Some(update.version.clone()),
                    None,
                    None,
                    Some(100),
                );

                return Ok(GithubUpdateInstallResult {
                    updated: true,
                    available: true,
                    version: Some(update.version),
                    source: Some(source_label),
                    message: "在线更新已完成".to_string(),
                    attempted_sources,
                });
            }
            Err(error) => {
                failures.push(format!("{source_label}: 下载或安装失败: {error}"));
                emit_update_status(
                    &app,
                    "retrying",
                    format!("源 {source_label} 更新失败，准备尝试下一个源..."),
                    Some(source_label),
                    Some(update.version.clone()),
                    None,
                    None,
                    None,
                );
            }
        }
    }

    let message = if failures.is_empty() {
        if let Some(expected) = expected_version.as_deref() {
            format!("未找到可用于版本 {expected} 的在线更新源")
        } else {
            "当前未发现可安装的在线更新".to_string()
        }
    } else {
        format!("在线更新失败，已尝试全部更新源：{}", failures.join("；"))
    };

    emit_update_status(
        &app,
        "failed",
        message.clone(),
        None,
        expected_version.clone(),
        None,
        None,
        None,
    );

    Err(AppError::Unknown(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    enum NetworkStep {
        Manifest(String, Result<Option<UpdateManifest>, String>),
        Releases(String, bool, Result<serde_json::Value, String>),
        LocalizedNotes(String, String, Option<String>),
    }

    struct MockUpdateNetwork(Mutex<VecDeque<NetworkStep>>);

    impl MockUpdateNetwork {
        fn new(steps: impl IntoIterator<Item = NetworkStep>) -> Self {
            Self(Mutex::new(steps.into_iter().collect()))
        }

        fn assert_finished(&self) {
            assert!(self.0.lock().unwrap().is_empty(), "存在未执行的网络请求");
        }
    }

    #[async_trait::async_trait]
    impl UpdateCheckNetwork for MockUpdateNetwork {
        async fn check_manifest(&self, endpoint: Url) -> Result<Option<UpdateManifest>, String> {
            match self.0.lock().unwrap().pop_front().expect("多余的清单请求") {
                NetworkStep::Manifest(expected, result) => {
                    assert_eq!(endpoint.as_str(), expected);
                    result
                }
                _ => panic!("预期非清单请求却收到了清单请求"),
            }
        }

        async fn fetch_releases(
            &self,
            endpoint: &str,
            list: bool,
        ) -> Result<Vec<GithubReleaseResponse>, AppError> {
            match self.0.lock().unwrap().pop_front().expect("多余的 API 请求") {
                NetworkStep::Releases(expected, expected_list, result) => {
                    assert_eq!(endpoint, expected);
                    assert_eq!(list, expected_list);
                    let json = result.map_err(AppError::Unknown)?;
                    if list {
                        Ok(serde_json::from_value(json).unwrap())
                    } else {
                        Ok(vec![serde_json::from_value(json).unwrap()])
                    }
                }
                _ => panic!("预期非 API 请求却收到了 API 请求"),
            }
        }

        async fn fetch_localized_notes(&self, version: &str, lang: &str) -> Option<String> {
            let mut queue = self.0.lock().unwrap();
            if matches!(queue.front(), Some(NetworkStep::LocalizedNotes(_, _, _))) {
                match queue.pop_front().unwrap() {
                    NetworkStep::LocalizedNotes(expected_version, expected_lang, result) => {
                        assert_eq!(version, expected_version);
                        assert_eq!(lang, expected_lang);
                        return result;
                    }
                    _ => unreachable!(),
                }
            }
            None
        }
    }

    fn manifest_step_with_raw(
        endpoint: &str,
        version: &str,
        raw_json: serde_json::Value,
    ) -> NetworkStep {
        let pinned = build_versioned_updater_endpoint(endpoint, version)
            .unwrap_or_else(|| endpoint.to_string());
        let (directory, _) = pinned.rsplit_once('/').unwrap();
        NetworkStep::Manifest(
            endpoint.to_string(),
            Ok(Some(UpdateManifest {
                current_version: env!("CARGO_PKG_VERSION").to_string(),
                version: version.to_string(),
                body: Some("synthetic manifest notes".to_string()),
                download_url: Url::parse(&format!("{directory}/setup.exe")).unwrap(),
                signature: "synthetic-official-minisign".to_string(),
                raw_json,
            })),
        )
    }

    fn manifest_step(endpoint: &str, version: &str) -> NetworkStep {
        manifest_step_with_raw(endpoint, version, serde_json::json!({}))
    }

    fn manifest_failure(endpoint: &str) -> NetworkStep {
        NetworkStep::Manifest(endpoint.to_string(), Err("network unavailable".to_string()))
    }

    fn api_step(endpoint: &str, list: bool, json: serde_json::Value) -> NetworkStep {
        NetworkStep::Releases(endpoint.to_string(), list, Ok(json))
    }

    fn api_failure(endpoint: &str, list: bool, message: &str) -> NetworkStep {
        NetworkStep::Releases(endpoint.to_string(), list, Err(message.to_string()))
    }

    fn trusted_tag_endpoint(version: &str) -> String {
        format!("https://api.github.com/repos/wm94i/Work-Review/releases/tags/v{version}")
    }

    fn release_json(version: &str) -> serde_json::Value {
        serde_json::json!({
            "tag_name": format!("v{version}"),
            "html_url": format!("{GITHUB_RELEASE_URL_PREFIX}tag/v{version}"),
            "body": "synthetic official release notes",
            "draft": false,
            "prerelease": version.contains('-'),
            "assets": [{
                "browser_download_url": format!("{GITHUB_RELEASE_URL_PREFIX}download/v{version}/setup.exe"),
                "digest": format!("sha256:{}", hex::encode(Sha256::digest(b"synthetic package"))),
            }],
        })
    }

    #[tokio::test]
    async fn 官方api限流时直连官方清单仍可自动更新而仅镜像清单必须降级手动() {
        for source in 0..UPDATER_JSON_ENDPOINTS.len() {
            let expected_ready =
                is_official_github_updater_endpoint(UPDATER_JSON_ENDPOINTS[source]);
            for error in [
                "network unavailable",
                "HTTP 403 rate limit",
                "HTTP 429 rate limit",
            ] {
                let mut steps: Vec<_> = UPDATER_JSON_ENDPOINTS[..source]
                    .iter()
                    .map(|endpoint| manifest_failure(endpoint))
                    .collect();
                steps.push(manifest_step(UPDATER_JSON_ENDPOINTS[source], "99.1.0"));
                steps.push(api_failure(&trusted_tag_endpoint("99.1.0"), false, error));
                let network = MockUpdateNetwork::new(steps);

                let info = check_github_update_with_network(&network, false, false, None)
                    .await
                    .unwrap();
                assert!(info.available);
                assert_eq!(info.auto_update_ready, expected_ready);
                assert_eq!(info.latest_version, "99.1.0");
                assert_eq!(
                    info.release_url,
                    format!("{GITHUB_RELEASE_URL_PREFIX}tag/v99.1.0")
                );
                assert_eq!(info.body.as_deref(), Some("synthetic manifest notes"));
                network.assert_finished();
            }
        }
    }

    #[tokio::test]
    async fn 正式官方或代理清单与官方目标摘要均就绪才可自动安装且只请求一次api() {
        for source in 0..UPDATER_JSON_ENDPOINTS.len() {
            let mut steps: Vec<_> = UPDATER_JSON_ENDPOINTS[..source]
                .iter()
                .map(|endpoint| manifest_failure(endpoint))
                .collect();
            steps.push(manifest_step(UPDATER_JSON_ENDPOINTS[source], "99.1.0"));
            steps.push(api_step(
                &trusted_tag_endpoint("99.1.0"),
                false,
                release_json("99.1.0"),
            ));
            let network = MockUpdateNetwork::new(steps);

            let info = check_github_update_with_network(&network, false, false, None)
                .await
                .unwrap();
            assert!(info.available && info.auto_update_ready);
            assert!(!info.prerelease);
            assert_eq!(info.latest_version, "99.1.0");
            assert_eq!(
                info.source,
                Some(update_source_label(UPDATER_JSON_ENDPOINTS[source]))
            );
            network.assert_finished();
        }
    }

    #[tokio::test]
    async fn 官方api可达也不能接受错版草稿预发布或缺失不匹配摘要() {
        let valid = release_json("99.1.0");
        let mut invalid = Vec::new();
        for (key, value) in [
            ("tag_name", serde_json::json!("v99.2.0")),
            ("draft", serde_json::json!(true)),
            ("prerelease", serde_json::json!(true)),
            ("assets", serde_json::json!([])),
        ] {
            let mut json = valid.clone();
            json[key] = value;
            invalid.push(json);
        }
        for digest in [serde_json::Value::Null, serde_json::json!("sha256:invalid")] {
            let mut json = valid.clone();
            json["assets"][0]["digest"] = digest;
            invalid.push(json);
        }
        let mut wrong_asset = valid;
        wrong_asset["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://github.com/wm94i/Work-Review/releases/download/v99.0.0/setup.exe"
        );
        invalid.push(wrong_asset);

        for json in invalid {
            let network = MockUpdateNetwork::new([
                manifest_step(UPDATER_JSON_ENDPOINTS[0], "99.1.0"),
                api_step(&trusted_tag_endpoint("99.1.0"), false, json),
            ]);
            let info = check_github_update_with_network(&network, false, false, None)
                .await
                .unwrap();
            assert!(info.available);
            assert!(!info.auto_update_ready);
            assert_eq!(info.latest_version, "99.1.0");
            network.assert_finished();
        }
    }

    #[tokio::test]
    async fn 正式渠道拒绝清单中的rc并继续检查代理正式版() {
        let network = MockUpdateNetwork::new([
            manifest_step(UPDATER_JSON_ENDPOINTS[0], "99.2.0-rc.1"),
            manifest_step(UPDATER_JSON_ENDPOINTS[1], "99.1.0"),
            api_step(
                &trusted_tag_endpoint("99.1.0"),
                false,
                release_json("99.1.0"),
            ),
        ]);
        let info = check_github_update_with_network(&network, false, false, None)
            .await
            .unwrap();
        assert!(info.auto_update_ready);
        assert!(!info.prerelease);
        assert_eq!(info.latest_version, "99.1.0");
        network.assert_finished();
    }

    #[tokio::test]
    async fn 预发布选择最高semver并固定代理清单且复用官方列表摘要() {
        let version = "99.2.0-rc.10";
        let official =
            build_versioned_updater_endpoint(UPDATER_JSON_ENDPOINTS[0], version).unwrap();
        let mirror = build_versioned_updater_endpoint(UPDATER_JSON_ENDPOINTS[1], version).unwrap();
        let mut draft = release_json("100.0.0");
        draft["draft"] = serde_json::json!(true);
        let network = MockUpdateNetwork::new([
            api_step(
                GITHUB_RELEASES_API,
                true,
                serde_json::json!([
                    release_json("99.2.0-rc.3"),
                    draft,
                    release_json(version),
                    release_json("99.1.0"),
                ]),
            ),
            manifest_failure(&official),
            manifest_step(&mirror, version),
        ]);
        let info = check_github_update_with_network(&network, true, false, None)
            .await
            .unwrap();
        assert!(info.available && info.auto_update_ready && info.prerelease);
        assert_eq!(info.latest_version, version);
        assert_eq!(info.source.as_deref(), Some("gh-proxy.com"));
        network.assert_finished();
    }

    #[tokio::test]
    async fn 只读api镜像发现时若官方github清单不可达则绝不可获得自动安装权限() {
        for include_prerelease in [false, true] {
            let endpoint = if include_prerelease {
                GITHUB_RELEASES_API
            } else {
                GITHUB_LATEST_RELEASE_API
            };
            let version = if include_prerelease {
                "99.2.0-rc.1"
            } else {
                "99.1.0"
            };
            let mut json = release_json(version);
            json["html_url"] = serde_json::json!("https://untrusted.example/fake");
            let mut steps = Vec::new();
            if !include_prerelease {
                steps.extend(
                    UPDATER_JSON_ENDPOINTS
                        .iter()
                        .map(|endpoint| manifest_failure(endpoint)),
                );
            }
            steps.push(api_failure(
                endpoint,
                include_prerelease,
                "HTTP 403 rate limit",
            ));
            steps.push(api_step(
                &format!("https://gh-proxy.com/{endpoint}"),
                include_prerelease,
                if include_prerelease {
                    serde_json::json!([json])
                } else {
                    json
                },
            ));
            let pinned_official =
                build_versioned_updater_endpoint(UPDATER_JSON_ENDPOINTS[0], version).unwrap();
            steps.push(manifest_failure(&pinned_official));
            let network = MockUpdateNetwork::new(steps);
            let info = check_github_update_with_network(&network, include_prerelease, false, None)
                .await
                .unwrap();
            assert!(info.available);
            assert!(!info.auto_update_ready);
            assert_eq!(info.latest_version, version);
            assert_eq!(info.prerelease, include_prerelease);
            assert_eq!(info.source.as_deref(), Some("github-release-mirror"));
            assert_eq!(
                info.release_url,
                format!("{GITHUB_RELEASE_URL_PREFIX}tag/v{version}")
            );
            network.assert_finished();
        }
    }

    #[tokio::test]
    async fn 预发布通道官方api限流经镜像发现正式版后若官方github清单可达仍可一键更新() {
        let version = "99.1.0";
        let pinned_official =
            build_versioned_updater_endpoint(UPDATER_JSON_ENDPOINTS[0], version).unwrap();
        let network = MockUpdateNetwork::new([
            api_failure(GITHUB_RELEASES_API, true, "HTTP 403 rate limit"),
            api_step(
                &format!("https://gh-proxy.com/{GITHUB_RELEASES_API}"),
                true,
                serde_json::json!([release_json(version)]),
            ),
            manifest_step_with_raw(
                &pinned_official,
                version,
                serde_json::json!({
                    "notes_en": "# v99.1.0\n- English release note from manifest",
                    "notes_tw": "# v99.1.0\n- 繁體更新說明"
                }),
            ),
        ]);
        let info = check_github_update_with_network(&network, true, false, Some("en"))
            .await
            .unwrap();
        assert!(info.available && info.auto_update_ready);
        assert!(!info.prerelease);
        assert_eq!(info.source.as_deref(), Some("github.com"));
        assert_eq!(
            info.body.as_deref(),
            Some("# v99.1.0\n- English release note from manifest")
        );
        network.assert_finished();
    }

    #[tokio::test]
    async fn 历史版本清单缺少多语言字段时按当前界面语言拉取对应更新说明() {
        let version = "99.1.0";
        let network = MockUpdateNetwork::new([
            manifest_step(UPDATER_JSON_ENDPOINTS[0], version),
            api_step(&trusted_tag_endpoint(version), false, release_json(version)),
            NetworkStep::LocalizedNotes(
                version.to_string(),
                "tw".to_string(),
                Some("# v99.1.0\n- 繁體中文精選更新".to_string()),
            ),
        ]);
        let info = check_github_update_with_network(&network, false, false, Some("zh-TW"))
            .await
            .unwrap();
        assert!(info.available && info.auto_update_ready);
        assert_eq!(info.body.as_deref(), Some("# v99.1.0\n- 繁體中文精選更新"));
        network.assert_finished();
    }

    #[tokio::test]
    async fn 正式latest清单失败后可复用官方发现摘要检查固定tag清单() {
        let mut steps: Vec<_> = UPDATER_JSON_ENDPOINTS
            .iter()
            .map(|endpoint| manifest_failure(endpoint))
            .collect();
        steps.push(api_step(
            GITHUB_LATEST_RELEASE_API,
            false,
            release_json("99.1.0"),
        ));
        let pinned = build_versioned_updater_endpoint(UPDATER_JSON_ENDPOINTS[0], "99.1.0").unwrap();
        steps.push(manifest_step(&pinned, "99.1.0"));
        let network = MockUpdateNetwork::new(steps);
        let info = check_github_update_with_network(&network, false, false, None)
            .await
            .unwrap();
        assert!(info.available && info.auto_update_ready);
        assert_eq!(info.latest_version, "99.1.0");
        network.assert_finished();
    }

    #[tokio::test]
    async fn 预发布清单不得用其他版本冒充官方候选() {
        let version = "99.2.0-rc.10";
        let mut steps = vec![api_step(
            GITHUB_RELEASES_API,
            true,
            serde_json::json!([release_json(version)]),
        )];
        for endpoint in UPDATER_JSON_ENDPOINTS {
            let pinned = build_versioned_updater_endpoint(endpoint, version).unwrap();
            steps.push(manifest_step(&pinned, "99.2.0-rc.3"));
        }
        let network = MockUpdateNetwork::new(steps);
        let info = check_github_update_with_network(&network, true, false, None)
            .await
            .unwrap();
        assert!(info.available && info.prerelease);
        assert!(!info.auto_update_ready);
        assert_eq!(info.latest_version, version);
        network.assert_finished();
    }

    #[tokio::test]
    async fn 无可安装更新时不额外请求官方摘要() {
        let network = MockUpdateNetwork::new(
            UPDATER_JSON_ENDPOINTS
                .iter()
                .map(|endpoint| NetworkStep::Manifest(endpoint.to_string(), Ok(None))),
        );
        let info = check_github_update_with_network(&network, false, false, None)
            .await
            .unwrap();
        assert!(!info.available && !info.auto_update_ready);
        network.assert_finished();
    }

    #[tokio::test]
    async fn 便携版只发现版本即使官方摘要存在也不检查安装清单() {
        let network = MockUpdateNetwork::new([api_step(
            GITHUB_LATEST_RELEASE_API,
            false,
            release_json("99.1.0"),
        )]);
        let info = check_github_update_with_network(&network, false, true, None)
            .await
            .unwrap();
        assert!(info.available && !info.auto_update_ready);
        assert_eq!(info.source.as_deref(), Some("portable-release-api"));
        network.assert_finished();
    }

    #[test]
    fn 便携模式不得运行安装版更新器而普通安装不受影响() {
        let error = ensure_installer_update_allowed(true)
            .unwrap_err()
            .to_string();
        assert!(error.contains("ZIP"));
        assert!(error.contains("Data"));
        assert!(ensure_installer_update_allowed(false).is_ok());
    }

    #[test]
    fn 确认版本后更新清单必须固定到对应tag而非latest() {
        let candidates = build_updater_manifest_candidates(
            "https://github.com/wm94i/Work-Review/releases/latest/download/updater.json",
            Some("1.0.24"),
        );

        assert_eq!(
            candidates,
            vec![
                "https://github.com/wm94i/Work-Review/releases/download/v1.0.24/updater.json"
                    .to_string(),
            ]
        );
    }

    #[test]
    fn 更新清单候选应保留代理前缀并规范化版本号() {
        let candidates = build_updater_manifest_candidates(
            "https://gh-proxy.cn/https://github.com/wm94i/Work-Review/releases/latest/download/updater-ghproxy.json",
            Some("v1.0.24"),
        );

        assert_eq!(
            candidates,
            vec![
                "https://gh-proxy.cn/https://github.com/wm94i/Work-Review/releases/download/v1.0.24/updater-ghproxy.json"
                    .to_string(),
            ]
        );
    }

    #[test]
    fn 更新设置缺省不得开启测试版且应持久化选择() {
        let legacy: UpdateSettings = serde_json::from_str(
            r#"{"autoCheck":true,"lastCheckTime":123,"checkIntervalHours":24}"#,
        )
        .unwrap();
        assert!(!legacy.include_prerelease);
        assert!(!UpdateSettings::default().include_prerelease);
        let enabled = UpdateSettings {
            include_prerelease: true,
            ..legacy
        };
        let restored: UpdateSettings =
            serde_json::from_str(&serde_json::to_string(&enabled).unwrap()).unwrap();
        assert!(restored.include_prerelease);
        assert_eq!(restored.last_check_time, 123);
    }

    #[test]
    fn 版本比较必须区分rc序号正式版和构建元数据() {
        for (current, candidate, allowed) in [
            ("1.1.3", "1.1.3-rc.3", false),
            ("1.1.3", "1.1.2", false),
            ("1.1.3", "1.1.4-rc.1", true),
            ("1.1.3-rc.3", "1.1.3-rc.10", true),
            ("1.1.3-rc.10", "1.1.3-rc.3", false),
            ("1.1.3-rc.3", "1.1.3", true),
            ("1.1.3+old", "1.1.3+new", false),
            ("1.1.3", "1.1.4-rc.01", false),
            ("1.1.3", "nightly", false),
            ("unknown", "1.1.4", false),
        ] {
            assert_eq!(
                is_update_allowed(current, candidate, true, None),
                allowed,
                "{current} -> {candidate}"
            );
        }
    }

    #[test]
    fn 未开启测试版时检查和安装都应拒绝预发布() {
        assert!(!is_update_allowed("1.1.3", "1.1.4-rc.1", false, None));
        assert!(!is_update_allowed(
            "1.1.3",
            "1.1.4-rc.1",
            false,
            Some("1.1.4-rc.1")
        ));
        assert!(is_update_allowed("1.1.3-rc.3", "1.1.3", false, None));
    }

    #[test]
    fn 下载安装必须匹配确认版本且不可静默换成更高版本() {
        assert!(is_update_allowed("1.1.3", "1.1.4", false, Some("v1.1.4")));
        for candidate in ["1.1.3", "1.1.4-rc.3", "1.1.5"] {
            assert!(!is_update_allowed("1.1.3", candidate, true, Some("1.1.4")));
        }
    }

    #[test]
    fn 已确认rc应使用独立版本清单且拒绝无效版本路径() {
        let endpoint = UPDATER_JSON_ENDPOINTS[0];
        assert_eq!(
            build_updater_manifest_candidates(endpoint, Some("1.1.4-rc.3")),
            vec!["https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.3/updater.json"]
        );
        assert!(build_updater_manifest_candidates(endpoint, Some("../bad")).is_empty());
        assert_eq!(
            build_updater_manifest_candidates(endpoint, None),
            vec![endpoint]
        );
    }

    fn release(tag: &str, prerelease: bool, draft: bool) -> GithubReleaseResponse {
        GithubReleaseResponse {
            tag_name: tag.to_string(),
            html_url: String::new(),
            body: None,
            prerelease,
            draft,
            assets: Vec::new(),
        }
    }

    #[test]
    fn 测试版选择应按语义版本而非发布时间或rc字符串排序() {
        let releases = [
            release("v1.1.3-rc.10", true, false),
            release("v9.0.0", false, true),
            release("nightly", false, false),
            release("v1.1.3-rc.3", true, false),
            release("v1.1.2", false, false),
        ];
        assert_eq!(
            select_release(&releases, true).unwrap().tag_name,
            "v1.1.3-rc.10"
        );
        assert_eq!(select_release(&releases, false).unwrap().tag_name, "v1.1.2");
    }

    #[test]
    fn 同版本正式发布应优先于rc且不能伪造预发布标记绕过渠道() {
        let releases = [
            release("v1.1.3-rc.3", true, false),
            release("v1.1.3", false, false),
            release("v1.1.4-rc.1", false, false),
        ];
        assert_eq!(select_release(&releases, false).unwrap().tag_name, "v1.1.3");
        assert_eq!(
            select_release(&releases[..2], true).unwrap().tag_name,
            "v1.1.3"
        );
        assert_eq!(
            select_release(&releases, true).unwrap().tag_name,
            "v1.1.4-rc.1"
        );
        assert!(select_release(&[release("v1.1.4", true, false)], false).is_none());
    }

    #[test]
    fn 清单版本正确但包地址指向旧rc或其他来源时也必须拒绝() {
        let manifest = UPDATER_JSON_ENDPOINTS[0];
        for (url, allowed) in [
            ("https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/setup.exe", true),
            ("https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.3/setup.exe", false),
            ("https://github.com/other/repo/releases/download/v1.1.4-rc.10/setup.exe", false),
            ("http://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/setup.exe", false),
            ("https://example.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/setup.exe", false),
            ("https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/sub/setup.exe", false),
            ("https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/bad%2fname.exe", false),
        ] {
            assert_eq!(
                update_asset_matches_manifest(&Url::parse(url).unwrap(), manifest, "1.1.4-rc.10"),
                allowed,
                "{url}"
            );
        }
        let pinned_ghp =
            build_updater_manifest_candidates(UPDATER_JSON_ENDPOINTS[1], Some("1.1.4-rc.10"));
        assert!(update_asset_matches_manifest(
            &Url::parse("https://gh-proxy.com/https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/setup.exe").unwrap(),
            &pinned_ghp[0],
            "1.1.4-rc.10",
        ));
        let pinned_cn =
            build_updater_manifest_candidates(UPDATER_JSON_ENDPOINTS[2], Some("1.1.4-rc.10"));
        assert!(update_asset_matches_manifest(
            &Url::parse("https://gh-proxy.cn/https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.10/setup.exe").unwrap(),
            &pinned_cn[0],
            "1.1.4-rc.10",
        ));
    }

    #[test]
    fn 摘要只允许官方对应资产且代理不可另选旧包() {
        let bytes = b"new release package";
        let digest = hex::encode(Sha256::digest(bytes));
        let mut trusted = release("v1.1.4-rc.1", true, false);
        trusted.assets.push(GithubReleaseAsset {
            browser_download_url:
                "https://github.com/wm94i/Work-Review/releases/download/v1.1.4-rc.1/setup.exe"
                    .to_string(),
            digest: Some(format!("sha256:{digest}")),
        });
        for prefix in ["", "https://gh-proxy.cn/", "https://gh-proxy.com/"] {
            let url = Url::parse(&format!(
                "{prefix}{}",
                trusted.assets[0].browser_download_url
            ))
            .unwrap();
            assert_eq!(trusted_asset_digest(&trusted, &url), Some(digest.as_str()));
        }
        let other =
            Url::parse("https://github.com/wm94i/Work-Review/releases/download/v1.1.3/setup.exe")
                .unwrap();
        assert!(trusted_asset_digest(&trusted, &other).is_none());
    }

    #[test]
    fn 缺失或伪造格式的官方摘要不能跳过校验() {
        let url =
            Url::parse("https://github.com/wm94i/Work-Review/releases/download/v1.1.4/setup.exe")
                .unwrap();
        for digest in [
            None,
            Some("sha256:bad"),
            Some("sha1:1234"),
            Some("sha256:zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"),
        ] {
            let mut trusted = release("v1.1.4", false, false);
            trusted.assets.push(GithubReleaseAsset {
                browser_download_url: url.to_string(),
                digest: digest.map(str::to_string),
            });
            assert!(trusted_asset_digest(&trusted, &url).is_none());
        }
    }

    #[test]
    fn 正确版本路径及旧有效签名也不能替代官方目标包摘要() {
        let new_package = b"authentic new package";
        let old_package = b"authentic old package with an otherwise valid signature";
        let digest = hex::encode(Sha256::digest(new_package));
        assert!(verify_asset_digest(new_package, &digest).is_ok());
        assert!(verify_asset_digest(new_package, &digest.to_ascii_uppercase()).is_ok());
        assert!(verify_asset_digest(old_package, &digest).is_err());
        assert!(verify_asset_digest(b"", &digest).is_err());
    }

    #[test]
    fn 更新源应优先官方_github() {
        assert_eq!(
            UPDATER_JSON_ENDPOINTS.first().copied(),
            Some("https://github.com/wm94i/Work-Review/releases/latest/download/updater.json")
        );
    }

    #[test]
    fn 连接拒绝错误应触发绕过代理直连重试判定() {
        assert!(is_connect_error_message(
            "error sending request for url (https://api.github.com/...): error trying to connect: tcp connect error: Connection refused (os error 61)"
        ));
        assert!(is_connect_error_message(
            "tcp connect error: os error 10061"
        ));
        assert!(!is_connect_error_message(
            "HTTP status client error (403 Forbidden)"
        ));
        assert!(!is_connect_error_message(
            "HTTP status server error (503 Service Unavailable)"
        ));
    }

    #[test]
    fn 只读镜像发现仅接受官方仓库接口并强制规范发布页链接() {
        assert_eq!(
            build_github_api_mirror_urls(GITHUB_RELEASES_API),
            vec![format!("https://gh-proxy.com/{GITHUB_RELEASES_API}")]
        );
        assert!(build_github_api_mirror_urls("https://evil.example.com/releases").is_empty());

        assert_eq!(
            canonical_official_release_url(
                "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2",
                "1.2.2-rc.2"
            ),
            "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2"
        );
        assert_eq!(
            canonical_official_release_url("https://phishing.example.com/fake", "1.2.2-rc.2"),
            "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2"
        );
        assert_eq!(
            canonical_official_release_url(
                "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2 evil",
                "1.2.2-rc.2"
            ),
            "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2"
        );
        // 即使同域名，镜像篡改为其他版本或 latest/download 路径也必须被强制纠正为目标版本 tag 页
        assert_eq!(
            canonical_official_release_url(
                "https://github.com/wm94i/Work-Review/releases/latest",
                "1.2.2-rc.2"
            ),
            "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2"
        );
        assert_eq!(
            canonical_official_release_url(
                "https://github.com/wm94i/Work-Review/releases/tag/v1.0.0",
                "1.2.2-rc.2"
            ),
            "https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.2"
        );
    }
}
