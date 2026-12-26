use hmac::{Hmac, Mac};
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use work_review_core::config::{
    AppConfig, RemoteStorageConfig, RemoteStorageProvider, S3Config, WebDavConfig,
};
use work_review_core::error::{AppError, Result};

type HmacSha256 = Hmac<Sha256>;

/// 上传专用 HTTP 客户端：**禁止自动跟随重定向**。
/// 默认策略下 301/302/303 会把 PUT 静默降级为 GET（丢弃请求体），服务器对
/// GET 返回 200,代码误判"上传成功"而远端并没有文件——这是 WebDAV 配置
/// http→https 跳转、域名迁移等场景下"配置了却不生效"的头号原因。
/// 主流客户端（rclone 等）的做法一致：遇到重定向直接报错,让用户改填最终地址。
static UPLOAD_CLIENT: OnceLock<Client> = OnceLock::new();

fn upload_client() -> Result<&'static Client> {
    if let Some(client) = UPLOAD_CLIENT.get() {
        return Ok(client);
    }
    let built = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| AppError::Unknown(format!("初始化上传客户端失败: {e}")))?;
    Ok(UPLOAD_CLIENT.get_or_init(|| built))
}

type Authorize<'a> = &'a (dyn Fn() -> Result<()> + Sync);

/// WebDAV 建目录、等待上传许可、网络重试期间都可能撤销授权，PUT 前必须重新检查。
async fn send_with_one_retry(
    request: reqwest::RequestBuilder,
    authorize: Authorize<'_>,
) -> Result<reqwest::Response> {
    let retry = request.try_clone();
    authorize()?;
    let mut result = request.send().await;
    if let Some(retry) = retry {
        if result
            .as_ref()
            .map_or(true, |resp| resp.status().is_server_error())
        {
            log::warn!("远程上传请求失败，2 秒后重试一次");
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            authorize()?;
            result = retry.send().await;
        }
    }
    result.map_err(|e| AppError::Screenshot(format!("远程 PUT 请求失败: {}", e.without_url())))
}

/// 本进程内已确认存在的 WebDAV 目录缓存（MKCOL 成功或返回 405 视为已存在）。
/// 截图按天分目录，同一目录只需确认一次，不再每张截图逐级重发 MKCOL；
/// 若远端目录被外部删除，后续 PUT 会以 409 等状态失败并由补传机制兜底，
/// 进程重启后缓存自然重建。
static ENSURED_WEBDAV_DIRS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
/// 限制单进程 WebDAV 目录缓存条目数，防止跨年运行或配置切换后无界增长。
const MAX_ENSURED_WEBDAV_DIRS: usize = 512;
/// 限制后台远程截图上传并发数，防止弱网或服务端卡顿时堆积几十个带 3× 字节拷贝的上传任务。
static UPLOAD_SEMAPHORE: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
const MAX_CONCURRENT_UPLOADS: usize = 4;

fn ensured_webdav_dirs() -> &'static Mutex<HashSet<String>> {
    ENSURED_WEBDAV_DIRS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn upload_semaphore() -> &'static tokio::sync::Semaphore {
    UPLOAD_SEMAPHORE.get_or_init(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_UPLOADS))
}

