//! Minimal pure-Rust stderr logger reading `RUST_LOG` directives.
//!
//! Replaces `env_logger`/`env_filter`/terminal-color crates with a compact
//! directive parser: a default level plus optional `target=level` entries
//! matched by module-path prefix.

use log::{LevelFilter, Log, Metadata, Record};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Directive {
    target: Option<String>,
    level: LevelFilter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StderrLogger {
    directives: Vec<Directive>,
    default: LevelFilter,
}

fn parse_level(value: &str) -> Option<LevelFilter> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Some(LevelFilter::Off),
        "error" => Some(LevelFilter::Error),
        "warn" | "warning" => Some(LevelFilter::Warn),
        "info" => Some(LevelFilter::Info),
        "debug" => Some(LevelFilter::Debug),
        "trace" => Some(LevelFilter::Trace),
        _ => None,
    }
}

impl Default for StderrLogger {
    fn default() -> Self {
        Self::from_spec(None)
    }
}

impl StderrLogger {
    pub fn from_env() -> Self {
        let spec = std::env::var("RUST_LOG").ok();
        Self::from_spec(spec.as_deref())
    }

    pub fn from_spec(spec: Option<&str>) -> Self {
        let mut default = LevelFilter::Error;
        let mut directives = Vec::new();
        if let Some(spec) = spec {
            for part in spec.split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                if let Some((target, level)) = part.split_once('=') {
                    if let Some(level) = parse_level(level) {
                        let target = target.trim();
                        if !target.is_empty() {
                            directives.push(Directive {
                                target: Some(target.to_owned()),
                                level,
                            });
                        }
                    }
                } else if let Some(level) = parse_level(part) {
                    default = level;
                } else if !part.contains('/') {
                    // `target` without a level means trace for that target.
                    directives.push(Directive {
                        target: Some(part.to_owned()),
                        level: LevelFilter::Trace,
                    });
                }
            }
        }
        Self {
            directives,
            default,
        }
    }

    pub fn filter(&self) -> LevelFilter {
        let mut selected = self.default;
        for directive in &self.directives {
            if directive.level > selected {
                selected = directive.level;
            }
        }
        selected
    }

    fn enabled_for(&self, target: &str, level: LevelFilter) -> bool {
        let mut selected = self.default;
        let mut best_len = 0usize;
        for directive in &self.directives {
            let Some(name) = directive.target.as_deref() else {
                continue;
            };
            let matches = target == name
                || target
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with("::"));
            if matches && name.len() >= best_len {
                selected = directive.level;
                best_len = name.len();
            }
        }
        level <= selected
    }
}

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.enabled_for(metadata.target(), metadata.level().to_level_filter())
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        eprintln!(
            "{} {} {}: {}",
            crate::datetime::format_local_now(),
            record.level(),
            record.target(),
            record.args()
        );
    }

    fn flush(&self) {}
}

/// Fixed capacity of the native `GameErrorContext::buffer` (`0x2000` bytes).
pub const ERROR_CONTEXT_BUFFER_SIZE: usize = 0x2000;
const ERROR_CONTEXT_FLUSH_SEPARATOR: &str =
    "---------------------------------------------------------- \r\n";

/// Safe translation of `GameErrorContext`: bounded NUL-terminated message
/// buffer, `Log`/`Fatal` accumulation, `ResetContext` and file-backed
/// `Flush` (replacing Win32 `MessageBoxA` with a formatted error log).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameErrorContext {
    buffer: Vec<u8>,
    len: usize,
    show_message_box: bool,
}

impl Default for GameErrorContext {
    fn default() -> Self {
        Self::new()
    }
}

impl GameErrorContext {
    /// `GameErrorContext::GameErrorContext`.
    pub fn new() -> Self {
        let mut buffer = vec![0u8; ERROR_CONTEXT_BUFFER_SIZE];
        buffer[0] = 0;
        Self {
            buffer,
            len: 0,
            show_message_box: false,
        }
    }

    /// `GameErrorContext::ResetContext`: clear the accumulated text.
    pub fn reset_context(&mut self) {
        self.len = 0;
        self.buffer[0] = 0;
    }

    fn append(&mut self, message: &str) {
        let tmp = message.as_bytes();
        if self.len.saturating_add(tmp.len()) < ERROR_CONTEXT_BUFFER_SIZE - 1 {
            self.buffer[self.len..self.len + tmp.len()].copy_from_slice(tmp);
            self.len += tmp.len();
            self.buffer[self.len] = 0;
        }
    }

