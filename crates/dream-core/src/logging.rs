use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Severity tiers for runtime maintenance logging.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub enum LogLevel {
    Error = 1,
    Warn = 2,
    #[default]
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Error => Self::Warn,
            Self::Warn => Self::Info,
            Self::Info => Self::Debug,
            Self::Debug => Self::Trace,
            Self::Trace => Self::Error,
        }
    }

    pub fn from_env() -> Self {
        let raw = std::env::var("LUCID_LOG_LEVEL")
            .or_else(|_| std::env::var("RUST_LOG"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if raw.contains("trace") {
            Self::Trace
        } else if raw.contains("debug") {
            Self::Debug
        } else if raw.contains("warn") {
            Self::Warn
        } else if raw.contains("error") {
            Self::Error
        } else {
            Self::Info
        }
    }

    /// Filter string for Bevy's `LogPlugin` so third-party render crates stay quiet while
    /// `dream_core` and `lucid_shutter` honor the selected maintenance tier.
    pub fn to_bevy_filter(self) -> String {
        let tier = self.label().to_ascii_lowercase();
        format!("wgpu=error,naga=warn,bevy_render=warn,dream_core={tier},lucid_shutter={tier}")
    }
}

/// Structured maintenance log record retained in memory and optionally flushed to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_secs: u64,
    pub level: LogLevel,
    pub subsystem: String,
    pub message: String,
}

impl LogEntry {
    pub fn format_line(&self) -> String {
        format!(
            "[{}][{}][{}] {}",
            self.timestamp_secs,
            self.level.label(),
            self.subsystem,
            self.message
        )
    }
}

struct LoggerInner {
    min_level: LogLevel,
    capacity: usize,
    entries: VecDeque<LogEntry>,
    file_path: Option<PathBuf>,
    dir_created: bool,
    max_file_bytes: u64,
    revision: u64,
}

/// Thread-safe tiered maintenance logger with bounded ring buffer, secret sanitization,
/// revision tracking (for dirty-checked UI), and serialized disk flushing outside the ring lock.
#[derive(Clone)]
pub struct MaintenanceLogger {
    inner: Arc<Mutex<LoggerInner>>,
    io_lock: Arc<Mutex<()>>,
}