pub(crate) fn clear_ensured_webdav_dirs_cache() {
    if let Some(cache) = ENSURED_WEBDAV_DIRS.get() {
        cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

// 归档路径可能在等待上传许可时被替换，必须先在维护锁内读取字节。
pub async fn upload_screenshot(
    config: &RemoteStorageConfig,
    local_path: &Path,
    relative_path: &str,
) -> Result<String> {
    let _permit = upload_semaphore()
        .acquire()
        .await
        .map_err(|_| AppError::Screenshot("远程上传并发限制器已关闭".to_string()))?;
    let client = upload_client()?;
    let file_bytes = tokio::fs::read(local_path)
        .await
        .map_err(|e| AppError::Screenshot(format!("读取截图文件失败: {e}")))?;

    upload_screenshot_body(client, config, &file_bytes, relative_path, &|| Ok(())).await
}

/// 指纹仅绑定目标、账号和采集时的隐私规则，不持久化密码或密钥。
pub(crate) fn screenshot_upload_scope(config: &AppConfig) -> Option<String> {
    let remote = &config.remote_storage;
    if !config.storage.screenshots_enabled {
        return None;
    }
    let target = match remote.provider {
        RemoteStorageProvider::None => return None,
        RemoteStorageProvider::S3 => {
            let s3 = &remote.s3;
            serde_json::json!([
                "s3",
                s3.endpoint,
                s3.bucket,
                s3.region,
                s3.path_prefix,
                s3.access_key
            ])
        }
        RemoteStorageProvider::WebDav => {
            let dav = &remote.webdav;
            serde_json::json!(["webdav", dav.url, dav.path_prefix, dav.username])
        }
    };
    let privacy = crate::commands::privacy_fingerprint(&config.privacy);
    Some(hex::encode(Sha256::digest(format!("{target}:{privacy}"))))
}

pub(crate) fn check_screenshot_upload(
    state: &crate::AppState,
    data_epoch: u64,
    activity_id: i64,
    config: &RemoteStorageConfig,
    relative_path: &str,
) -> Result<()> {
    use work_review_core::database::normalize_screenshot_relative_path;
    use work_review_core::privacy::PrivacyAction;
    let cancelled = || AppError::Screenshot("截图上传授权已失效".into());
    if state.is_data_maintenance
        || state.data_epoch != data_epoch
        || &state.config.remote_storage != config
    {
        return Err(cancelled());
    }
    let scope = screenshot_upload_scope(&state.config).ok_or_else(cancelled)?;
    let activity = state
        .database
        .pending_screenshot(activity_id, &scope)?
        .ok_or_else(cancelled)?;
    if normalize_screenshot_relative_path(&activity.screenshot_path).as_deref()
        != Some(relative_path)
        || state.privacy_filter.check_privacy_full(
            &activity.app_name,
            &activity.window_title,
            activity.browser_url.as_deref(),
        ) != PrivacyAction::Record
    {
        return Err(cancelled());
    }
    Ok(())
}

pub(crate) async fn upload_screenshot_bytes(
    state: &Mutex<crate::AppState>,
    data_epoch: u64,
    activity_id: i64,
    config: &RemoteStorageConfig,
    file_bytes: &[u8],
    relative_path: &str,
) -> Result<String> {
    let _permit = upload_semaphore()
        .acquire()
        .await
        .map_err(|_| AppError::Screenshot("远程上传并发限制器已关闭".to_string()))?;
    let path = work_review_core::database::normalize_screenshot_relative_path(relative_path)
        .ok_or_else(|| AppError::Screenshot("截图路径无效".into()))?;
    let authorize = || {
        let guard = state.lock().map_err(|e| AppError::Unknown(e.to_string()))?;
        check_screenshot_upload(&guard, data_epoch, activity_id, config, &path)
    };
    upload_screenshot_body(upload_client()?, config, file_bytes, &path, &authorize).await
}

async fn upload_screenshot_body(
    client: &Client,
    config: &RemoteStorageConfig,
    file_bytes: &[u8],
    relative_path: &str,
    authorize: Authorize<'_>,
) -> Result<String> {
    match config.provider {
        RemoteStorageProvider::S3 => {
            upload_s3(client, &config.s3, file_bytes, relative_path, authorize).await
        }
        RemoteStorageProvider::WebDav => {
            upload_webdav(client, &config.webdav, file_bytes, relative_path, authorize).await
        }
        RemoteStorageProvider::None => Err(AppError::Config("远程存储未配置".into())),
    }
}

// --- S3 (MinIO compatible) with hand-crafted SigV4 ---

async fn upload_s3(
    client: &Client,
    config: &S3Config,
    file_bytes: &[u8],
    relative_path: &str,
    authorize: Authorize<'_>,
) -> Result<String> {
    ensure_s3_endpoint_allowed(&config.endpoint)?;
    let endpoint = config.endpoint.trim_end_matches('/');
    let object_key = remote_object_path(&config.path_prefix, relative_path);

    let url = format!("{}/{}/{}", endpoint, config.bucket, object_key);
    let parsed =
        reqwest::Url::parse(&url).map_err(|e| AppError::Config(format!("S3 URL 解析失败: {e}")))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::Config("S3 endpoint 缺少 host".into()))?;
    let host_with_port = if let Some(port) = parsed.port() {
        format!("{host}:{port}")
    } else {
        host.to_string()
    };

    let now = chrono::Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();

    let payload_hash = hex::encode(Sha256::digest(file_bytes));
    // Content-Type 按扩展名推导；同时参与 SigV4 签名，签名与实际请求头必须一致
    let content_type = content_type_for_extension(&object_key);

    let canonical_uri = s3_canonical_uri(endpoint, &config.bucket, &object_key)?;
    let canonical_querystring = "";

    let canonical_headers = format!(
        "content-type:{content_type}\nhost:{host_with_port}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "content-type;host;x-amz-content-sha256;x-amz-date";

    let canonical_request = format!(
        "PUT\n{canonical_uri}\n{canonical_querystring}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let credential_scope = format!("{}/{}/s3/aws4_request", date_stamp, config.region);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{}\n{}",
        amz_date,
        credential_scope,
        hex::encode(Sha256::digest(canonical_request.as_bytes()))
    );

    let signing_key = derive_signing_key(&config.secret_key, &date_stamp, &config.region, "s3");
    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
        config.access_key, credential_scope, signed_headers, signature
    );

    // SigV4 签名有 15 分钟有效窗口，2 秒后的重试可安全重放同一签名请求
    let request = client
        .put(&url)
        .header("Content-Type", content_type)
        .header("Host", &host_with_port)
        .header("x-amz-content-sha256", &payload_hash)
        .header("x-amz-date", &amz_date)
        .header("Authorization", &authorization)
        .body(file_bytes.to_vec());
    let resp = send_with_one_retry(request, authorize).await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let body_preview = body.chars().take(500).collect::<String>();
        return Err(AppError::Screenshot(format!(
            "S3 PUT 返回 {status}: {body_preview}"
        )));
    }

    let public_url = public_url_or_fallback(config.public_url_base.as_deref(), &object_key, &url);

    Ok(public_url)
}

