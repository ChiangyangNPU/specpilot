//! 运行日志：`<app_data>/logs/app/specpilot.log.YYYY-MM-DD`，按天轮转、保留最近 7 天。
//! 日志落盘前经过 tracing subscriber；敏感信息写入前由调用方或 `redact` 处理。
//!
//! @author chiangyang

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{Duration, Local, NaiveDate};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

/// 日志文件名前缀；按天轮转的文件名为 `specpilot.log.YYYY-MM-DD`。
///
/// @author chiangyang
pub const LOG_PREFIX: &str = "specpilot.log";
/// 日志保留天数（含当天）
///
/// @author chiangyang
pub const RETENTION_DAYS: i64 = 7;

/// 应用日志目录：`<app_data>/logs/app`
///
/// @author chiangyang
pub fn app_log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs").join("app")
}

/// 按天轮转的日志文件名：`specpilot.log.YYYY-MM-DD`
///
/// @author chiangyang
pub fn log_file_name(date: &str) -> String {
    format!("{LOG_PREFIX}.{date}")
}

/// 某一天日志文件的完整路径：`<data_dir>/logs/app/specpilot.log.<date>`。
///
/// @author chiangyang
pub fn log_file_path(data_dir: &Path, date: &str) -> PathBuf {
    app_log_dir(data_dir).join(log_file_name(date))
}

/// 本地时区的今日日期串（`YYYY-MM-DD`），作为轮转文件名。
///
/// @author chiangyang
fn today_string() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// 解析 `YYYY-MM-DD` 日期串；格式不符返回 `None`。
///
/// @author chiangyang
fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// 清理早于保留窗口的轮转日志（保留 `today` 及往前共 `keep_days` 天）。
///
/// @author chiangyang
pub fn prune_old_logs(dir: &Path, today: NaiveDate, keep_days: i64) -> usize {
    if keep_days <= 0 {
        return 0;
    }
    let cutoff = today - Duration::days(keep_days - 1);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let prefix = format!("{LOG_PREFIX}.");
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // 只认 `specpilot.log.<日期>` 命名的文件，目录里的其他文件不碰
        let Some(date_str) = name.strip_prefix(&prefix) else {
            continue;
        };
        let Some(date) = parse_date(date_str) else {
            continue;
        };
        if date < cutoff && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// 写入器的可变部分：当前打开文件所属的日期与句柄，由所有克隆共享、加锁访问。
///
/// @author chiangyang
struct WriterState {
    /// 已打开文件对应的日期串；尚未打开任何文件时为空串。
    date: String,
    /// 当前追加写入的句柄；首次写入前为 `None`。
    file: Option<File>,
}

/// 每日轮转的文件写入器（线程安全，可 `Clone` 给 tracing subscriber 反复 make_writer）。
///
/// @author chiangyang
#[derive(Clone)]
pub struct DailyLogWriter {
    /// 日志目录（`<app_data>/logs/app`）。
    dir: PathBuf,
    /// 所有克隆共享的日期与文件句柄。
    state: Arc<Mutex<WriterState>>,
}

impl DailyLogWriter {
    /// 创建指向 `dir` 的写入器；日志文件延迟到首次写入时才打开。
    ///
    /// @author chiangyang
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            state: Arc::new(Mutex::new(WriterState {
                date: String::new(),
                file: None,
            })),
        }
    }

    /// 按 `date` 打开（追加模式）当日日志文件并替换共享句柄，顺带按 `RETENTION_DAYS` 清理过期日志。
    /// 目录创建、文件打开或锁中毒时返回 io 错误。
    ///
    /// @author chiangyang
    fn ensure_open(&self, date: &str) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(log_file_name(date));
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        if let Some(d) = parse_date(date) {
            prune_old_logs(&self.dir, d, RETENTION_DAYS);
        }
        let mut st = self
            .state
            .lock()
            .map_err(|_| io::Error::other("log writer lock poisoned"))?;
        st.date = date.to_string();
        st.file = Some(file);
        Ok(())
    }
}