static GLOBAL_LOGGER: OnceLock<MaintenanceLogger> = OnceLock::new();
static APP_LOG_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Configure platform-native persistent log directory (Android `internal_data_path`,
/// iOS `$HOME/Library/Caches/LucidShutter/logs`) before first log write.
pub fn set_app_log_dir(dir: PathBuf) {
    let _ = APP_LOG_DIR.set(dir.clone());
    if let Some(logger) = GLOBAL_LOGGER.get() {
        if let Ok(mut guard) = logger.inner.lock() {
            guard.file_path = Some(dir.join("maintenance.log"));
            guard.dir_created = false;
        }
    }
}

impl MaintenanceLogger {
    pub fn new(min_level: LogLevel, capacity: usize, file_path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LoggerInner {
                min_level,
                capacity: capacity.max(16),
                entries: VecDeque::with_capacity(capacity.max(16)),
                file_path,
                dir_created: false,
                max_file_bytes: 2 * 1024 * 1024,
                revision: 0,
            })),
            io_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Access or lazily initialize the global maintenance logger singleton.
    pub fn global() -> &'static Self {
        GLOBAL_LOGGER.get_or_init(|| {
            let level = LogLevel::from_env();
            let path = default_log_file_path();
            Self::new(level, 400, path)
        })
    }

    pub fn min_level(&self) -> LogLevel {
        self.inner
            .lock()
            .map(|guard| guard.min_level)
            .unwrap_or(LogLevel::Info)
    }

    pub fn set_min_level(&self, level: LogLevel) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.min_level = level;
            guard.revision = guard.revision.wrapping_add(1);
        }
    }

    pub fn revision(&self) -> u64 {
        self.inner.lock().map(|guard| guard.revision).unwrap_or(0)
    }

    pub fn log_file_path(&self) -> Option<PathBuf> {
        self.inner
            .lock()
            .ok()
            .and_then(|guard| guard.file_path.clone())
    }

    /// Emit a tiered maintenance log event to `tracing`, the in-memory ring buffer,
    /// and the rotating log file (flushed outside the mutex lock to avoid blocking UI).
    pub fn record(
        &self,
        level: LogLevel,
        subsystem: impl Into<String>,
        message: impl Into<String>,
    ) {
        let subsystem = subsystem.into();
        let message = sanitize_log_message(&message.into());

        match level {
            LogLevel::Error => tracing::error!(subsystem = %subsystem, "{message}"),
            LogLevel::Warn => tracing::warn!(subsystem = %subsystem, "{message}"),
            LogLevel::Info => tracing::info!(subsystem = %subsystem, "{message}"),
            LogLevel::Debug => tracing::debug!(subsystem = %subsystem, "{message}"),
            LogLevel::Trace => tracing::trace!(subsystem = %subsystem, "{message}"),
        }

        let disk_job = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            if level > guard.min_level {
                return;
            }

            let timestamp_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);

            let entry = LogEntry {
                timestamp_secs,
                level,
                subsystem,
                message,
            };
            let formatted = entry.format_line();

            if guard.entries.len() >= guard.capacity {
                guard.entries.pop_front();
            }
            guard.entries.push_back(entry);
            guard.revision = guard.revision.wrapping_add(1);

            let needs_mkdir = !guard.dir_created;
            guard
                .file_path
                .clone()
                .map(|path| (path, formatted, guard.max_file_bytes, needs_mkdir))
        };

        // Perform file I/O serialized by `io_lock` strictly AFTER dropping the ring-buffer lock.
        if let Some((path, formatted, max_bytes, needs_mkdir)) = disk_job {
            if let Ok(_io_guard) = self.io_lock.lock() {
                if append_with_rotation(&path, &formatted, max_bytes, needs_mkdir).is_ok()
                    && needs_mkdir
                {
                    if let Ok(mut guard) = self.inner.lock() {
                        guard.dir_created = true;
                    }
                }
            }
        }
    }

    /// Snapshot recent entries matching `max_tier` (e.g. `LogLevel::Warn` returns ERROR + WARN).
    pub fn snapshot(&self, max_tier: LogLevel, limit: usize) -> Vec<LogEntry> {
        let Ok(guard) = self.inner.lock() else {
            return Vec::new();
        };
        let filtered: Vec<LogEntry> = guard
            .entries
            .iter()
            .filter(|entry| entry.level <= max_tier)
            .cloned()
            .collect();
        let skip = filtered.len().saturating_sub(limit);
        filtered.into_iter().skip(skip).collect()
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.entries.clear();
            guard.revision = guard.revision.wrapping_add(1);
        }
    }
}

/// Mask any secret credential before writing it into diagnostics or UI displays.
pub fn redact_secret(secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return "[empty]".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() < 14 {
        return "[REDACTED]".to_string();
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// Defense-in-depth log sanitizer that strips accidental API keys, `key=` / `api_key=` /
/// `refresh_token=` / `client_secret=` query/JSON secrets, and `Bearer` tokens (case-insensitive).
pub fn sanitize_log_message(raw: &str) -> String {
    let mut out = raw.to_string();
    // Order longer markers before shorter substrings (e.g. "api_key=" before "key=").
    let prefix_markers: &[(&str, bool)] = &[
        ("api_key=", true),
        ("access_token=", true),
        ("refresh_token=", true),
        ("client_secret=", true),
        ("code_verifier=", true),
        ("\"access_token\":\"", true),
        ("\"refresh_token\":\"", true),
        ("\"api_key\":\"", true),
        ("bearer ", true),
        ("key=", true),
        ("sk-proj-", false),
        ("sk-ant-", false),
        ("sk-or-", false),
        ("sk-", false),
        ("aizasy", false),
        ("ya29.", false),
        ("github_pat_", false),
        ("ghp_", false),
        ("gho_", false),
        ("ghr_", false),
    ];

    for &(marker_lower, keep_prefix) in prefix_markers {
        let mut search_from = 0usize;
        while search_from < out.len() {
            let lowered = out.to_ascii_lowercase();
            let Some(rel) = lowered[search_from..].find(marker_lower) else {
                break;
            };
            let start = search_from + rel;
            let val_start = start + marker_lower.len();
            // Avoid false-redacting ordinary hyphenated words like "disk-12345" or "task-failed".
            if !keep_prefix && start > 0 && out.as_bytes()[start - 1].is_ascii_alphanumeric() {
                search_from = val_start;
                continue;
            }
            if out[val_start..].starts_with("[REDACTED") {
                search_from = val_start;
                continue;
            }
            let val_end = out[val_start..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ')' | ']' | '}' | ',')
                })
                .map(|i| val_start + i)
                .unwrap_or(out.len());
            if val_end > val_start + 4 {
                let replacement = if keep_prefix {
                    format!("{}[REDACTED]", &out[start..val_start])
                } else {
                    "[REDACTED_KEY]".to_string()
                };
                out.replace_range(start..val_end, &replacement);
                search_from = start + replacement.len();
            } else {
                search_from = val_end;
            }
        }
    }
    out
}

