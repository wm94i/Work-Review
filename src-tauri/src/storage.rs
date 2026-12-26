use chrono::{Duration, Local, NaiveDate};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration as StdDuration, SystemTime};
use work_review_core::config::StorageConfig;
use work_review_core::database::Database;
use work_review_core::error::{AppError, Result};

const MAX_DIR_STATS_CACHE_ENTRIES: usize = 2048;
const DIR_STATS_MTIME_SETTLE_SECS: u64 = 5;

#[derive(Debug, Clone, Copy)]
struct CachedDirUsage {
    modified: SystemTime,
    total_files: u64,
    total_size_bytes: u64,
}

static SCREENSHOT_DIR_STATS_CACHE: Lazy<Mutex<HashMap<PathBuf, CachedDirUsage>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// 主动失效指定数据目录下的截图空间统计缓存（清理、删除或迁移后调用）。
pub(crate) fn invalidate_storage_stats_cache_for(data_dir: &Path) {
    let screenshots_dir = data_dir.join("screenshots");
    if let Ok(mut cache) = SCREENSHOT_DIR_STATS_CACHE.lock() {
        cache.retain(|path, _| !path.starts_with(&screenshots_dir));
    }
}

fn is_link_metadata(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT，包括目录联接
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// 受管子目录不得指向其他位置。文件已不存在时由调用方处理缺失情况。
pub(crate) fn ensure_no_link(path: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    if is_link_metadata(&meta) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "拒绝访问存储目录中的链接",
        ));
    }
    Ok(())
}

/// 单遍流式统计目录文件数与总字节数：复用 `DirEntry::metadata()` 避免 Windows 下每文件二次 stat，
/// 且不分配全量路径数组、不跟随符号链接或目录联接。返回 `(files, bytes, has_subdirs)`。
fn scan_dir_usage(dir: &Path) -> (u64, u64, bool) {
    let mut total_files = 0u64;
    let mut total_bytes = 0u64;
    let mut has_subdirs = false;
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        log::warn!("遍历存储目录条目失败 {}: {e}", dir.display());
                        continue;
                    }
                };
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if is_link_metadata(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    has_subdirs = true;
                    let (sub_files, sub_bytes, _) = scan_dir_usage(&entry.path());
                    total_files = total_files.saturating_add(sub_files);
                    total_bytes = total_bytes.saturating_add(sub_bytes);
                } else if meta.is_file() {
                    total_files = total_files.saturating_add(1);
                    total_bytes = total_bytes.saturating_add(meta.len());
                }
            }
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            log::warn!("读取存储目录失败 {}: {e}", dir.display());
        }
        Err(_) => {}
    }
    (total_files, total_bytes, has_subdirs)
}

/// 统计 `screenshots/` 根目录占用：对历史日期子目录（`YYYY-MM-DD < today` 且无嵌套子目录）
/// 按目录 mtime 做 O(1) 缓存复用，避免图片量达数万张时反复全盘扫描造成设置页卡顿。
fn scan_screenshots_root_usage(screenshots_dir: &Path) -> Result<(u64, u64)> {
    ensure_no_link(screenshots_dir)?;
    if !screenshots_dir.exists() {
        return Ok((0, 0));
    }

    let today = Local::now().date_naive();
    let now_wall = SystemTime::now();
    let mut total_files = 0u64;
    let mut total_bytes = 0u64;

    let entries = match fs::read_dir(screenshots_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, 0)),
        Err(e) => return Err(e.into()),
    };

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                log::warn!("遍历截图目录失败 {}: {e}", screenshots_dir.display());
                continue;
            }
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_link_metadata(&meta) {
            continue;
        }
        if meta.is_file() {
            total_files = total_files.saturating_add(1);
            total_bytes = total_bytes.saturating_add(meta.len());
            continue;
        }
        if !meta.is_dir() {
            continue;
        }

        let path = entry.path();
        let is_past_date_dir = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .is_some_and(|date| date < today);
        let dir_mtime = if is_past_date_dir {
            meta.modified().ok().filter(|mtime| {
                now_wall
                    .duration_since(*mtime)
                    .is_ok_and(|age| age >= StdDuration::from_secs(DIR_STATS_MTIME_SETTLE_SECS))
            })
        } else {
            None
        };

        if let Some(mtime) = dir_mtime {
            if let Ok(cache) = SCREENSHOT_DIR_STATS_CACHE.lock() {
                if let Some(cached) = cache.get(&path).filter(|c| c.modified == mtime) {
                    total_files = total_files.saturating_add(cached.total_files);
                    total_bytes = total_bytes.saturating_add(cached.total_size_bytes);
                    continue;
                }
            }
        }

        let (sub_files, sub_bytes, has_subdirs) = scan_dir_usage(&path);
        total_files = total_files.saturating_add(sub_files);
        total_bytes = total_bytes.saturating_add(sub_bytes);

        if let Some(mtime) = dir_mtime.filter(|_| !has_subdirs) {
            if let Ok(mut cache) = SCREENSHOT_DIR_STATS_CACHE.lock() {
                if cache.len() >= MAX_DIR_STATS_CACHE_ENTRIES {
                    cache.clear();
                }
                cache.insert(
                    path,
                    CachedDirUsage {
                        modified: mtime,
                        total_files: sub_files,
                        total_size_bytes: sub_bytes,
                    },
                );
            }
        }
    }

    Ok((total_files, total_bytes))
}

