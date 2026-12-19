use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use time::{macros::format_description, Date, Duration, OffsetDateTime};

const DAYS: i64 = 7;
const DAILY_LIMIT: u64 = 10 * 1024 * 1024;
const LINE_LIMIT: usize = 512;
const DISPLAY_LINES: usize = 400;
static LOG_LOCK: Mutex<()> = Mutex::new(());

fn now() -> OffsetDateTime {
    OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc())
}

fn path(dir: &Path, date: Date) -> PathBuf {
    dir.join(format!("rj-{date}.log"))
}

// Delete only our own daily files. Clean up after long periods of inactivity too.
fn prune(dir: &Path, today: Date) {
    let Ok(files) = fs::read_dir(dir) else { return };
    let oldest = today - Duration::days(DAYS - 1);
    for file in files.flatten() {
        let name = file.file_name();
        let Some(stamp) = name
            .to_str()
            .and_then(|s| s.strip_prefix("rj-").or_else(|| s.strip_prefix("jmu-"))?.strip_suffix(".log"))
        else {
            continue;
        };
        let Ok(date) = Date::parse(stamp, format_description!("[year]-[month]-[day]")) else {
            continue;
        };
        if date < oldest && file.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Only fixed events from the daemon are accepted here. Never pass user input,
/// a raw protocol response, or a driver error containing machine-specific data.
pub fn append_log(dir: &Path, line: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Logging must not interfere with authentication, even when the disk is full.
    let _ = append(dir, line, now());
}

fn append(dir: &Path, event: &str, at: OffsetDateTime) -> io::Result<()> {
    if event.trim().is_empty() || event.chars().any(char::is_control) {
        return Ok(());
    }
    let (hour, minute, second) = at.to_hms();
    let line = format!("{} {hour:02}:{minute:02}:{second:02}  {event}\n", at.date());
    if line.len() > LINE_LIMIT {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let file_path = path(dir, at.date());
    if !file_path.exists() {
        prune(dir, at.date());
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file_path)?;
    if file.metadata()?.len() <= DAILY_LIMIT - line.len() as u64 {
        file.write_all(line.as_bytes())?;
    }
    Ok(())
}

/// Returns up to 400 lines oldest first, even across midnight. Reading is bounded
/// by LINE_LIMIT per requested line, independent of the total size of old logs.
pub fn read_logs(dir: &Path) -> Vec<String> {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    recent(dir, now().date())
}

fn recent(dir: &Path, today: Date) -> Vec<String> {
    prune(dir, today);
    let mut lines = Vec::new();
    for day in 0..DAYS {
        let remaining = DISPLAY_LINES - lines.len();
        if remaining == 0 {
            break;
        }
        if let Ok(file) = File::open(path(dir, today - Duration::days(day))) {
            let _ = read_tail(file, remaining, &mut lines);
        }
    }
    lines.reverse();
    lines
}

fn read_tail(mut file: File, remaining: usize, lines: &mut Vec<String>) -> io::Result<()> {
    let limit = (remaining * LINE_LIMIT) as u64;
    let offset = file.metadata()?.len().saturating_sub(limit);
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf)?;
    let mut entries = buf.rsplit(|&b| b == b'\n').filter(|part| !part.is_empty());
    for line in entries.by_ref().take(remaining) {
        if let Ok(s) = std::str::from_utf8(line) {
            lines.push(s.to_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn rotate_by_local_date_and_preserve_other_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let at = datetime!(2026-05-10 00:02 +08:00);
        fs::write(dir.join("other.log"), "保留").unwrap();
        fs::write(dir.join("rj-invalid.log"), "保留").unwrap();
        for day in (0..9).rev() {
            append(dir, "认证成功", at - Duration::days(day)).unwrap();
        }
        let lines = recent(dir, at.date());
        assert_eq!(lines.len(), 7);
        assert!(lines[0].starts_with("2026-05-04 00:02:00"));
        assert!(!path(dir, at.date() - Duration::days(7)).exists());
        assert!(dir.join("other.log").exists());
        assert!(dir.join("rj-invalid.log").exists());
    }

    #[test]
    fn bounded_chronological_tail_across_midnight() {
        let tmp = tempfile::tempdir().unwrap();
        let at = datetime!(2026-05-10 00:02 +08:00);
        for i in 0..410 {
            append(
                tmp.path(),
                &format!("测试 {i}"),
                at - Duration::seconds(410 - i),
            )
            .unwrap();
        }
        let lines = recent(tmp.path(), at.date());
        assert_eq!(lines.len(), DISPLAY_LINES);
        assert!(lines[0].ends_with("测试 10"));
        assert!(lines.last().unwrap().ends_with("测试 409"));
    }

    #[test]
    fn rejects_multiline_input_and_never_exceeds_daily_quota() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        append_log(dir, "第一行\n伪造事件");
        assert!(read_logs(dir).is_empty());
        let at = now();
        let file = File::create(path(dir, at.date())).unwrap();
        file.set_len(DAILY_LIMIT - 1).unwrap();
        append(dir, "未连接", at).unwrap();
        assert_eq!(file.metadata().unwrap().len(), DAILY_LIMIT - 1);
    }
}