/// Convenience helper for logging to the global maintenance logger.
pub fn log_event(level: LogLevel, subsystem: &str, message: impl Into<String>) {
    MaintenanceLogger::global().record(level, subsystem, message);
}

fn append_with_rotation(
    path: &Path,
    line: &str,
    max_bytes: u64,
    needs_mkdir: bool,
) -> std::io::Result<()> {
    if needs_mkdir {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let rotated = path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(path, rotated);
        }
    }
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    writeln!(file, "{line}")
}

fn default_log_file_path() -> Option<PathBuf> {
    if let Some(dir) = APP_LOG_DIR.get() {
        return Some(dir.join("maintenance.log"));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        directories::ProjectDirs::from("com", "LucidShutter", "LucidShutter")
            .map(|dirs| dirs.data_local_dir().join("logs").join("maintenance.log"))
    }
    #[cfg(target_os = "ios")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Caches")
                .join("LucidShutter")
                .join("logs")
                .join("maintenance.log")
        })
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_entries_by_configured_tier() {
        let logger = MaintenanceLogger::new(LogLevel::Warn, 32, None);
        logger.record(LogLevel::Error, "ai", "timeout");
        logger.record(LogLevel::Warn, "director", "chunk fallback");
        logger.record(LogLevel::Info, "world", "chunk spawned");
        logger.record(LogLevel::Debug, "stamina", "bpm=112");

        let all = logger.snapshot(LogLevel::Trace, 10);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].level, LogLevel::Error);
        assert_eq!(all[1].level, LogLevel::Warn);
        assert_eq!(logger.revision(), 2);

        let errors_only = logger.snapshot(LogLevel::Error, 10);
        assert_eq!(errors_only.len(), 1);
    }

    #[test]
    fn respects_ring_buffer_capacity() {
        let logger = MaintenanceLogger::new(LogLevel::Trace, 16, None);
        for i in 0..30 {
            logger.record(LogLevel::Info, "test", format!("msg-{i}"));
        }
        let entries = logger.snapshot(LogLevel::Trace, 100);
        assert_eq!(entries.len(), 16);
        assert_eq!(entries.first().unwrap().message, "msg-14");
        assert_eq!(entries.last().unwrap().message, "msg-29");
    }

    #[test]
    fn redacts_secrets_and_sanitizes_log_messages() {
        assert_eq!(redact_secret(""), "[empty]");
        assert_eq!(redact_secret("short"), "[REDACTED]");
        assert_eq!(redact_secret("123456789"), "[REDACTED]");
        assert_eq!(redact_secret("demo-token-1234567890"), "dem****7890");

        let fake_key = concat!("AIza", "SyTestValue123456");
        let leaked = format!("HTTP error for https://host/v1?key={fake_key}&alt=json");
        let clean = sanitize_log_message(&leaked);
        assert!(!clean.contains(fake_key));
        assert!(clean.contains("key=[REDACTED]"));

        let api_key_q = sanitize_log_message("https://host/v1?api_key=secret123456789&x=1");
        assert_eq!(api_key_q, "https://host/v1?api_key=[REDACTED]&x=1");

        let bearer = sanitize_log_message("Header bearer eyJhbGciOiJIUzI1NiJ9.payload");
        assert!(!bearer.contains("eyJhbGci"));
        assert!(bearer.contains("bearer [REDACTED]"));
    }
}
