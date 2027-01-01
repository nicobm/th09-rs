//! Text_RenderToVm 0x4663B0 rasteriser (10 §6): 2× work surface, 4-offset black outline, colour at the centre, exact D3DX TRIANGLE 2:1 into A4R4G4B4.
//! Renderer side: `Gfx` runs it for `ResCmd::Text`; core never rasterises or reads fonts.
//! SPEC-GAP: GDI "ＭＳ ゴシック" pixels are not reproducible; a system Japanese font is used.

// Port font metric, no spec section: baseline of the glyph cell as a fraction of the cell height (MS Gothic ascent ≈ 0.86 em).
const BASELINE: f32 = 0.86;

// `Default`: no font (blank text); `Raster::new` does the font search.
#[derive(Default)]
pub struct Raster {
    // Japanese-CJK faces first, followed by any fallback faces needed for
    // Latin/ASCII glyphs (some minimal systems only ship DroidSansJapanese or
    // DroidSansFallbackFull, whose Latin coverage is incomplete).
    fonts: Vec<Face>,
}

// Port-only font search order; TH09_FONT overrides it.
pub const FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Medium.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/wqy-microhei-fonts/wqy-microhei.ttc",
    "/usr/share/fonts/google-droid-sans-fonts/DroidSansJapanese.ttf",
    "/usr/share/fonts/droid/DroidSansJapanese.ttf",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    "/usr/share/fonts/google-noto-serif-cjk-vf-fonts/NotoSerifCJK-VF.ttc",
];

// Common Latin-only fallbacks used when the CJK face lacks ASCII/Latin glyphs.
pub const LATIN_FONT_PATHS: &[&str] = &[
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/google-noto-vf/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/open-sans/OpenSans-Regular.ttf",
    "/usr/share/fonts/abattis-cantarell-fonts/Cantarell-Regular.ttf",
    "/usr/share/fonts/abattis-cantarell-vf-fonts/Cantarell-VF.otf",
    "/usr/share/fonts/urw-base35/NimbusSans-Regular.otf",
];

// Characters present across the game's Japanese menu/comment text plus ASCII.
const COVERAGE_PROBE: &str = "A1 az09 .,:;!?()-_/ あア漢字～　（）？";

// A parsed face; system fonts borrow the process-wide bytes.
pub type Face = ab_glyph::FontArc;

// Each system font file is read once per process and kept for its lifetime: game text shares the bytes.
static READ: std::sync::Mutex<Vec<(String, &'static [u8])>> = std::sync::Mutex::new(Vec::new());

fn read_once(path: &str) -> Option<&'static [u8]> {
    let mut read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, b)) = read.iter().find(|(p, _)| p == path) {
        return Some(b);
    }
    let bytes: &'static [u8] = Vec::leak(std::fs::read(path).ok()?);
    log::info!("CJK font: {path} ({} KiB)", bytes.len() / 1024);
    read.push((path.to_owned(), bytes));
    Some(bytes)
}

// The first of `font` (TH09_FONT) and FONT_PATHS that reads and parses; the file stays in memory once read.
pub fn system_font(font: Option<&str>) -> Option<&'static [u8]> {
    font.filter(|p| !p.is_empty())
        .into_iter()
        .chain(FONT_PATHS.iter().copied())
        .find_map(|p| {
            read_once(p).filter(|b| ab_glyph::FontRef::try_from_slice_and_index(b, 0).is_ok())
        })
}

fn font_file_parses(path: &str) -> bool {
    read_once(path).is_some_and(|bytes| {
        ab_glyph::FontRef::try_from_slice_and_index(bytes, 0).is_ok()
    })
}

const FONT_EXTENSIONS: &[&str] = &["ttf", "ttc", "otf", "otc"];
const CJK_FONT_INDICATORS: &[&str] = &[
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

fn push_unique_root(roots: &mut Vec<std::path::PathBuf>, path: std::path::PathBuf) {
    if path.is_absolute() && !roots.contains(&path) {
        roots.push(path);
    }
}

// Pure-Rust replacement for fc-list/fc-match: the same standard font
// directories fontconfig scans, plus XDG data directories and ~/.fonts.
fn font_search_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    push_unique_root(&mut roots, std::path::PathBuf::from("/usr/share/fonts"));
    push_unique_root(
        &mut roots,
        std::path::PathBuf::from("/usr/local/share/fonts"),
    );
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        let xdg = std::path::PathBuf::from(xdg);
        if xdg.is_absolute() {
            push_unique_root(&mut roots, xdg.join("fonts"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        if home.is_absolute() {
            push_unique_root(&mut roots, home.join(".local/share/fonts"));
            push_unique_root(&mut roots, home.join(".fonts"));
        }
    }
    if let Some(dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&dirs) {
            if dir.is_absolute() {
                push_unique_root(&mut roots, dir.join("fonts"));
            }
        }
    } else {
        for dir in ["/usr/local/share", "/usr/share"] {
            push_unique_root(&mut roots, std::path::PathBuf::from(dir).join("fonts"));
        }
    }
    roots
}

fn collect_font_files(dir: &std::path::Path, out: &mut Vec<String>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_font_files(&path, out, depth + 1);
            continue;
        }
        // Follow font-file symlinks, but skip directory symlinks so a cyclic
        // font directory cannot recurse forever.
        if kind.is_symlink() && path.is_dir() {
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        if !FONT_EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
        {
            continue;
        }
        if let Some(path) = path.to_str() {
            out.push(path.to_owned());
        }
    }
}

fn font_sort_key(path: &str) -> (u8, u8, u8, String) {
    let lower = path.to_ascii_lowercase();
    let cjk = if CJK_FONT_INDICATORS
        .iter()
        .any(|indicator| lower.contains(indicator))
    {
        0
    } else {
        1
    };
    let style = if lower.contains("regular") || lower.contains("medium") {
        0
    } else if lower.contains("bold")
        || lower.contains("black")
        || lower.contains("italic")
        || lower.contains("oblique")
        || lower.contains("thin")
        || lower.contains("light")
    {
        2
    } else {
        1
    };
    let family = if lower.contains("sans") && !lower.contains("mono") {
        0
    } else if lower.contains("gothic")
        || lower.contains("wqy")
        || lower.contains("droidsansfallback")
    {
        1
    } else if !lower.contains("serif") && !lower.contains("mono") {
        2
    } else if lower.contains("serif") {
        3
    } else {
        4
    };
    (cjk, style, family, lower)
}

fn system_font_paths() -> Vec<String> {
    let mut paths = Vec::new();
    for root in font_search_roots() {
        collect_font_files(&root, &mut paths, 0);
    }
    paths.sort_by_key(|path| font_sort_key(path));
    paths.dedup();
    paths
}