/// 存储管理器
/// 负责清理过期的截图和数据
pub struct StorageManager {
    data_dir: PathBuf,
    config: StorageConfig,
}

impl StorageManager {
    /// 创建存储管理器
    pub fn new(data_dir: &Path, config: StorageConfig) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            config,
        }
    }

    /// 更新配置
    pub fn update_config(&mut self, config: StorageConfig) {
        self.config = config;
    }

    // 要求维护守卫，防止清理跨越数据目录替换。
    pub(crate) fn cleanup(
        &self,
        database: &Database,
        _maintenance_guard: &crate::commands::DataMaintenanceGuard,
    ) -> Result<CleanupResult> {
        ensure_no_link(&self.data_dir.join("screenshots"))?;
        ensure_no_link(&self.data_dir.join("ocr_logs"))?;
        // 元数据清理须由用户显式开启；先完成数据库事务，失败时不继续删文件。
        self.cleanup_old_metadata(database)?;

        // 1. 清理过期的截图文件
        let mut screenshots_deleted = self.cleanup_old_screenshots(database)?;

        // 2. 清理过期的 OCR 日志文件
        let ocr_logs_deleted = self.cleanup_old_ocr_logs()?;

        // 3. 检查存储空间是否超限
        let current_size = self.calculate_storage_size()?;

        // 如果超过限制，继续删除最旧的数据
        if current_size > (self.config.storage_limit_mb as u64 * 1024 * 1024) {
            screenshots_deleted += self.cleanup_oldest_until_under_limit(database)?;
        }

        // 清理完成后失效统计缓存并重新统计占用，确保日志与返回结果反映清理后的实际大小
        if screenshots_deleted > 0 {
            invalidate_storage_stats_cache_for(&self.data_dir);
        }
        let total_size_mb = self.calculate_storage_size()? as f64 / 1024.0 / 1024.0;

        log::info!(
            "存储清理完成: 删除 {screenshots_deleted} 个截图目录, {ocr_logs_deleted} 个 OCR 日志, 当前占用 {total_size_mb:.1} MB"
        );

        Ok(CleanupResult {
            screenshots_deleted,
            total_size_mb,
        })
    }

    fn cleanup_old_metadata(&self, database: &Database) -> Result<usize> {
        if !self.config.metadata_cleanup_enabled || self.config.metadata_retention_days == 0 {
            return Ok(0);
        }
        let cutoff = Local::now()
            .date_naive()
            .checked_sub_days(chrono::Days::new(u64::from(
                self.config.metadata_retention_days,
            )))
            .ok_or_else(|| AppError::Config("元数据保留天数超出有效范围".to_string()))?;
        let deleted =
            database.delete_activities_before_date(&cutoff.format("%Y-%m-%d").to_string())?;
        if deleted > 0 {
            log::info!("已清理 {cutoff} 之前的 {deleted} 条活动元数据及关联摘要");
        }
        Ok(deleted)
    }

    /// 清理过期截图
    fn cleanup_old_screenshots(&self, database: &Database) -> Result<u32> {
        // 0 表示"永久保留"——直接跳过基于时间的清理（存储上限那条另算）
        if self.config.screenshot_retention_days == 0 {
            return Ok(0);
        }

        let screenshots_dir = self.data_dir.join("screenshots");
        if !screenshots_dir.exists() {
            return Ok(0);
        }

        let cutoff_date = Local::now().date_naive()
            - Duration::days(self.config.screenshot_retention_days as i64);
        let mut deleted_count = 0u32;

        // 遍历日期目录
        for entry in fs::read_dir(&screenshots_dir)? {
            let entry = entry?;
            let path = entry.path();

            if entry.file_type()?.is_dir() {
                ensure_no_link(&path)?;
                // 目录名格式: YYYY-MM-DD
                if let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) {
                    if let Ok(date) = NaiveDate::parse_from_str(dir_name, "%Y-%m-%d") {
                        if date < cutoff_date {
                            // 先清空数据库路径，再删文件；数据库失败时保留目录，避免产生坏图路径。
                            if let Err(error) = database.clear_screenshot_paths_for_date(dir_name) {
                                log::warn!("清理截图元数据失败 {dir_name}: {error}");
                                continue;
                            }
                            match fs::remove_dir_all(&path) {
                                Ok(_) => {
                                    deleted_count += 1;
                                    log::info!("已删除过期截图目录: {dir_name}");
                                }
                                Err(e) => {
                                    log::warn!("删除目录失败 {dir_name}: {e}");
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(deleted_count)
    }

    /// 清理过期 OCR 日志文件
    /// 日志文件格式: ocr_logs/YYYY-MM-DD.txt，与截图使用相同的保留天数
    fn cleanup_old_ocr_logs(&self) -> Result<u32> {
        // 0 表示"永久保留"——与 cleanup_old_screenshots 保持一致
        if self.config.screenshot_retention_days == 0 {
            return Ok(0);
        }

        let ocr_dir = self.data_dir.join("ocr_logs");
        if !ocr_dir.exists() {
            return Ok(0);
        }

        let cutoff_date = Local::now().date_naive()
            - Duration::days(self.config.screenshot_retention_days as i64);
        let mut deleted_count = 0u32;

        for entry in fs::read_dir(&ocr_dir)? {
            let entry = entry?;
            let path = entry.path();

            if entry.file_type()?.is_file() {
                if let Some(stem) = path.file_stem().and_then(|n| n.to_str()) {
                    if let Ok(date) = NaiveDate::parse_from_str(stem, "%Y-%m-%d") {
                        if date < cutoff_date {
                            match fs::remove_file(&path) {
                                Ok(_) => {
                                    deleted_count += 1;
                                    log::info!("已删除过期 OCR 日志: {stem}.txt");
                                }
                                Err(e) => {
                                    log::warn!("删除 OCR 日志失败 {stem}: {e}");
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(deleted_count)
    }

    /// 当存储超限时，删除最旧的数据直到低于限制
    fn cleanup_oldest_until_under_limit(&self, database: &Database) -> Result<u32> {
        let screenshots_dir = self.data_dir.join("screenshots");
        if !screenshots_dir.exists() {
            return Ok(0);
        }

        let limit_bytes = self.config.storage_limit_mb as u64 * 1024 * 1024;
        let mut current_size = self.calculate_storage_size()?;
        let mut deleted_count = 0u32;

        // 收集所有日期目录并排序
        let mut date_dirs: Vec<_> = fs::read_dir(&screenshots_dir)?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_type().is_ok_and(|kind| kind.is_dir()) && ensure_no_link(&e.path()).is_ok()
            })
            .filter_map(|e| {
                e.path()
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                    .map(|date| (date, e.path()))
            })
            .collect();

        // 按日期升序排序（最旧的在前）
        date_dirs.sort_by_key(|(date, _)| *date);

        // 删除最旧的目录直到低于限制（使用递减计算避免重复扫描）
        for (date, path) in date_dirs {
            if current_size < limit_bytes {
                break;
            }

            // 先计算该目录大小，删除后从总量中扣减
            let (_, dir_size, _) = scan_dir_usage(&path);

            if let Err(error) =
                database.clear_screenshot_paths_for_date(&date.format("%Y-%m-%d").to_string())
            {
                log::warn!("清理截图元数据失败 {date}: {error}");
                continue;
            }
            match fs::remove_dir_all(&path) {
                Ok(_) => {
                    deleted_count += 1;
                    current_size = current_size.saturating_sub(dir_size);
                    log::info!(
                        "存储超限，已删除最旧目录: {date} (释放 {:.1} MB)",
                        dir_size as f64 / 1024.0 / 1024.0
                    );
                }
                Err(e) => {
                    log::warn!("删除目录失败 {date}: {e}");
                }
            }
        }

        if deleted_count > 0 {
            invalidate_storage_stats_cache_for(&self.data_dir);
        }

        Ok(deleted_count)
    }

    /// 计算当前存储占用大小（字节）
    fn calculate_storage_size(&self) -> Result<u64> {
        let screenshots_dir = self.data_dir.join("screenshots");
        let (_, total_size) = scan_screenshots_root_usage(&screenshots_dir)?;
        Ok(total_size)
    }

    /// 获取存储统计信息
    pub fn get_stats(&self) -> Result<StorageStats> {
        let screenshots_dir = self.data_dir.join("screenshots");
        let (total_files, total_size_bytes) = scan_screenshots_root_usage(&screenshots_dir)?;

        Ok(StorageStats {
            total_files,
            total_size_bytes,
            total_size_mb: total_size_bytes as f64 / 1024.0 / 1024.0,
            storage_limit_mb: self.config.storage_limit_mb,
            retention_days: self.config.screenshot_retention_days,
        })
    }
}

/// 清理结果
#[derive(Debug, Default)]
pub struct CleanupResult {
    pub screenshots_deleted: u32,
    pub total_size_mb: f64,
}

/// 存储统计信息
#[derive(Debug, Default, serde::Serialize)]
pub struct StorageStats {
    pub total_files: u64,
    pub total_size_bytes: u64,
    pub total_size_mb: f64,
    pub storage_limit_mb: u32,
    pub retention_days: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use work_review_core::database::Activity;

    #[cfg(unix)]
    #[test]
    fn 后台清理与空间统计不得跟随截图链接() {
        let _serial = crate::commands::DATA_MAINTENANCE_TEST_LOCK.lock().unwrap();
        let maintenance = crate::commands::try_acquire_data_maintenance_lock().unwrap();
        let dir = std::env::temp_dir().join(format!("cleanup-link-{}", uuid::Uuid::new_v4()));
        let private = dir.join("other/2020-01-01/keep.jpg");
        fs::create_dir_all(private.parent().unwrap()).unwrap();
        fs::write(&private, b"keep").unwrap();
        std::os::unix::fs::symlink(dir.join("other"), dir.join("screenshots")).unwrap();
        let manager = StorageManager::new(
            &dir,
            StorageConfig {
                screenshot_retention_days: 1,
                ..Default::default()
            },
        );
        let db = Database::new(Path::new(":memory:")).unwrap();
        let result = manager.cleanup(&db, &maintenance);
        let stats = manager.get_stats();
        drop(maintenance);
        drop(_serial);
        assert!(private.is_file());
        assert!(result.is_err());
        assert!(stats.is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn 删除截图目录时应先清空本地路径并保留远程地址() {
        let _serial = crate::commands::DATA_MAINTENANCE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let maintenance = crate::commands::try_acquire_data_maintenance_lock().unwrap();
        let dir = std::env::temp_dir().join(format!(
            "work-review-screenshot-cleanup-{}",
            uuid::Uuid::new_v4()
        ));
        let old_date = Local::now().date_naive() - Duration::days(2);
        let relative_path = format!("screenshots/{old_date}/shot.jpg");
        let screenshot_path = dir.join(&relative_path);
        std::fs::create_dir_all(screenshot_path.parent().unwrap()).unwrap();
        std::fs::write(&screenshot_path, b"shot").unwrap();

        let db = Database::new(&dir.join("test.db")).unwrap();
        let activity_id = db
            .insert_activity(&Activity {
                id: None,
                timestamp: old_date
                    .and_hms_opt(12, 0, 0)
                    .unwrap()
                    .and_utc()
                    .timestamp(),
                app_name: "Editor".into(),
                window_title: "old shot".into(),
                screenshot_path: relative_path.clone(),
                ocr_text: None,
                category: "development".into(),
                duration: 30,
                browser_url: None,
                executable_path: None,
                semantic_category: None,
                semantic_confidence: None,
                screenshot_url: Some("https://cdn.example.com/shot.jpg".into()),
            })
            .unwrap();

        let config = StorageConfig {
            screenshot_retention_days: 1,
            ..StorageConfig::default()
        };
        StorageManager::new(&dir, config)
            .cleanup(&db, &maintenance)
            .unwrap();

        let activity = db.get_activity_by_id(activity_id).unwrap().unwrap();
        assert!(activity.screenshot_path.is_empty());
        assert_eq!(
            activity.screenshot_url.as_deref(),
            Some("https://cdn.example.com/shot.jpg")
        );
        assert!(!screenshot_path.exists());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn 元数据清理须显式开启且保留边界日期与永久保留数据() {
        let _serial = crate::commands::DATA_MAINTENANCE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let maintenance = crate::commands::try_acquire_data_maintenance_lock().unwrap();
        let dir =
            std::env::temp_dir().join(format!("work-review-retention-{}", uuid::Uuid::new_v4()));
        let db = Database::new(&dir.join("test.db")).unwrap();
        let cutoff = Local::now().date_naive() - Duration::days(30);
        let boundary = Local
            .from_local_datetime(&cutoff.and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .timestamp();
        let insert = |timestamp, duration| {
            db.insert_activity(&Activity {
                id: None,
                timestamp,
                app_name: "Editor".into(),
                window_title: "Private project".into(),
                screenshot_path: String::new(),
                ocr_text: Some("Private OCR".into()),
                category: "development".into(),
                duration,
                browser_url: Some("https://example.org".into()),
                executable_path: None,
                semantic_category: None,
                semantic_confidence: None,
                screenshot_url: None,
            })
            .unwrap()
        };
        // timestamp 是终点：截至午夜的最后一秒属于前日，午夜采样点和紧随的第一秒属于保留日。
        let old_id = insert(boundary, 1);
        let boundary_id = insert(boundary, 0);
        let first_second_id = insert(boundary + 1, 1);
        let recent_id = insert(Local::now().timestamp(), 1);
        let mut config = StorageConfig::default();
        let mut manager = StorageManager::new(&dir, config.clone());

        manager.cleanup(&db, &maintenance).unwrap();
        assert!(
            db.get_activity_by_id(old_id).unwrap().is_some(),
            "升级后默认不得自动删除历史"
        );
        config.metadata_cleanup_enabled = true;
        config.metadata_retention_days = 0;
        manager.update_config(config.clone());
        manager.cleanup(&db, &maintenance).unwrap();
        assert!(
            db.get_activity_by_id(old_id).unwrap().is_some(),
            "0 表示永久保留"
        );

        config.metadata_retention_days = u32::MAX;
        manager.update_config(config.clone());
        assert!(
            manager.cleanup(&db, &maintenance).is_err(),
            "非法保留天数应安全失败，不得误删或panic"
        );
        assert!(db.get_activity_by_id(old_id).unwrap().is_some());

        config.metadata_retention_days = 30;
        manager.update_config(config);
        manager.cleanup(&db, &maintenance).unwrap();
        assert!(db.get_activity_by_id(old_id).unwrap().is_none());
        assert!(db.get_activity_by_id(boundary_id).unwrap().is_some());
        assert!(db.get_activity_by_id(first_second_id).unwrap().is_some());
        assert!(db.get_activity_by_id(recent_id).unwrap().is_some());
        manager.cleanup(&db, &maintenance).unwrap();
        assert!(db.get_activity_by_id(recent_id).unwrap().is_some());
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn 存储统计应单遍累计多日截图并在失效缓存后反映最新变化() {
        let dir =
            std::env::temp_dir().join(format!("storage-stats-cache-{}", uuid::Uuid::new_v4()));
        let old_dir = dir.join("screenshots/2020-01-01");
        let today = Local::now().date_naive().format("%Y-%m-%d").to_string();
        let today_dir = dir.join("screenshots").join(&today);
        fs::create_dir_all(&old_dir).unwrap();
        fs::create_dir_all(&today_dir).unwrap();
        fs::write(old_dir.join("a.jpg"), vec![1u8; 1024]).unwrap();
        fs::write(today_dir.join("b.jpg"), vec![2u8; 2048]).unwrap();

        #[cfg(unix)]
        {
            let outside = dir.join("outside.jpg");
            fs::write(&outside, vec![9u8; 4096]).unwrap();
            std::os::unix::fs::symlink(&outside, old_dir.join("link.jpg")).unwrap();
        }

        let manager = StorageManager::new(
            &dir,
            StorageConfig {
                screenshot_retention_days: 0,
                storage_limit_mb: 4096,
                ..Default::default()
            },
        );
        let first = manager.get_stats().unwrap();
        assert_eq!(first.total_files, 2);
        assert_eq!(first.total_size_bytes, 3072);
        assert_eq!(first.storage_limit_mb, 4096);
        assert_eq!(first.retention_days, 0);

        // 今天目录实时追加文件应立即反映
        fs::write(today_dir.join("c.jpg"), vec![3u8; 512]).unwrap();
        let second = manager.get_stats().unwrap();
        assert_eq!(second.total_files, 3);
        assert_eq!(second.total_size_bytes, 3584);

        // 历史目录删除文件并失效缓存后应准确反映扣减
        fs::remove_file(old_dir.join("a.jpg")).unwrap();
        invalidate_storage_stats_cache_for(&dir);
        let third = manager.get_stats().unwrap();
        assert_eq!(third.total_files, 2);
        assert_eq!(third.total_size_bytes, 2560);

        fs::remove_dir_all(dir).unwrap();
    }
}