fn derive_signing_key(secret_key: &str, date_stamp: &str, region: &str, service: &str) -> Vec<u8> {
    let k_date = hmac_sha256(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    );
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    hmac_sha256(&k_service, b"aws4_request")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC can take key of any size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// 依据文件扩展名推导 Content-Type（截图上传目前只涉及 jpg/png）。
fn content_type_for_extension(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// 构造 S3 SigV4 `canonical_uri`：保留自定义 endpoint 的路径前缀（例如反代 `/minio`），
/// 再拼接编码后的 bucket 与 object_key，确保与实际 PUT URL 路径一致。
fn s3_canonical_uri(endpoint: &str, bucket: &str, object_key: &str) -> Result<String> {
    let parsed = reqwest::Url::parse(endpoint)
        .map_err(|e| AppError::Config(format!("S3 endpoint URL 解析失败: {e}")))?;
    let base_path = parsed.path().trim_matches('/');
    let encoded_bucket = url_encode_path(bucket.trim_matches('/'));
    let encoded_key = url_encode_path(object_key.trim_start_matches('/'));
    if base_path.is_empty() {
        Ok(format!("/{encoded_bucket}/{encoded_key}"))
    } else {
        let encoded_base = url_encode_path(base_path);
        Ok(format!("/{encoded_base}/{encoded_bucket}/{encoded_key}"))
    }
}

fn url_encode_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            segment
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~'
                    {
                        String::from(b as char)
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

// --- WebDAV ---

/// 判断主机名是否为本机/内网地址（NAS 等本地部署允许走 http）。
fn is_private_or_local_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.is_loopback(),
        };
    }
    false
}

/// 远程端点安全校验：远程端点必须使用 https，明文 http 仅允许本机/内网地址
/// （与模型端点策略一致），防止截图与凭据经明文链路发往远程服务器。
fn ensure_remote_endpoint_allowed(url: &str, service: &str) -> Result<()> {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Ok(());
    }
    let Some(rest) = lower.strip_prefix("http://") else {
        return Err(AppError::Config(format!(
            "{service} 地址必须以 http:// 或 https:// 开头"
        )));
    };

    // 提取主机名：截到 path/query/fragment 之前，剥离端口；IPv6 形如 [::1]:5005
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };

    if is_private_or_local_host(host) {
        return Ok(());
    }
    Err(AppError::Config(format!(
        "远程 {service} 端点必须使用 https（本机/内网地址除外）"
    )))
}