impl Write for DailyLogWriter {
    /// 写入缓冲；日期已变或尚未打开文件时先切换到当日文件。按 `write_all` 语义整段写入，
    /// 成功返回 `buf.len()`。
    ///
    /// @author chiangyang
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let date = today_string();
        let mut st = self
            .state
            .lock()
            .map_err(|_| io::Error::other("log writer lock poisoned"))?;
        if st.date != date || st.file.is_none() {
            // 跨日或首次写入：先释放锁再做文件 IO 与清理，完成后重新加锁取句柄
            drop(st);
            self.ensure_open(&date)?;
            st = self
                .state
                .lock()
                .map_err(|_| io::Error::other("log writer lock poisoned"))?;
        }
        match st.file.as_mut() {
            Some(f) => {
                f.write_all(buf)?;
                Ok(buf.len())
            }
            None => Err(io::Error::other("log file unavailable")),
        }
    }

    /// 刷盘已打开的文件；尚未打开文件时直接成功。
    ///
    /// @author chiangyang
    fn flush(&mut self) -> io::Result<()> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| io::Error::other("log writer lock poisoned"))?;
        if let Some(f) = st.file.as_mut() {
            f.flush()?;
        }
        Ok(())
    }
}

/// 给 `tracing_subscriber::fmt().with_writer(...)` 用的 `MakeWriter` 适配。
///
/// @author chiangyang
pub struct LogWriterMaker(DailyLogWriter);

impl<'a> MakeWriter<'a> for LogWriterMaker {
    type Writer = DailyLogWriter;

    /// 每次返回共享同一底层文件的写入器克隆。
    ///
    /// @author chiangyang
    fn make_writer(&'a self) -> Self::Writer {
        self.0.clone()
    }
}

/// 初始化全局 tracing 日志（Windows GUI 子系统无控制台，只写文件；RUST_LOG 可覆盖级别）。
///
/// @author chiangyang
pub fn init(data_dir: &Path) -> bool {
    let dir = app_log_dir(data_dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    if let Some(today) = parse_date(&today_string()) {
        prune_old_logs(&dir, today, RETENTION_DAYS);
    }
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let writer = DailyLogWriter::new(dir);
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_ansi(false)
        .with_writer(LogWriterMaker(writer))
        .try_init()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_path_is_under_app_data_logs_app_and_rotates_by_date() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_file_path(dir.path(), "2027-01-01");
        assert_eq!(
            path,
            dir.path()
                .join("logs")
                .join("app")
                .join("specpilot.log.2027-01-01")
        );
        assert_eq!(log_file_name("2027-01-02"), "specpilot.log.2027-01-02");
    }

    #[test]
    fn prunes_logs_older_than_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path()).unwrap();
        for day in [
            "2026-12-25",
            "2026-12-26",
            "2026-12-27",
            "2026-12-28",
            "2026-12-29",
            "2026-12-30",
            "2026-12-31",
            "2027-01-01",
            "2027-01-02",
        ] {
            std::fs::write(dir.path().join(log_file_name(day)), "x").unwrap();
        }
        // 其它文件（如进程日志）不受影响
        std::fs::write(dir.path().join("not-a-log.txt"), "keep").unwrap();

        let today = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let removed = prune_old_logs(dir.path(), today, RETENTION_DAYS);
        assert_eq!(removed, 2, "应删除 12-25 与 12-26");
        assert!(!dir.path().join(log_file_name("2026-12-25")).exists());
        assert!(!dir.path().join(log_file_name("2026-12-26")).exists());
        for day in [
            "2026-12-27",
            "2026-12-28",
            "2026-12-29",
            "2026-12-30",
            "2026-12-31",
            "2027-01-01",
            "2027-01-02",
        ] {
            assert!(dir.path().join(log_file_name(day)).exists(), "{day} 应保留");
        }
        assert!(dir.path().join("not-a-log.txt").exists());
    }

    #[test]
    fn writer_writes_to_dated_file_in_app_log_dir() {
        let dir = tempfile::tempdir().unwrap();
        let log_dir = app_log_dir(dir.path());
        let mut w = DailyLogWriter::new(log_dir.clone());
        w.write_all(b"hello specpilot log\n").unwrap();
        w.flush().unwrap();
        let today = today_string();
        let path = log_dir.join(log_file_name(&today));
        assert!(path.is_file(), "应创建当日日志文件 {}", path.display());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("hello specpilot log"));
    }

    #[test]
    fn redacts_before_env_debug_output() {
        let raw = format!(
            "agent=claude env ANTHROPIC_API_KEY={} OPENAI_API_KEY={}",
            "sk-ant-api03-ABCDEFGH12345678", "sk-proj-SUPERSECRETVALUE"
        );
        let line = crate::redact::redact(&raw);
        assert!(!line.contains("sk-ant-api03-ABCDEFGH12345678"));
        assert!(!line.contains("SUPERSECRETVALUE"));
        assert!(line.contains("***"));
    }
}