    /// `GameErrorContext::Log`: append a message when it fits, keeping the
    /// buffer NUL-terminated (the input is returned unchanged like `fmt`).
    pub fn log<'a>(&mut self, message: &'a str) -> &'a str {
        self.append(message);
        message
    }

    /// `GameErrorContext::Fatal`: append and request the fatal dialog.
    pub fn fatal<'a>(&mut self, message: &'a str) -> &'a str {
        self.append(message);
        self.show_message_box = true;
        message
    }

    /// `GameErrorContext::Flush`: write the accumulated text to `log.txt`
    /// after appending the separator marker; an empty context does nothing.
    pub fn flush(&mut self) -> std::io::Result<()> {
        self.flush_to(std::path::Path::new("log.txt"))
    }

    /// Testable form of `Flush` with an explicit output path.
    pub fn flush_to(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        if self.len == 0 {
            return Ok(());
        }
        self.log(ERROR_CONTEXT_FLUSH_SEPARATOR);
        let text = self.message();
        if self.show_message_box {
            log::error!("GameErrorContext: {}", text.trim_end());
        }
        std::fs::write(path, text.as_bytes())
    }

    /// Current accumulated bytes (without the terminator).
    pub fn bytes(&self) -> &[u8] {
        &self.buffer[..self.len]
    }

    /// Current accumulated text decoded lossily for diagnostics.
    pub fn message(&self) -> String {
        String::from_utf8_lossy(self.bytes()).into_owned()
    }

    pub fn show_message_box(&self) -> bool {
        self.show_message_box
    }

    pub fn buffer_capacity(&self) -> usize {
        self.buffer.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_target_directives() {
        let logger = StderrLogger::from_spec(Some("warn,th09::app=debug,other=trace"));
        assert_eq!(logger.default, LevelFilter::Warn);
        assert_eq!(logger.filter(), LevelFilter::Trace);
        assert!(logger.enabled_for("th09::app", LevelFilter::Debug));
        assert!(!logger.enabled_for("th09::app::sub", LevelFilter::Trace));
        assert!(logger.enabled_for("th09::core", LevelFilter::Warn));
        assert!(!logger.enabled_for("th09::core", LevelFilter::Info));
        assert!(logger.enabled_for("other", LevelFilter::Trace));
        assert_eq!(StderrLogger::from_spec(None).filter(), LevelFilter::Error);
        assert_eq!(
            StderrLogger::from_spec(Some("off")).filter(),
            LevelFilter::Off
        );
    }

    #[test]
    fn game_error_context_log_fatal_limit_reset_and_flush() {
        let mut context = GameErrorContext::new();
        assert_eq!(context.buffer_capacity(), ERROR_CONTEXT_BUFFER_SIZE);
        assert!(!context.show_message_box());
        let dir = std::env::temp_dir().join(format!(
            "th09-error-context-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("log.txt");

        // Empty flush does nothing and creates no file.
        context.flush_to(&path).expect("empty flush");
        assert!(!path.exists());

        assert_eq!(context.log("first "), "first ");
        assert_eq!(context.fatal("fatal\r\n"), "fatal\r\n");
        assert!(context.show_message_box());
        assert_eq!(context.message(), "first fatal\r\n");
        context.flush_to(&path).expect("flush");
        let expected = format!(
            "first fatal\r\n{}",
            ERROR_CONTEXT_FLUSH_SEPARATOR
        );
        assert_eq!(context.message(), expected);
        assert_eq!(
            std::fs::read_to_string(&path).expect("log.txt"),
            expected
        );

        // Reset clears the buffer but preserves the dialog flag.
        context.reset_context();
        assert_eq!(context.message(), "");
        assert!(context.show_message_box());
        assert_eq!(context.bytes(), b"");
        assert_eq!(context.bytes().len(), 0);

        // The fixed buffer accepts text only when len + tmp < 0x1FFF and
        // silently drops later appends once full.
        let prefix = "a".repeat(0x1FFE);
        assert_eq!(context.log(&prefix).len(), 0x1FFE);
        assert_eq!(context.bytes().len(), 0x1FFE);
        context.log("xxxxx");
        assert_eq!(context.bytes().len(), 0x1FFE);
        assert_eq!(context.bytes().last(), Some(&b'a'));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