fn ensure_s3_endpoint_allowed(url: &str) -> Result<()> {
    ensure_remote_endpoint_allowed(url, "S3")
}

fn ensure_webdav_endpoint_allowed(url: &str) -> Result<()> {
    ensure_remote_endpoint_allowed(url, "WebDAV")
}

async fn upload_webdav(
    client: &Client,
    config: &WebDavConfig,
    file_bytes: &[u8],
    relative_path: &str,
    authorize: Authorize<'_>,
) -> Result<String> {
    ensure_webdav_endpoint_allowed(&config.url)?;
    let base = config.url.trim_end_matches('/');
    let object_path = remote_object_path(&config.path_prefix, relative_path);

    authorize()?;
    ensure_webdav_directories(
        client,
        base,
        &object_path,
        &config.username,
        &config.password,
    )
    .await?;

    let put_url = format!("{}/{}", base, object_path);
    let request = client
        .put(&put_url)
        .basic_auth(&config.username, Some(&config.password))
        .header("Content-Type", content_type_for_extension(&object_path))
        .body(file_bytes.to_vec());
    let resp = send_with_one_retry(request, authorize).await?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() && status != 201 && status != 204 {
        let body = resp.text().await.unwrap_or_default();
        let body_preview = body.chars().take(500).collect::<String>();
        return Err(AppError::Screenshot(format!(
            "WebDAV PUT 返回 {status}: {body_preview}"
        )));
    }

    let public_url =
        public_url_or_fallback(config.public_url_base.as_deref(), &object_path, &put_url);

    Ok(public_url)
}

pub const APP_CONFIG_OBJECT: &str = "work-review/app-config.json";

pub fn should_sync_app_config(config: &RemoteStorageConfig) -> bool {
    config.sync_app_config
        && config.provider == RemoteStorageProvider::WebDav
        && !config.webdav.url.trim().is_empty()
}

pub async fn push_app_config_bytes(config: &RemoteStorageConfig, bytes: Vec<u8>) -> Result<String> {
    upload_webdav(
        upload_client()?,
        &config.webdav,
        &bytes,
        APP_CONFIG_OBJECT,
        &|| Ok(()),
    )
    .await
}

pub async fn pull_app_config_bytes(config: &RemoteStorageConfig) -> Result<Option<Vec<u8>>> {
    ensure_webdav_endpoint_allowed(&config.webdav.url)?;
    let base = config.webdav.url.trim_end_matches('/');
    let object_path = remote_object_path(&config.webdav.path_prefix, APP_CONFIG_OBJECT);
    let get_url = format!("{base}/{object_path}");
    let resp = upload_client()?
        .get(&get_url)
        .basic_auth(&config.webdav.username, Some(&config.webdav.password))
        .send()
        .await
        .map_err(|e| AppError::Unknown(format!("WebDAV GET 失败: {e}")))?;
    let status = resp.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::Unknown(format!(
            "WebDAV GET 返回 {status}: {}",
            body.chars().take(300).collect::<String>()
        )));
    }
    const MAX_REMOTE_CONFIG_BYTES: usize = 2 * 1024 * 1024;
    if let Some(len) = resp.content_length() {
        if len > MAX_REMOTE_CONFIG_BYTES as u64 {
            return Err(AppError::Unknown(
                "远端同步配置文件超过 2MB 上限".to_string(),
            ));
        }
    }
    let mut out = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AppError::Unknown(format!("读取 WebDAV 配置失败: {e}")))?
    {
        if out.len().saturating_add(chunk.len()) > MAX_REMOTE_CONFIG_BYTES {
            return Err(AppError::Unknown(
                "远端同步配置文件超过 2MB 上限".to_string(),
            ));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(Some(out))
}

/// 逐级确保远程目录存在（带进程内缓存，已确认过的目录不再重复 MKCOL）。
async fn ensure_webdav_directories(
    client: &Client,
    base_url: &str,
    object_path: &str,
    username: &str,
    password: &str,
) -> Result<()> {
    let parts: Vec<&str> = object_path.split('/').collect();
    let dir_parts = &parts[..parts.len().saturating_sub(1)];

    let mut current = String::new();
    for part in dir_parts {
        if part.is_empty() {
            continue;
        }
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(part);

        let cache_key = format!("{}/{}", base_url, current);
        {
            let ensured = ensured_webdav_dirs()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if ensured.contains(&cache_key) {
                continue;
            }
        }

        let mkcol_url = format!("{}/{}/", base_url, current);
        let mkcol_method = reqwest::Method::from_bytes(b"MKCOL")
            .map_err(|e| AppError::Screenshot(format!("MKCOL method: {e}")))?;

        match client
            .request(mkcol_method, &mkcol_url)
            .basic_auth(username, Some(password))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() || r.status().as_u16() == 405 => {
                let mut cache = ensured_webdav_dirs()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if cache.len() >= MAX_ENSURED_WEBDAV_DIRS {
                    cache.clear();
                }
                cache.insert(cache_key);
            }
            Ok(r) => log::debug!("MKCOL {} 返回 {}", mkcol_url, r.status()),
            Err(e) => log::debug!("MKCOL {mkcol_url} 失败: {e}"),
        }
    }
    Ok(())
}

