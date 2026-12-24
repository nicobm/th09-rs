//! Failure reports for players: `th09.log` (warnings and up) and `last_error.txt` from panics and start-up errors.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

pub const LAST_ERROR: &str = "last_error.txt";
pub const LOG_FILE: &str = "th09.log";
// The log stops growing here; the run's first warnings are the useful ones.
const LOG_MAX: u64 = 256 * 1024;
// Warnings kept in memory and copied into `last_error.txt`.
const TAIL: usize = 30;

#[derive(Default)]
struct State {
    dir: Option<std::path::PathBuf>,
    file: Option<std::fs::File>,
    written: u64,
    tail: VecDeque<String>,
    #[cfg(test)]
    panic_owner: Option<std::thread::ThreadId>,
}

static STATE: Mutex<State> = Mutex::new(State {
    dir: None,
    file: None,
    written: 0,
    tail: VecDeque::new(),
    #[cfg(test)]
    panic_owner: None,
});

// Nothing panics while the lock is held (lines are formatted before), so a poisoned lock is still consistent.
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

// A logger that also keeps warnings and errors: in `th09.log` and in the tail for `last_error.txt`.
pub struct Tee {
    inner: Box<dyn log::Log>,
}

impl Tee {
    // Installs `inner` (which filters itself) behind the tee; warnings and up always pass.
    pub fn install(inner: Box<dyn log::Log>, inner_max: log::LevelFilter) {
        if log::set_boxed_logger(Box::new(Tee { inner })).is_ok() {
            log::set_max_level(inner_max.max(log::LevelFilter::Warn));
        }
    }
}

impl log::Log for Tee {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Warn || self.inner.enabled(m)
    }

    fn log(&self, r: &log::Record<'_>) {
        if self.inner.enabled(r.metadata()) {
            self.inner.log(r);
        }
        if r.level() <= log::Level::Warn {
            record(&format!(
                "{} {} {}: {}",
                now(),
                r.level(),
                r.target(),
                r.args()
            ));
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

fn record(line: &str) {
    let mut s = state();
    if s.tail.len() == TAIL {
        s.tail.pop_front();
    }
    s.tail.push_back(line.to_owned());
    if s.written < LOG_MAX {
        use std::io::Write;
        let n = line.len() as u64 + 1;
        if let Some(f) = s.file.as_mut()
            && writeln!(f, "{line}").is_ok()
        {
            s.written += n;
        }
    }
}

// The config folder for `th09.log` and `last_error.txt`; the log starts empty for this run.
pub fn set_dir(dir: Option<&std::path::Path>) {
    let file = dir.and_then(|d| {
        std::fs::create_dir_all(d).ok()?;
        std::fs::File::create(d.join(LOG_FILE)).ok()
    });
    let mut s = state();
    s.dir = dir.map(std::path::Path::to_path_buf);
    s.file = file;
    s.written = 0;
}

// Panics write `last_error.txt` (with a backtrace), then run the previous hook.
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        #[cfg(test)]
        let mine = state().panic_owner == Some(std::thread::current().id());
        #[cfg(not(test))]
        let mine = true;
        if mine {
            report("panic", &info.to_string(), Some(&bt.to_string()));
        }
        prev(info);
    }));
}

// The report text: time, version, what failed, the backtrace and the last warnings.
pub fn report_text(kind: &str, msg: &str, backtrace: Option<&str>, tail: &[String]) -> String {
    let mut t = format!(
        "th09 last error\ntime: {}\nversion: {}\nplatform: {}-{}\n\n{kind}:\n{msg}\n",
        now(),
        crate::startup::version_line(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    if let Some(bt) = backtrace.filter(|b| !b.trim().is_empty()) {
        t.push_str("\nbacktrace:\n");
        t.push_str(bt);
        t.push('\n');
    }
    if !tail.is_empty() {
        t.push_str("\nlast warnings:\n");
        for l in tail {
            t.push_str(l);
            t.push('\n');
        }
    }
    t
}

// Writes `last_error.txt`; returns the file written.
pub fn report(kind: &str, msg: &str, backtrace: Option<&str>) -> Option<std::path::PathBuf> {
    let tail: Vec<String> = state().tail.iter().cloned().collect();
    let text = report_text(kind, msg, backtrace, &tail);
    let dir = state().dir.clone()?;
    let path = dir.join(LAST_ERROR);
    match crate::platform::write_atomic(&path, text.as_bytes()) {
        Ok(()) => Some(path),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            None
        }
    }
}

// The previous run's report in `dir`, if any.
pub fn last_error(dir: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(dir.join(LAST_ERROR))
        .ok()
        .filter(|t| !t.trim().is_empty())
}

pub fn clear_last_error(dir: &std::path::Path) {
    let _ = std::fs::remove_file(dir.join(LAST_ERROR));
}

// The failure line of a report: the text after the `panic:` / `start-up failure:` heading.
pub fn headline(report: &str) -> &str {
    let Some((_, body)) = report
        .split_once("\n\n")
        .and_then(|(_, b)| b.split_once(":\n"))
    else {
        return report.trim();
    };
    let end = ["\nbacktrace:\n", "\nlast warnings:\n"]
        .iter()
        .filter_map(|m| body.find(m))
        .min()
        .unwrap_or(body.len());
    body[..end].trim()
}

fn now() -> String {
    crate::datetime::format_local_now()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_and_headline() {
        let t = report_text(
            "start-up failure",
            "th09.dat: not found\nsecond line",
            Some("  0: main"),
            &["w1".into()],
        );
        assert!(
            t.contains(&format!("version: {}", crate::version::label()))
                && t.contains("backtrace:\n  0: main")
                && t.ends_with("w1\n")
        );
        assert_eq!(headline(&t), "th09.dat: not found\nsecond line");
        let t = report_text("panic", "boom", None, &[]);
        assert!(!t.contains("backtrace") && !t.contains("last warnings"));
        assert_eq!(headline(&t), "boom");
    }

    #[test]
    fn log_file_and_report() {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                state().panic_owner = None;
                set_dir(None);
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "th09-crashlog-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _guard = Guard;
        state().panic_owner = Some(std::thread::current().id());
        set_dir(Some(&dir));
        record("2026 WARN x: first");
        let path = report("start-up failure", "no adapter", None).unwrap();
        let text = last_error(&dir).unwrap();
        assert!(text.contains("no adapter") && text.contains("first"));
        assert!(
            std::fs::read_to_string(dir.join(LOG_FILE))
                .unwrap()
                .contains("first")
        );
        clear_last_error(&dir);
        assert!(!path.exists() && last_error(&dir).is_none());
        install_panic_hook();
        assert!(std::panic::catch_unwind(|| panic!("boom")).is_err());
        drop(std::panic::take_hook());
        let text = last_error(&dir).unwrap();
        assert!(text.contains("panic:\n") && text.contains("boom") && text.contains("backtrace:"));
        drop(_guard);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