fn font_covers_any(path: &str, missing: &[char]) -> bool {
    use ab_glyph::Font;
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let Ok(font) = ab_glyph::FontRef::try_from_slice_and_index(&bytes, 0) else {
        return false;
    };
    missing.iter().any(|&c| font.glyph_id(c).0 != 0)
}

fn probe_covered(fonts: &[Face]) -> bool {
    use ab_glyph::Font;
    COVERAGE_PROBE
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .all(|c| fonts.iter().any(|f| f.glyph_id(c).0 != 0))
}

fn push_system_font(fonts: &mut Vec<Face>, seen: &mut Vec<String>, path: &str) -> bool {
    if seen.iter().any(|p| p == path) || !font_file_parses(path) {
        return false;
    }
    seen.push(path.to_owned());
    let Some(bytes) = read_once(path) else {
        return false;
    };
    let Ok(font) = ab_glyph::FontRef::try_from_slice_and_index(bytes, 0) else {
        return false;
    };
    fonts.push(Face::new(font));
    true
}

/// Loads the primary Japanese-capable font and any fallback faces needed so
/// both Japanese and ASCII/Latin text rasterise on minimal systems.
pub fn system_fonts(font: Option<&str>) -> Vec<Face> {
    let mut fonts = Vec::new();
    let mut seen = Vec::new();
    if let Some(path) = font.filter(|p| !p.is_empty()) {
        push_system_font(&mut fonts, &mut seen, path);
        if probe_covered(&fonts) {
            return fonts;
        }
    }
    for &path in FONT_PATHS {
        push_system_font(&mut fonts, &mut seen, path);
        if probe_covered(&fonts) {
            return fonts;
        }
    }
    use ab_glyph::Font;
    for path in system_font_paths() {
        if probe_covered(&fonts) {
            return fonts;
        }
        if seen.iter().any(|seen_path| seen_path == &path) {
            continue;
        }
        let missing: Vec<char> = COVERAGE_PROBE
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .filter(|&c| !fonts.iter().any(|f| f.glyph_id(c).0 != 0))
            .collect();
        if missing.is_empty() || !font_covers_any(&path, &missing) {
            continue;
        }
        push_system_font(&mut fonts, &mut seen, &path);
    }
    for &path in LATIN_FONT_PATHS {
        push_system_font(&mut fonts, &mut seen, path);
        if probe_covered(&fonts) {
            return fonts;
        }
    }
    fonts
}

impl Raster {
    // `font` = TH09_FONT (`CoreConfig::font`, via `Renderer::set_font`), tried before FONT_PATHS.
    pub fn new(font: Option<&str>) -> Self {
        let fonts = system_fonts(font);
        if fonts.is_empty() {
            log::warn!("no Japanese font found (set TH09_FONT); dialogue text stays blank");
        }
        Self { fonts }
    }

    fn mask(&mut self, s: &str, cell: f32, x: f32, y: f32, w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0u8; w * h];
        let fonts: Vec<&Face> = self.fonts.iter().collect();
        glyph_mask(&fonts, &Run::plain(s, cell, x, y), &mut out, w, h);
        out
    }
}

// One line of text in 2× work-surface pixels: glyph cell height, horizontal scale, pen start, cell top.
struct Run<'a> {
    s: &'a str,
    cell: f32,
    sx: f32,
    x: f32,
    y: f32,
}

impl<'a> Run<'a> {
    fn plain(s: &'a str, cell: f32, x: f32, y: f32) -> Self {
        Self {
            s,
            cell,
            sx: 1.0,
            x,
            y,
        }
    }
}

// The first font of the stack that has a glyph for `ch` (else the first font's .notdef).
fn pick<'f>(fonts: &[&'f Face], ch: char) -> Option<&'f Face> {
    use ab_glyph::Font;
    fonts
        .iter()
        .find(|f| f.glyph_id(ch).0 != 0)
        .or(fonts.first())
        .copied()
}

// Glyph scale of `font` for a cell `cell` px high (the em box fills the cell like GDI's character height).
fn font_scale(font: &Face, cell: f32, sx: f32) -> ab_glyph::PxScale {
    use ab_glyph::Font;
    let em = font.units_per_em().unwrap_or(1000.0);
    let v = cell * font.height_unscaled() / em;
    ab_glyph::PxScale { x: v * sx, y: v }
}

// Coverage of run `r` max-blended into the w×h buffer `out`.
fn glyph_mask(fonts: &[&Face], r: &Run, out: &mut [u8], w: usize, h: usize) {
    use ab_glyph::{Font, ScaleFont, point};
    let mut pen = r.x;
    for ch in r.s.chars() {
        let Some(font) = pick(fonts, ch) else { return };
        let scale = font_scale(font, r.cell, r.sx);
        let id = font.glyph_id(ch);
        let g = id.with_scale_and_position(scale, point(pen, r.y + r.cell * BASELINE));
        pen += font.as_scaled(scale).h_advance(id);
        let Some(o) = font.outline_glyph(g) else {
            continue;
        };
        let b = o.px_bounds();
        o.draw(|gx, gy, c| {
            let (px, py) = (
                b.min.x as i32 + gx.cast_signed(),
                b.min.y as i32 + gy.cast_signed(),
            );
            if let (Ok(px), Ok(py)) = (usize::try_from(px), usize::try_from(py))
                && px < w
                && py < h
            {
                let v = &mut out[py * w + px];
                *v = (*v).max(coverage_u8(c));
            }
        });
    }
}

// Glyph coverage 0 … 1 as a byte (port raster, truncating like the original's ftol).
#[expect(clippy::cast_sign_loss, reason = "clamped to 0 … 255 first")]
fn coverage_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0) as u8
}

impl Raster {
    // One text row, RGBA w×size (10 §6): GDI height 2·size − 2 at 2×, outline ±2 px (2× space), then 2:1 downsample.
    pub fn render(&mut self, s: &str, color: [u8; 3], w: usize, size: usize) -> Vec<u8> {
        self.render_at(s, color, w, size, 0.0)
    }

    // As `render`, with the text starting at x (strip pixels).
    pub fn render_at(&mut self, s: &str, color: [u8; 3], w: usize, size: usize, x: f32) -> Vec<u8> {
        self.render_outline(s, color, w, size, x, 0)
    }

    // As `render_at` with the outline argument: −1 → ±1 px offsets (2× space), else ±2 px (10 §6).
    pub fn render_outline(
        &mut self,
        s: &str,
        color: [u8; 3],
        w: usize,
        size: usize,
        x: f32,
        outline: i32,
    ) -> Vec<u8> {
        let (w2, h2) = work_size(w, size);
        let mask = self.mask(s, (2 * size - 2) as f32, 2.0 * x, 0.0, w2, h2);
        finish(&mask, color, w, size, outline)
    }

