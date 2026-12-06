use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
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
    max_file_bytes: u64,
}

/// Thread-safe tiered maintenance logger with bounded ring buffer and size-based log rotation.
#[derive(Clone)]
pub struct MaintenanceLogger {
    inner: Arc<Mutex<LoggerInner>>,
}

static GLOBAL_LOGGER: OnceLock<MaintenanceLogger> = OnceLock::new();

impl MaintenanceLogger {
    pub fn new(min_level: LogLevel, capacity: usize, file_path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LoggerInner {
                min_level,
                capacity: capacity.max(16),
                entries: VecDeque::with_capacity(capacity.max(16)),
                file_path,
                max_file_bytes: 2 * 1024 * 1024,
            })),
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
        }
    }

    pub fn log_file_path(&self) -> Option<PathBuf> {
        self.inner
            .lock()
            .ok()
            .and_then(|guard| guard.file_path.clone())
    }

    /// Emit a tiered maintenance log event to both `tracing`, the in-memory ring buffer,
    /// and the optional rotating maintenance log file.
    pub fn record(
        &self,
        level: LogLevel,
        subsystem: impl Into<String>,
        message: impl Into<String>,
    ) {
        let subsystem = subsystem.into();
        let message = message.into();

        match level {
            LogLevel::Error => tracing::error!(subsystem = %subsystem, "{message}"),
            LogLevel::Warn => tracing::warn!(subsystem = %subsystem, "{message}"),
            LogLevel::Info => tracing::info!(subsystem = %subsystem, "{message}"),
            LogLevel::Debug => tracing::debug!(subsystem = %subsystem, "{message}"),
            LogLevel::Trace => tracing::trace!(subsystem = %subsystem, "{message}"),
        }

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

        if let Some(path) = guard.file_path.clone() {
            let _ = append_with_rotation(&path, &formatted, guard.max_file_bytes);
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
    if chars.len() <= 8 {
        return "[REDACTED]".to_string();
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// Convenience helper for logging to the global maintenance logger.
pub fn log_event(level: LogLevel, subsystem: &str, message: impl Into<String>) {
    MaintenanceLogger::global().record(level, subsystem, message);
}

fn append_with_rotation(path: &PathBuf, line: &str, max_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let rotated = path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(path, rotated);
        }
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")
}

fn default_log_file_path() -> Option<PathBuf> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        directories::ProjectDirs::from("com", "LucidShutter", "LucidShutter")
            .map(|dirs| dirs.data_local_dir().join("logs").join("maintenance.log"))
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Some(std::env::temp_dir().join("lucid-shutter-maintenance.log"))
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
    fn redacts_secrets_safely() {
        assert_eq!(redact_secret(""), "[empty]");
        assert_eq!(redact_secret("short"), "[REDACTED]");
        assert_eq!(redact_secret("demo-token-1234567890"), "dem****7890");
    }
}
