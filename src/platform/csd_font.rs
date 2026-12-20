//! Pure-Rust Wayland CSD font selector for Japanese window titles.
//!
//! Compositors without server-side decorations (such as GNOME / Mutter) draw
//! window title bars via `winit`'s `sctk-adwaita` (`ab_glyph`), which queries
//! `fc-match` for a single font without glyph fallback. When the default UI
//! font lacks kanji glyphs, we locate a system CJK+Latin font using `ab_glyph`
//! and point `FONTCONFIG_FILE` at a tiny temporary font directory containing
//! only that font so both kanji and Latin characters render cleanly.

use std::path::{Path, PathBuf};

fn font_supports_title(path: &Path, title: &str) -> bool {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont};

    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };

    let check_weight = |bold: bool| -> bool {
        let Ok(mut font) = FontRef::try_from_slice(&bytes) else {
            return false;
        };
        if bold {
            font.set_variation(b"wght", 700.0);
        }
        if font.pt_to_px_scale(11.0).is_none() {
            return false;
        }
        let scaled = font.as_scaled(PxScale::from(16.0));
        for c in title.chars() {
            if c.is_control() {
                continue;
            }
            if font.glyph_id(c).0 == 0 {
                return false;
            }
            if !c.is_whitespace() && scaled.outline_glyph(scaled.scaled_glyph(c)).is_none() {
                return false;
            }
        }
        true
    };

    check_weight(false) && check_weight(true)
}

fn cjk_font_sort_key(path: &Path) -> (u8, String) {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let tier = if lower.contains("sans") && !lower.contains("mono") {
        0
    } else if lower.contains("gothic") || lower.contains("wqy") || lower.contains("droidsansfallback")
    {
        1
    } else if !lower.contains("serif") && !lower.contains("mono") {
        2
    } else if lower.contains("serif") {
        3
    } else {
        4
    };
    (tier, lower)
}

fn collect_cjk_font_candidates_in_dir(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    const INDICATORS: &[&str] = &[
        "cjk",
        "droidsansfallback",
        "wqy",
        "japan",
        "ipa",
        "gothic",
        "han",
        "mplus",
        "vlgothic",
    ];
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_cjk_font_candidates_in_dir(&path, out, depth + 1);
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "ttc" | "otf") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if INDICATORS.iter().any(|ind| lower.contains(ind)) {
            out.push(path);
        }
    }
}

pub fn find_cjk_latin_font(title: &str) -> Option<PathBuf> {
    const FAST_CANDIDATES: &[&str] = &[
        "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/wqy-microhei-fonts/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
        "/usr/share/fonts/google-noto-serif-cjk-vf-fonts/NotoSerifCJK-VF.ttc",
    ];

    for &candidate in FAST_CANDIDATES {
        let p = Path::new(candidate);
        if p.is_file() && font_supports_title(p, title) {
            return Some(p.to_path_buf());
        }
    }

    if let Ok(output) = std::process::Command::new("fc-list")
        .args([":lang=ja", "-f", "%{file}\n"])
        .output()
        && output.status.success()
    {
        let mut paths: Vec<PathBuf> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .collect();
        paths.sort_by_key(|p| cjk_font_sort_key(p));
        paths.dedup();
        for p in paths {
            if font_supports_title(&p, title) {
                return Some(p);
            }
        }
    }

    let mut roots = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/fonts"));
    }
    let mut walked = Vec::new();
    for root in &roots {
        collect_cjk_font_candidates_in_dir(root, &mut walked, 0);
    }
    walked.sort_by_key(|p| cjk_font_sort_key(p));
    walked.dedup();
    walked.into_iter().find(|p| font_supports_title(p, title))
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn write_csd_fontconfig(base: &Path, font_path: &Path) -> Option<PathBuf> {
    let font_dir = base.join("fonts");
    let cache_dir = base.join("cache");
    std::fs::create_dir_all(&font_dir).ok()?;
    std::fs::create_dir_all(&cache_dir).ok()?;

    let ext = font_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("ttf");
    let link_path = font_dir.join(format!("title.{ext}"));
    let _ = std::fs::remove_file(&link_path);
    if std::os::unix::fs::symlink(font_path, &link_path).is_err() {
        std::fs::copy(font_path, &link_path).ok()?;
    }

    let conf_path = base.join("fonts.conf");
    let conf = format!(
        "<?xml version=\"1.0\"?>\n<fontconfig><dir>{}</dir><cachedir>{}</cachedir></fontconfig>\n",
        xml_escape(&font_dir.to_string_lossy()),
        xml_escape(&cache_dir.to_string_lossy()),
    );
    std::fs::write(&conf_path, conf).ok()?;
    Some(conf_path)
}

/// Writes a fontconfig file pointing at a single verified CJK+Latin font for
/// Wayland CSD window title bars, returning its path for the caller to put in
/// `FONTCONFIG_FILE` in a re-executed process.
pub fn configure(title: &str) -> Option<std::path::PathBuf> {
    if std::env::var_os("FONTCONFIG_FILE").is_some() || title.is_ascii() {
        return None;
    }
    let font_path = find_cjk_latin_font(title)?;
    let base = std::env::temp_dir().join(format!("th09-csd-font-{}", std::process::id()));
    write_csd_fontconfig(&base, &font_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csd_font_supports_th09_window_title() {
        let title = crate::app::WINDOW_TITLE;
        let Some(font_path) = find_cjk_latin_font(title) else {
            return;
        };
        assert!(
            font_supports_title(&font_path, title),
            "selected font {} does not support full title",
            font_path.display()
        );
    }

    #[test]
    fn csd_fontconfig_override_writes_valid_conf() {
        let title = crate::app::WINDOW_TITLE;
        let Some(font_path) = find_cjk_latin_font(title) else {
            return;
        };
        let base = std::env::temp_dir().join(format!("th09-csd-font-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let conf_path = write_csd_fontconfig(&base, &font_path).expect("write_csd_fontconfig");
        assert!(conf_path.is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}