    /// Glyph rendering for `TextHelper::RenderTextToTexture(Bold)`: the
    /// GDI font height comes from `font_width * 2`, while the destination
    /// region height is `font_height`. The pure raster output is resampled
    /// when those differ.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scaled(
        &mut self,
        s: &str,
        color: [u8; 3],
        w: usize,
        font_width: usize,
        font_height: usize,
        x: f32,
        outline: i32,
    ) -> Vec<u8> {
        if w == 0 || font_width == 0 || font_height == 0 {
            return Vec::new();
        }
        let src = self.render_outline(s, color, w, font_width, x, outline);
        if font_width == font_height {
            return src;
        }
        let mut out = vec![0u8; w * font_height * 4];
        for y in 0..font_height {
            // Nearest-row resample, then the exact target row copy.
            let sy = (y * font_width) / font_height;
            out[y * w * 4..(y + 1) * w * 4]
                .copy_from_slice(&src[sy * w * 4..(sy + 1) * w * 4]);
        }
        out
    }
}

// The 2× work rect: a fresh 1024-wide A1R5G5B5 DIB per call, copied as (0, 0, min(2w, 1024), 2·size) (10 §6).
fn work_size(w: usize, size: usize) -> (usize, usize) {
    ((2 * w).min(DIB_W), 2 * size + 6)
}

// 10 §6 steps 2–5 over a coverage mask of the work rect: outline, colour, gradient, TRIANGLE 2:1, RGBA w×size.
fn finish(mask: &[u8], color: [u8; 3], w: usize, size: usize, outline: i32) -> Vec<u8> {
    let o = if outline == -1 { 1 } else { 2 };
    let c0 = 2;
    let (w2, h2) = work_size(w, size);
    let mut dib = vec![Px::default(); w2 * h2];
    // Outline always black at (2x+2±o, 2), (2x+2, 2±o), then the colour at the centre (2x+2, 2) (10 §6).
    let edge = [0; 3];
    for (dx, dy, c) in [
        (c0 + o, c0, edge),
        (c0 - o, c0, edge),
        (c0, c0 - o, edge),
        (c0, c0 + o, edge),
        (c0, c0, color),
    ] {
        for y in 0..h2 - dy {
            for x in 0..w2 - dx {
                let a = mask[y * w2 + x];
                if a != 0 {
                    dib[(y + dy) * w2 + x + dx].text_out(c, a);
                }
            }
        }
    }
    gradient(&mut dib, w2, h2, outline == -1);
    let out = triangle_2to1(&dib, w2, 2 * size);
    let mut rgba = vec![0u8; w * size * 4];
    for y in 0..size {
        for x in 0..w2 / 2 {
            let p = out[y * (w2 / 2) + x];
            let d = &mut rgba[(y * w + x) * 4..][..4];
            // A4R4G4B4 texel as sampled: 4-bit channels widened by ×17.
            for (k, v) in [p >> 8 & 15, p >> 4 & 15, p & 15, p >> 12]
                .into_iter()
                .enumerate()
            {
                d[k] = (v * 17) as u8;
            }
        }
    }
    rgba
}

// Rasteriser DIB row width in pixels (10 §6 step 1).
const DIB_W: usize = 1024;

// One A1R5G5B5 DIB pixel: 5-bit R, G, B and the alpha bit (10 §6 steps 1–4).
#[derive(Clone, Copy, Default)]
struct Px {
    rgb: [u32; 3],
    alpha: bool,
}

impl Px {
    // A GDI antialiased TextOut sample: blend over the pixel, 15-bit result. The two alpha-bit inversions (steps 2, 4)
    // leave exactly the GDI-touched pixels opaque (1-bit alpha). Coverage and blend are platform, like the glyphs.
    fn text_out(&mut self, c: [u8; 3], a: u8) {
        let a = u32::from(a);
        for (d, c) in self.rgb.iter_mut().zip(c) {
            let d8 = *d << 3 | *d >> 2;
            *d = ((u32::from(c) * a + d8 * (255 - a)) / 255) >> 3;
        }
        self.alpha = true;
    }
}

// `TextHelper::InvertAlpha` 0x436... (TH09 TextHelperSurface.cpp): alpha 0 becomes transparent
// (colour 0); alpha 1 keeps its colour.  Gentle colour falloff only runs for the
// shadowless text path (outlineColor == 0xffffffff): channels are reduced in 5-bit
// integer arithmetic by `linear_pixel / (row * h) / 4`, with red (or blue when
// blue > red) and green adjusted.
fn gradient(dib: &mut [Px], w: usize, h: usize, gentle: bool) {
    let row = DIB_W;
    let region_pixels = (row * h) as u32;
    for y in 0..h {
        for x in 0..w {
            let p = &mut dib[y * w + x];
            if !p.alpha {
                p.rgb = [0; 3];
                continue;
            }
            if !gentle {
                continue;
            }
            let offset = (y * row + x) as u32;
            let [r, g, b] = &mut p.rgb;
            if *r >= *b {
                let nr = *r - *r * offset / region_pixels / 4;
                let ng = *g - *g * offset / region_pixels / 4;
                *r = if nr >= 0x20 { 0x1F } else { nr };
                *g = if ng >= 0x20 { 0x1F } else { ng };
            } else {
                let nb = *b - *b * offset / region_pixels / 4;
                let ng = *g - *g * offset / region_pixels / 4;
                *b = if nb >= 0x20 { 0x1F } else { nb };
                *g = if ng >= 0x20 { 0x1F } else { ng };
            }
            p.rgb = p.rgb.map(|v| v.min(31));
        }
    }
}

