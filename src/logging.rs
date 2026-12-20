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
}
