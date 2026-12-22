//! Build/version identity printed by `th09 --version`.

/// Canonical release version from the repository root `VERSION` file.
pub const VERSION: &str = env!("TH09_VERSION");

/// Short git commit embedded at build time, with `-dirty` when tracked files
/// were modified, or `unknown` when built outside a git checkout.
pub const GIT_COMMIT: &str = env!("TH09_GIT_COMMIT");

/// Single-line terminal version label.
pub fn label() -> String {
    format!("th09 {VERSION} (commit {GIT_COMMIT})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_contains_package_and_build_identity() {
        let text = label();
        assert_eq!(text, format!("th09 {VERSION} (commit {GIT_COMMIT})"));
        assert!(text.starts_with("th09 "));
        assert!(text.contains(" (commit "));
        assert!(text.ends_with(')'));
    }

    #[test]
    fn version_file_matches_package_version() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