// D3DX filter TRIANGLE at exactly 2:1 (10 §6 "TRIANGLE 2:1"): source rows 0 … sh−1 of the w-wide DIB into A4R4G4B4
// (returned as u16 0xARGB). Unweighted channels, taps 2j−1 … 2j+2 with weights 1/16, 7/16, 7/16, 1/16 wrapping in the
// source rect, f32 sums in source (row, column) order, trunc(acc·15 + 0.5).
#[expect(clippy::cast_sign_loss, reason = "trunc of a non-negative sum (10 §6)")]
fn triangle_2to1(src: &[Px], w: usize, sh: usize) -> Vec<u16> {
    const W: [f32; 4] = [1.0 / 16.0, 7.0 / 16.0, 7.0 / 16.0, 1.0 / 16.0];
    let taps = |j: usize, n: usize| {
        let mut t: [(usize, f32); 4] = std::array::from_fn(|k| ((2 * j + n + k - 1) % n, W[k]));
        t.sort_by_key(|&(i, _)| i);
        t
    };
    let k31 = 1.0f32 / 31.0;
    let (dw, dh) = (w / 2, sh / 2);
    let mut out = vec![0u16; dw * dh];
    for j in 0..dh {
        let ty = taps(j, sh);
        for i in 0..dw {
            let tx = taps(i, w);
            let mut acc = [0f32; 4];
            for &(sy, wy) in &ty {
                for &(sx, wx) in &tx {
                    let p = src[sy * w + sx];
                    let wt = wy * wx;
                    for (a, &c) in acc.iter_mut().zip(&p.rgb) {
                        *a += wt * (c as f32 * k31);
                    }
                    acc[3] += wt * if p.alpha { 1.0 } else { 0.0 };
                }
            }
            let q = acc.map(|a| (a * 15.0 + 0.5) as u16);
            out[j * dw + i] = q[3] << 12 | q[0] << 8 | q[1] << 4 | q[2];
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextFormat {
    X8R8G8B8,
    A8R8G8B8,
    X1R5G5B5,
    R5G6B5,
    A1R5G5B5,
    A4R4G4B4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextHelperFormatInfo {
    pub format: TextFormat,
    pub bit_count: i32,
    pub alpha_mask: u32,
    pub red_mask: u32,
    pub green_mask: u32,
    pub blue_mask: u32,
}

/// `g_TextHelperFormats[6]` (sentinel `-1` is represented by no entry).
pub const TEXT_HELPER_FORMATS: [TextHelperFormatInfo; 6] = [
    TextHelperFormatInfo {
        format: TextFormat::X8R8G8B8,
        bit_count: 32,
        alpha_mask: 0x0000_0000,
        red_mask: 0x00FF_0000,
        green_mask: 0x0000_FF00,
        blue_mask: 0x0000_00FF,
    },
    TextHelperFormatInfo {
        format: TextFormat::A8R8G8B8,
        bit_count: 32,
        alpha_mask: 0xFF00_0000,
        red_mask: 0x00FF_0000,
        green_mask: 0x0000_FF00,
        blue_mask: 0x0000_00FF,
    },
    TextHelperFormatInfo {
        format: TextFormat::X1R5G5B5,
        bit_count: 16,
        alpha_mask: 0x0000_0000,
        red_mask: 0x0000_7C00,
        green_mask: 0x0000_03E0,
        blue_mask: 0x0000_001F,
    },
    TextHelperFormatInfo {
        format: TextFormat::R5G6B5,
        bit_count: 16,
        alpha_mask: 0x0000_0000,
        red_mask: 0x0000_F800,
        green_mask: 0x0000_07E0,
        blue_mask: 0x0000_001F,
    },
    TextHelperFormatInfo {
        format: TextFormat::A1R5G5B5,
        bit_count: 16,
        alpha_mask: 0x0000_8000,
        red_mask: 0x0000_7C00,
        green_mask: 0x0000_03E0,
        blue_mask: 0x0000_001F,
    },
    TextHelperFormatInfo {
        format: TextFormat::A4R4G4B4,
        bit_count: 16,
        alpha_mask: 0x0000_F000,
        red_mask: 0x0000_0F00,
        green_mask: 0x0000_00F0,
        blue_mask: 0x0000_000F,
    },
];

/// Opaque token returned by [`TextHelper::get_hdc`] when the software
/// buffer is allocated (the Win32 `HDC` GDI target is replaced by the
/// cross-platform raster buffer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextHelperHdc;

/// `g_TextBufferSurface`: 1024×64 A1R5G5B5 shared text work surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBufferSurface {
    pub width: u32,
    pub height: u32,
    pub format: TextFormat,
    pub bytes: Vec<u8>,
}

/// Destination texture for `RenderTextToTexture(Bold)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl TextTexture {
    pub fn new(width: u32, height: u32) -> Self {
        let len = usize::try_from(width)
            .ok()
            .and_then(|w| {
                usize::try_from(height)
                    .ok()
                    .and_then(|h| w.checked_mul(h))
            })
            .and_then(|n| n.checked_mul(4))
            .unwrap_or(0);
        Self {
            width,
            height,
            rgba: vec![0; len],
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (usize::try_from(y).ok()? * self.width as usize
            + usize::try_from(x).ok()?)
            * 4;
        self.rgba
            .get(i..i + 4)
            .map(|p| [p[0], p[1], p[2], p[3]])
    }
}

fn colorref_to_rgb(color: u32) -> [u8; 3] {
    [
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    ]
}

static TEXT_BUFFER_SURFACE: std::sync::Mutex<Option<TextBufferSurface>> =
    std::sync::Mutex::new(None);

/// Software equivalent of the native GDI bitmap buffer (`TextHelper.cpp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextHelper {
    format: Option<TextFormat>,
    width: usize,
    height: usize,
    image_size_in_bytes: usize,
    image_width_in_bytes: usize,
    allocated: bool,
    buffer: Vec<u8>,
}

impl Default for TextHelper {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TextHelper {
    /// `TextHelper::~TextHelper`: destructor tail thunk to `ReleaseBuffer`.
    fn drop(&mut self) {
        let _ = self.release_buffer();
    }
}

impl TextHelper {
    /// `TextHelper::TextHelper`.
    pub fn new() -> Self {
        Self {
            format: None,
            width: 0,
            height: 0,
            image_size_in_bytes: 0,
            image_width_in_bytes: 0,
            allocated: false,
            buffer: Vec::new(),
        }
    }

    /// `TextHelper::ReleaseBuffer`: release the work bitmap; returns whether
    /// an allocation was active.
    pub fn release_buffer(&mut self) -> bool {
        if self.allocated {
            self.format = None;
            self.width = 0;
            self.height = 0;
            self.allocated = false;
            self.buffer.clear();
            true
        } else {
            false
        }
    }

    /// `TextHelper::GetFormatInfo`: D3D format descriptor or `None` for the
    /// unsupported/sentinel format.
    pub fn get_format_info(format: TextFormat) -> Option<&'static TextHelperFormatInfo> {
        TEXT_HELPER_FORMATS.iter().find(|info| info.format == format)
    }

    /// `TextHelper::TryAllocateBuffer`: allocate a zeroed row-padded bitmap.
    pub fn try_allocate_buffer(
        &mut self,
        width: i32,
        height: i32,
        format: TextFormat,
    ) -> bool {
        self.release_buffer();
        let Some(info) = Self::get_format_info(format) else {
            return false;
        };
        let (Ok(width), Ok(height)) = (usize::try_from(width), usize::try_from(height)) else {
            return false;
        };
        let image_width_in_bytes =
            ((width * info.bit_count as usize) / 8).div_ceil(4) * 4;
        let image_size_in_bytes = height * image_width_in_bytes;
        self.format = Some(format);
        self.width = width;
        self.height = height;
        self.image_width_in_bytes = image_width_in_bytes;
        self.image_size_in_bytes = image_size_in_bytes;
        self.buffer = vec![0; image_size_in_bytes];
        self.allocated = true;
        true
    }

    /// `TextHelper::AllocateBufferWithFallback`: 16-bit formats fall back to
    /// 32-bit A8R8G8B8 / X8R8G8B8 when the preferred allocation fails.
    pub fn fallback_format(format: TextFormat) -> Option<TextFormat> {
        match format {
            TextFormat::A1R5G5B5 | TextFormat::A4R4G4B4 => Some(TextFormat::A8R8G8B8),
            TextFormat::R5G6B5 => Some(TextFormat::X8R8G8B8),
            _ => None,
        }
    }

    pub fn allocate_buffer_with_fallback(
        &mut self,
        width: i32,
        height: i32,
        format: TextFormat,
    ) -> bool {
        if self.try_allocate_buffer(width, height, format) {
            return true;
        }
        if let Some(fallback) = Self::fallback_format(format) {
            return self.try_allocate_buffer(width, height, fallback);
        }
        false
    }

    pub fn get_buffer(&self) -> Option<&[u8]> {
        self.allocated.then_some(self.buffer.as_slice())
    }

    pub fn get_buffer_mut(&mut self) -> Option<&mut [u8]> {
        self.allocated.then_some(self.buffer.as_mut_slice())
    }

    pub fn get_image_width_in_bytes(&self) -> usize {
        self.image_width_in_bytes
    }

    pub fn get_height(&self) -> usize {
        self.height
    }

    pub fn get_hdc(&self) -> Option<TextHelperHdc> {
        self.allocated.then_some(TextHelperHdc)
    }

    pub fn get_width(&self) -> usize {
        self.width
    }

    pub fn get_format(&self) -> Option<TextFormat> {
        self.format
    }

    pub fn is_allocated(&self) -> bool {
        self.allocated
    }

    pub fn image_size_in_bytes(&self) -> usize {
        self.image_size_in_bytes
    }

    /// `TextHelper::CopyTextToSurface`: copy rows to a surface of the same
    /// format; mismatched surface formats only unlock successfully (no copy),
    /// matching the native branch.
    pub fn copy_text_to_surface(
        &self,
        dst: &mut [u8],
        dst_format: TextFormat,
        dst_pitch: usize,
    ) -> bool {
        if !self.is_allocated() {
            return false;
        }
        if dst_format != self.format.unwrap_or(TextFormat::A1R5G5B5) {
            return true;
        }
        let row_bytes = self.image_width_in_bytes;
        if dst_pitch < row_bytes {
            return false;
        }
        let required = self
            .height
            .saturating_sub(1)
            .saturating_mul(dst_pitch)
            .saturating_add(row_bytes);
        if required > dst.len() {
            return false;
        }
        for row in 0..self.height {
            let src_start = row * row_bytes;
            let dst_start = row * dst_pitch;
            dst[dst_start..dst_start + row_bytes]
                .copy_from_slice(&self.buffer[src_start..src_start + row_bytes]);
        }
        true
    }

    /// `TextHelper::InvertAlpha`: invert the alpha bit/channel of one glyph
    /// row region, optionally applying the gentle dominant-channel falloff.
    pub fn invert_alpha(
        &mut self,
        _unused_x: i32,
        y: i32,
        sprite_width: i32,
        font_height: i32,
        use_gentle_color_falloff: bool,
    ) -> bool {
        let Some(format) = self.format else {
            return false;
        };
        let (Ok(sprite_width), Ok(font_height), Ok(y)) = (
            usize::try_from(sprite_width),
            usize::try_from(font_height),
            usize::try_from(y),
        ) else {
            return false;
        };
        let region_byte_count = sprite_width * font_height * 2;
        let Some(start) = y.checked_mul(sprite_width).and_then(|v| v.checked_mul(2)) else {
            return false;
        };
        let Some(end) = start.checked_add(region_byte_count) else {
            return false;
        };
        if end > self.buffer.len() {
            return false;
        }
        match format {
            TextFormat::A8R8G8B8 => {
                let region = &mut self.buffer[start..end];
                let mut byte_offset = 3usize;
                while byte_offset < region_byte_count {
                    region[byte_offset] ^= 0xff;
                    byte_offset += 4;
                }
                true
            }
            TextFormat::A1R5G5B5 => {
                let region = &mut self.buffer[start..end];
                let mut byte_offset = 0usize;
                while byte_offset < region_byte_count {
                    let v = u16::from_le_bytes([region[byte_offset], region[byte_offset + 1]]);
                    let alpha = (v >> 15) & 1;
                    let mut r = i32::from((v >> 10) & 31);
                    let mut g = i32::from((v >> 5) & 31);
                    let mut b = i32::from(v & 31);
                    let new_alpha = alpha ^ 1;
                    if new_alpha != 0 {
                        if use_gentle_color_falloff {
                            let offset = byte_offset as i32;
                            let region = region_byte_count as i32;
                            if r >= b {
                                let nr = r - r * offset / region / 4;
                                r = if nr >= 0x20 { 0x1f } else { nr };
                                let ng = g - g * offset / region / 4;
                                g = if ng >= 0x20 { 0x1f } else { ng };
                            } else {
                                let nb = b - b * offset / region / 4;
                                b = if nb >= 0x20 { 0x1f } else { nb };
                                let ng = g - g * offset / region / 4;
                                g = if ng >= 0x20 { 0x1f } else { ng };
                            }
                        }
                    } else {
                        r = 0;
                        g = 0;
                        b = 0;
                    }
                    let out = (new_alpha << 15)
                        | ((r as u16) << 10)
                        | ((g as u16) << 5)
                        | b as u16;
                    let bytes = out.to_le_bytes();
                    region[byte_offset] = bytes[0];
                    region[byte_offset + 1] = bytes[1];
                    byte_offset += 2;
                }
                true
            }
            TextFormat::A4R4G4B4 => {
                let region = &mut self.buffer[start..end];
                let mut byte_offset = 1usize;
                while byte_offset < region_byte_count {
                    region[byte_offset] ^= 0xf0;
                    byte_offset += 2;
                }
                true
            }
            _ => false,
        }
    }

    /// `TextHelper::CreateTextBuffer`: allocate the shared 1024×64 A1R5G5B5
    /// text work surface.
    pub fn create_text_buffer() {
        let mut slot = TEXT_BUFFER_SURFACE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *slot = Some(TextBufferSurface {
            width: 1024,
            height: 64,
            format: TextFormat::A1R5G5B5,
            bytes: vec![0; 1024 * 64 * 2],
        });
    }

    /// `TextHelper::ReleaseTextBuffer`.
    pub fn release_text_buffer() {
        let mut slot = TEXT_BUFFER_SURFACE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *slot = None;
    }

    pub fn text_buffer_surface() -> Option<TextBufferSurface> {
        TEXT_BUFFER_SURFACE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_text_to_texture_impl(
        raster: &mut Raster,
        x: i32,
        y: i32,
        width: i32,
        font_width: i32,
        font_height: i32,
        text_color: u32,
        outline_color: u32,
        text: &str,
        out_texture: &mut TextTexture,
        bold: bool,
    ) {
        let (Ok(width), Ok(font_width), Ok(font_height)) = (
            usize::try_from(width),
            usize::try_from(font_width),
            usize::try_from(font_height),
        ) else {
            return;
        };
        if width == 0 || font_width == 0 || font_height == 0 {
            return;
        }
        // The native path allocates a 1024×64 A1R5G5B5 work buffer and
        // inverts alpha before/after GDI TextOut. Our glyph rasteriser
        // produces the final RGBA directly, but the work-buffer lifecycle
        // and pre/post alpha inversion still follow the original flow.
        let mut helper = TextHelper::new();
        let surface_width = 1024usize;
        let surface_height = 64usize;
        if !helper.allocate_buffer_with_fallback(
            surface_width as i32,
            surface_height as i32,
            TextFormat::A1R5G5B5,
        ) {
            return;
        }
        let pre_invert_width = if bold {
            width.saturating_mul(2).min(surface_width)
        } else {
            surface_width
        };
        let _ = helper.invert_alpha(
            0,
            0,
            pre_invert_width as i32,
            font_width.saturating_mul(2).saturating_add(6) as i32,
            false,
        );

        let gentle = outline_color == 0xffff_ffff;
        let outline = if gentle { -1 } else { 0 };
        let color = colorref_to_rgb(text_color);
        let rgba = raster.render_scaled(
            text,
            color,
            width,
            font_width,
            font_height,
            x as f32,
            outline,
        );
        let _ = helper.invert_alpha(
            0,
            0,
            width.saturating_mul(2) as i32,
            font_width.saturating_mul(2).saturating_add(6) as i32,
            gentle,
        );
        let helper_pitch = helper.get_image_width_in_bytes();
        let mut copy = helper.buffer.clone();
        let _ = helper.copy_text_to_surface(
            &mut copy,
            TextFormat::A1R5G5B5,
            helper_pitch,
        );

        // D3DXLoadSurfaceFromSurface writes the width×fontHeight region at
        // (0, y) into the destination texture.
        if y < 0 || out_texture.width == 0 || out_texture.height == 0 {
            return;
        }
        let dst_y = usize::try_from(y).unwrap_or(0);
        let copy_w = width.min(out_texture.width as usize);
        let copy_h = font_height.min(out_texture.height as usize - dst_y.min(out_texture.height as usize));
        let tex_width = out_texture.width as usize;
        for row in 0..copy_h {
            let dy = dst_y + row;
            if dy >= out_texture.height as usize {
                break;
            }
            let src_row = row * width * 4;
            let dst_row = (dy * tex_width) * 4;
            let bytes = copy_w * 4;
            if let (Some(src), Some(dst)) = (
                rgba.get(src_row..src_row.checked_add(bytes).unwrap_or(src_row)),
                out_texture
                    .rgba
                    .get_mut(dst_row..dst_row.checked_add(bytes).unwrap_or(dst_row)),
            ) {
                dst.copy_from_slice(src);
            }
        }
    }

    /// `TextHelper::RenderTextToTextureBold`: 2× glyph work surface for the
    /// bold text path (`SpriteEngine::DrawTextInner` when fontWidth > 8).
    #[allow(clippy::too_many_arguments)]
    pub fn render_text_to_texture_bold(
        raster: &mut Raster,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        font_width: i32,
        font_height: i32,
        text_color: u32,
        outline_color: u32,
        text: &str,
        out_texture: &mut TextTexture,
    ) {
        let _ = height;
        Self::render_text_to_texture_impl(
            raster,
            x,
            y,
            width,
            font_width,
            font_height,
            text_color,
            outline_color,
            text,
            out_texture,
            true,
        );
    }

    /// `TextHelper::RenderTextToTexture`: 8×8 small-font path.
    #[allow(clippy::too_many_arguments)]
    pub fn render_text_to_texture(
        raster: &mut Raster,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        font_width: i32,
        font_height: i32,
        text_color: u32,
        outline_color: u32,
        text: &str,
        out_texture: &mut TextTexture,
    ) {
        let _ = height;
        Self::render_text_to_texture_impl(
            raster,
            x,
            y,
            width,
            font_width,
            font_height,
            text_color,
            outline_color,
            text,
            out_texture,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white() -> Px {
        Px {
            rgb: [31; 3],
            alpha: true,
        }
    }

    #[test]
    fn text_helper_buffers_fallback_copy_and_surface_lifecycle() {
        let mut helper = TextHelper::new();
        assert!(!helper.is_allocated());
        assert!(helper.get_buffer().is_none());
        assert!(helper.get_hdc().is_none());
        assert_eq!(helper.get_format(), None);
        assert!(!helper.release_buffer());

        // Format table descriptors match the native masks.
        let a8 = TextHelper::get_format_info(TextFormat::A8R8G8B8).unwrap();
        assert_eq!(a8.bit_count, 32);
        assert_eq!(a8.alpha_mask, 0xFF00_0000);
        let rgb565 = TextHelper::get_format_info(TextFormat::R5G6B5).unwrap();
        assert_eq!(rgb565.green_mask, 0x07E0);

        // 16-bit buffer rows are padded to 4 bytes.
        assert!(helper.try_allocate_buffer(3, 2, TextFormat::A1R5G5B5));
        assert!(helper.is_allocated());
        assert_eq!(helper.get_width(), 3);
        assert_eq!(helper.get_height(), 2);
        assert_eq!(helper.get_image_width_in_bytes(), 8);
        assert_eq!(helper.image_size_in_bytes(), 16);
        assert_eq!(helper.get_buffer().map(|b| b.len()), Some(16));
        assert_eq!(helper.get_buffer().map(|b| b.iter().all(|&x| x == 0)), Some(true));
        assert!(helper.get_hdc().is_some());

        // Copy to a same-format surface with pitch; mismatched format only unlocks.
        let mut dst = vec![0u8; 3 * 12];
        helper.get_buffer_mut().unwrap()[1] = 0xAB;
        helper.get_buffer_mut().unwrap()[9] = 0xCD;
        assert!(helper.copy_text_to_surface(&mut dst, TextFormat::A1R5G5B5, 12));
        assert_eq!(dst[1], 0xAB);
        assert_eq!(dst[12], 0);
        assert_eq!(dst[12 + 1], 0xCD);
        let mut untouched = vec![0x55u8; 24];
        assert!(helper.copy_text_to_surface(&mut untouched, TextFormat::A8R8G8B8, 12));
        assert!(untouched.iter().all(|&b| b == 0x55));
        let mut too_small = vec![0u8; 4];
        assert!(!helper.copy_text_to_surface(&mut too_small, TextFormat::A1R5G5B5, 8));

        // Release resets live dimensions/buffer while keeping stale row fields.
        assert!(helper.release_buffer());
        assert!(!helper.release_buffer());
        assert!(!helper.is_allocated());
        assert_eq!(helper.get_width(), 0);
        assert_eq!(helper.get_height(), 0);
        assert_eq!(helper.get_image_width_in_bytes(), 8);
        assert!(helper.get_buffer().is_none());

        // Normal allocation keeps the requested format; fallback mapping is
        // used only when the preferred allocation fails.
        assert!(helper.allocate_buffer_with_fallback(2, 2, TextFormat::R5G6B5));
        assert_eq!(helper.get_format(), Some(TextFormat::R5G6B5));
        assert_eq!(helper.get_image_width_in_bytes(), 4);
        assert_eq!(
            TextHelper::fallback_format(TextFormat::A1R5G5B5),
            Some(TextFormat::A8R8G8B8)
        );
        assert_eq!(
            TextHelper::fallback_format(TextFormat::A4R4G4B4),
            Some(TextFormat::A8R8G8B8)
        );
        assert_eq!(
            TextHelper::fallback_format(TextFormat::R5G6B5),
            Some(TextFormat::X8R8G8B8)
        );
        assert_eq!(TextHelper::fallback_format(TextFormat::A8R8G8B8), None);
        // A failed preferred allocation (negative extents) also fails the
        // fallback allocation without corrupting the helper.
        assert!(!helper.allocate_buffer_with_fallback(-1, 2, TextFormat::A4R4G4B4));
        assert!(helper.try_allocate_buffer(2, 2, TextFormat::X1R5G5B5));
        // Negative dimensions are rejected safely.
        assert!(!helper.try_allocate_buffer(-1, 2, TextFormat::A8R8G8B8));

        TextHelper::create_text_buffer();
        let surface = TextHelper::text_buffer_surface().expect("text buffer");
        assert_eq!((surface.width, surface.height), (1024, 64));
        assert_eq!(surface.format, TextFormat::A1R5G5B5);
        assert_eq!(surface.bytes.len(), 1024 * 64 * 2);
        TextHelper::release_text_buffer();
        assert!(TextHelper::text_buffer_surface().is_none());
    }

    #[test]
    fn text_helper_destructor_and_texture_render_paths() {
        assert!(std::mem::needs_drop::<TextHelper>());
        let mut helper = TextHelper::new();
        assert!(helper.try_allocate_buffer(4, 2, TextFormat::A1R5G5B5));
        drop(helper);

        let mut raster = Raster::default();
        let mut out = TextTexture::new(64, 64);
        out.rgba.fill(0x11);
        TextHelper::render_text_to_texture(
            &mut raster,
            0,
            8,
            20,
            10,
            10,
            15,
            0x00_33_66_99,
            0xffff_ffff,
            "test",
            &mut out,
        );
        // Destination rect (0, y) .. (width, y + fontHeight) is overwritten;
        // everything outside stays untouched.
        assert_eq!(out.pixel(0, 8), Some([0, 0, 0, 0]));
        assert_eq!(out.pixel(19, 22), Some([0, 0, 0, 0]));
        assert_eq!(out.pixel(20, 8), Some([0x11; 4]));
        assert_eq!(out.pixel(0, 7), Some([0x11; 4]));
        assert_eq!(out.pixel(0, 23), Some([0x11; 4]));

        let mut bold_out = TextTexture::new(32, 32);
        bold_out.rgba.fill(0x22);
        TextHelper::render_text_to_texture_bold(
            &mut raster,
            0,
            6,
            24,
            12,
            15,
            12,
            0x00_12_34_56,
            0,
            "bold",
            &mut bold_out,
        );
        assert_eq!(bold_out.pixel(23, 17), Some([0, 0, 0, 0]));
        assert_eq!(bold_out.pixel(24, 6), Some([0x22; 4]));

        // Clipping at the bottom and width; invalid/negative extents are ignored.
        let mut clipped = TextTexture::new(8, 10);
        clipped.rgba.fill(0x33);
        TextHelper::render_text_to_texture(
            &mut raster, 0, 8, 100, 10, 8, 8, 0, 0, "x", &mut clipped,
        );
        assert_eq!(clipped.pixel(0, 8), Some([0, 0, 0, 0]));
        assert_eq!(clipped.pixel(7, 9), Some([0, 0, 0, 0]));
        let before = clipped.clone();
        TextHelper::render_text_to_texture(
            &mut raster, 0, -1, 10, 10, 8, 8, 0, 0, "x", &mut clipped,
        );
        TextHelper::render_text_to_texture(
            &mut raster, 0, 0, 0, 10, 8, 8, 0, 0, "x", &mut clipped,
        );
        TextHelper::render_text_to_texture_bold(
            &mut raster, 0, 0, 10, 10, 0, 8, 0, 0, "x", &mut clipped,
        );
        assert_eq!(clipped, before);
    }

    #[test]
    fn text_helper_invert_alpha_formats_and_gentle_falloff() {
        // A8R8G8B8 flips every fourth byte through the 2-byte-per-pixel
        // region size quirk.
        let mut helper = TextHelper::new();
        assert!(helper.try_allocate_buffer(4, 2, TextFormat::A8R8G8B8));
        let buf = helper.get_buffer_mut().unwrap();
        buf[3] = 0x12;
        buf[7] = 0x34;
        buf[11] = 0x56;
        assert!(helper.invert_alpha(0, 0, 4, 2, false));
        let buf = helper.get_buffer().unwrap();
        assert_eq!((buf[3], buf[7], buf[11], buf[15]), (0xED, 0xCB, 0xA9, 0xFF));

        // A1R5G5B5: alpha bit flips; cleared alpha zeroes colour; gentle
        // falloff reduces dominant channel and green by offset/region/4.
        assert!(helper.try_allocate_buffer(4, 2, TextFormat::A1R5G5B5));
        let b = helper.get_buffer_mut().unwrap();
        // Row 1 has offset 8 bytes out of region 16 (= 1/2); inset y=0 x=2?
        // Region starts at y row: use y=0, width=2, height=1 -> region 4 bytes.
        // Pixel 0: alpha=1 red=31 green=31 blue=0 -> alpha flips to 0 -> color 0.
        let pixel0: u16 = 0x8000 | (31 << 10) | (31 << 5);
        // Pixel 1: alpha=0 red=0 green=31 blue=31 -> alpha flips to 1; gentle
        // falloff offset=2, region=4: 31 - (31*2/4)/4 = 31 - 3 = 28.
        let pixel1: u16 = (31 << 5) | 31;
        b[..4].copy_from_slice(&[pixel0 as u8, (pixel0 >> 8) as u8, pixel1 as u8, (pixel1 >> 8) as u8]);
        assert!(helper.invert_alpha(0, 0, 2, 1, true));
        let out = helper.get_buffer().unwrap();
        let v0 = u16::from_le_bytes([out[0], out[1]]);
        let v1 = u16::from_le_bytes([out[2], out[3]]);
        assert_eq!(v0, 0);
        assert_eq!((v1 >> 15) & 1, 1);
        assert_eq!((v1 >> 10) & 31, 0);
        assert_eq!((v1 >> 5) & 31, 28);
        assert_eq!(v1 & 31, 28);

        // Without gentle falloff the colour is kept unchanged.
        assert!(helper.try_allocate_buffer(2, 1, TextFormat::A1R5G5B5));
        let b = helper.get_buffer_mut().unwrap();
        b[..4].copy_from_slice(&[0x1F, 0x00, 0xFF, 0x7F]);
        assert!(helper.invert_alpha(0, 0, 2, 1, false));
        let out = helper.get_buffer().unwrap();
        let v1 = u16::from_le_bytes([out[2], out[3]]);
        assert_eq!((v1 >> 15) & 1, 1);
        assert_eq!(v1 & 31, 31);
        assert_eq!((v1 >> 5) & 31, 31);

        // A4R4G4B4 flips the high nibble of every odd byte; unsupported X8
        // formats (no alpha) fail.
        assert!(helper.try_allocate_buffer(2, 1, TextFormat::A4R4G4B4));
        let b = helper.get_buffer_mut().unwrap();
        b[1] = 0x0F;
        b[3] = 0xF0;
        assert!(helper.invert_alpha(0, 0, 2, 1, false));
        let out = helper.get_buffer().unwrap();
        assert_eq!((out[1], out[3]), (0xFF, 0x00));

        assert!(helper.try_allocate_buffer(2, 1, TextFormat::X8R8G8B8));
        assert!(!helper.invert_alpha(0, 0, 2, 1, false));
        // Out-of-range rows are rejected instead of panicking.
        assert!(!helper.invert_alpha(0, 10, 2, 1, false));
    }

    // 10 §6: one white opaque source pixel → 0x3333 in its destination pixel, nothing elsewhere.
    #[test]
    fn triangle_impulse() {
        let (w, h) = (16, 8);
        let mut src = vec![Px::default(); w * h];
        src[2 * w + 3] = white();
        let out = triangle_2to1(&src, w, h);
        for (k, &v) in out.iter().enumerate() {
            assert_eq!(v, if k == w / 2 + 1 { 0x3333 } else { 0 }, "{k}");
        }
    }

    // Unweighted channels: an alpha-0 white pixel still adds colour; taps wrap at the rect edges.
    #[test]
    fn triangle_unweighted_wrap() {
        let (w, h) = (8, 4);
        let src = vec![
            Px {
                rgb: [31; 3],
                alpha: false
            };
            w * h
        ];
        assert!(triangle_2to1(&src, w, h).iter().all(|&v| v == 0x0FFF));
        // Source column 0 feeds destination column dw−1 with 1/16 (wrap) and column 0 with 7/16.
        let mut src = vec![Px::default(); w * h];
        for y in 0..h {
            src[y * w] = Px {
                rgb: [0; 3],
                alpha: true,
            };
        }
        let out = triangle_2to1(&src, w, h);
        for row in out.chunks_exact(w / 2) {
            assert_eq!(row, [0x7000, 0, 0, 0x1000]);
        }
    }

    // TH09 InvertAlpha: alpha 0 pixels clear; normal text keeps full colour; gentle
    // falloff only applies when requested and reduces the dominant channel + green.
    #[test]
    fn gradient_rows() {
        let (w, h) = (1024, 36);
        let mut dib = vec![Px::default(); w * h];
        dib[0] = white();
        dib[(h - 1) * w] = Px {
            rgb: [0, 31, 31],
            alpha: true,
        };
        dib[(h - 1) * w + 1] = Px {
            rgb: [31, 31, 0],
            alpha: true,
        };
        dib[1].rgb = [5; 3];
        gradient(&mut dib, w, h, false);
        assert_eq!(dib[0].rgb, [31; 3]);
        assert_eq!(dib[1].rgb, [0; 3]);
        assert_eq!(dib[(h - 1) * w].rgb, [0, 31, 31]);
        assert_eq!(dib[(h - 1) * w + 1].rgb, [31, 31, 0]);
        let mut gentle = dib.clone();
        gradient(&mut gentle, w, h, true);
        assert_eq!(gentle[0].rgb, [31; 3]);
        assert_eq!(gentle[(h - 1) * w].rgb, [0, 24, 24]);
        assert_eq!(gentle[(h - 1) * w + 1].rgb, [24, 24, 0]);
    }
}

#[cfg(test)]
mod font_tests {
    // The second lookup returns the same bytes, so the file was read once.
    #[test]
    fn system_font_read_once() {
        if let Some(a) = super::system_font(None) {
            assert!(std::ptr::eq(a, super::system_font(None).unwrap()));
        }
    }

    #[test]
    fn font_candidate_scan_walks_directories_without_external_tools() {
        let root = std::env::temp_dir().join(format!("th09-fontscan-{}", std::process::id()));
        let nested = root.join("nested");
        std::fs::create_dir_all(&nested).expect("create font temp dir");
        std::fs::write(root.join("regular.ttf"), b"not a font").expect("write regular.ttf");
        std::fs::write(nested.join("cjk.OTF"), b"x").expect("write cjk.OTF");
        std::fs::write(nested.join("README.txt"), b"x").expect("write README.txt");
        let mut paths = Vec::new();
        super::collect_font_files(&root, &mut paths, 0);
        paths.sort();
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|p| p.ends_with("regular.ttf")));
        assert!(paths.iter().any(|p| p.ends_with("cjk.OTF")));
        let cjk = paths
            .iter()
            .find(|p| p.ends_with("cjk.OTF"))
            .expect("cjk path");
        let regular = paths
            .iter()
            .find(|p| p.ends_with("regular.ttf"))
            .expect("regular path");
        assert!(super::font_sort_key(cjk) < super::font_sort_key(regular));
        assert!(!super::font_covers_any(regular, &['A']));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn system_font_stack_covers_japanese_and_latin_fallbacks() {
        use ab_glyph::Font;

        let base = super::system_fonts(None);
        if base.is_empty() || !super::probe_covered(&base) {
            // Environment without usable Japanese/Latin fonts.
            return;
        }
        assert!(
            base.iter().any(|f| f.glyph_id('漢').0 != 0),
            "probe coverage without a Japanese-capable face"
        );

        // Force a Japanese-only Droid face as TH09_FONT: the loader must add
        // fallback faces so ASCII/Latin glyphs are not dropped.
        let droid = "/usr/share/fonts/google-droid-sans-fonts/DroidSansJapanese.ttf";
        if std::path::Path::new(droid).is_file() {
            let stack = super::system_fonts(Some(droid));
            assert!(stack.len() > 1, "expected a fallback face after Droid");
            assert!(
                super::probe_covered(&stack),
                "fallback font stack leaves probe glyphs missing"
            );
        }

        let mut raster = super::Raster { fonts: base };
        let rgba = raster.render_outline(
            "No.1 花映塚",
            [255, 255, 255],
            160,
            15,
            0.0,
            0,
        );
        assert!(rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
    }
}