fn remote_object_path(prefix: &str, relative_path: &str) -> String {
    let relative_path = relative_path.replace('\\', "/");
    let prefix = prefix.trim().trim_matches('/');
    if prefix.is_empty() {
        relative_path
    } else {
        format!("{prefix}/{relative_path}")
    }
}

fn public_url_or_fallback(base_url: Option<&str>, object_path: &str, fallback: &str) -> String {
    let Some(base_url) = base_url
        .map(str::trim)
        .filter(|base_url| !base_url.is_empty())
    else {
        return fallback.to_string();
    };
    format!("{}/{}", base_url.trim_end_matches('/'), object_path)
}

#[cfg(test)]
mod tests {
    use super::{
        content_type_for_extension, ensure_s3_endpoint_allowed, ensure_webdav_endpoint_allowed,
        public_url_or_fallback, remote_object_path, s3_canonical_uri,
    };

    #[tokio::test]
    async fn 关闭远程后不得重试已失败的发送或再发送下一张() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use work_review_core::config::RemoteStorageProvider;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let root = std::env::temp_dir().join(format!("upload-retry-{}", uuid::Uuid::new_v4()));
        let state = crate::commands::data_maintenance_test_state(&root);
        let (remote, ids) = {
            let mut g = state.lock().unwrap();
            g.config.remote_storage.provider = RemoteStorageProvider::S3;
            g.config.remote_storage.s3.endpoint =
                format!("http://{}", listener.local_addr().unwrap());
            g.config.remote_storage.s3.bucket = "synthetic".into();
            let scope = super::screenshot_upload_scope(&g.config).unwrap();
            let ids = ["a", "b"].map(|name| {
                let shot = work_review_core::database::Activity {
                    id: None,
                    timestamp: 10,
                    app_name: "Editor".into(),
                    window_title: String::new(),
                    screenshot_path: format!("screenshots/{name}.jpg"),
                    ocr_text: None,
                    category: "development".into(),
                    duration: 1,
                    browser_url: None,
                    executable_path: None,
                    semantic_category: None,
                    semantic_confidence: None,
                    screenshot_url: None,
                };
                g.database
                    .insert_activity_with_upload_scope(&shot, Some(&scope))
                    .unwrap()
            });
            (g.config.remote_storage.clone(), ids)
        };
        let server_state = state.clone();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"synthetic-body") {
                let mut buf = [0; 1024];
                let n = socket.read(&mut buf).unwrap();
                assert_ne!(n, 0);
                request.extend_from_slice(&buf[..n]);
            }
            assert!(request.starts_with(b"PUT /synthetic/screenshots/a.jpg "));
            server_state.lock().unwrap().config.remote_storage.provider =
                RemoteStorageProvider::None;
            socket
                .write_all(b"HTTP/1.1 503 Busy\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            listener
        });
        for (id, path) in ids
            .into_iter()
            .zip(["screenshots/a.jpg", "screenshots/b.jpg"])
        {
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                super::upload_screenshot_bytes(&state, 0, id, &remote, b"synthetic-body", path),
            )
            .await
            .unwrap();
            assert!(result.is_err());
        }
        let listener = server.join().unwrap();
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn 内容类型应按扩展名推导() {
        assert_eq!(content_type_for_extension("a/b/shot.jpg"), "image/jpeg");
        assert_eq!(content_type_for_extension("shot.JPEG"), "image/jpeg");
        assert_eq!(content_type_for_extension("shot.png"), "image/png");
        assert_eq!(
            content_type_for_extension("work-review/app-config.json"),
            "application/json"
        );
        assert_eq!(
            content_type_for_extension("shot.webp"),
            "application/octet-stream"
        );
        assert_eq!(
            content_type_for_extension("noext"),
            "application/octet-stream"
        );
    }

    #[test]
    fn webdav端点应拒绝远程明文http仅放行本机内网() {
        assert!(ensure_webdav_endpoint_allowed("https://dav.example.com/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://localhost:5005/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://127.0.0.1/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://[::1]:5005/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://192.168.1.20:5005/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://10.0.0.8/dav").is_ok());
        assert!(ensure_webdav_endpoint_allowed("http://172.16.0.2/dav").is_ok());

        assert!(ensure_webdav_endpoint_allowed("http://dav.example.com/dav").is_err());
        assert!(ensure_webdav_endpoint_allowed("http://8.8.8.8/dav").is_err());
        assert!(ensure_webdav_endpoint_allowed("ftp://dav.example.com").is_err());
    }

    #[test]
    fn s3端点应拒绝远程明文http仅放行本机内网() {
        assert!(ensure_s3_endpoint_allowed("https://s3.example.com").is_ok());
        assert!(ensure_s3_endpoint_allowed("http://localhost:9000").is_ok());
        assert!(ensure_s3_endpoint_allowed("http://192.168.1.20:9000").is_ok());
        assert!(ensure_s3_endpoint_allowed("http://s3.example.com").is_err());
        assert!(ensure_s3_endpoint_allowed("ftp://s3.example.com").is_err());
    }

    #[test]
    fn 远程对象路径应包含路径前缀并统一分隔符() {
        assert_eq!(
            remote_object_path(" workreview/ ", r"screenshots\2026-05-22\shot.jpg"),
            "workreview/screenshots/2026-05-22/shot.jpg"
        );
        assert_eq!(
            remote_object_path("", "screenshots/2026-05-22/shot.jpg"),
            "screenshots/2026-05-22/shot.jpg"
        );
    }

    #[test]
    fn 公开访问地址应使用远程对象路径并忽略空前缀() {
        assert_eq!(
            public_url_or_fallback(
                Some(" https://cdn.example.com/workreview/ "),
                "archive/screenshots/shot.jpg",
                "https://webdav.example.com/archive/screenshots/shot.jpg",
            ),
            "https://cdn.example.com/workreview/archive/screenshots/shot.jpg"
        );
        assert_eq!(
            public_url_or_fallback(
                Some("   "),
                "archive/screenshots/shot.jpg",
                "https://webdav.example.com/archive/screenshots/shot.jpg",
            ),
            "https://webdav.example.com/archive/screenshots/shot.jpg"
        );
    }

    #[test]
    fn s3_sigv4_canonical_uri应保留端点路径前缀并编码特殊字符() {
        assert_eq!(
            s3_canonical_uri("https://s3.example.com", "my-bucket", "a/b c.jpg").unwrap(),
            "/my-bucket/a/b%20c.jpg"
        );
        assert_eq!(
            s3_canonical_uri(
                "https://proxy.example.com/minio/",
                "my-bucket",
                "2026-08-05/shot.jpg"
            )
            .unwrap(),
            "/minio/my-bucket/2026-08-05/shot.jpg"
        );
        assert_eq!(
            s3_canonical_uri("https://proxy.example.com/v1/s3", "bucket", "dir/中文.jpg").unwrap(),
            "/v1/s3/bucket/dir/%E4%B8%AD%E6%96%87.jpg"
        );
    }
}
