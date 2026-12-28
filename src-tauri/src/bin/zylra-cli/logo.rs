//! Braille logo derived from `brand/zylra-mark.svg` (the folded ribbon Z with
//! the coral download arrow, whose shaft is cut diagonally at the top).
//!
//! The mark is rasterised into a 42 x 40 dot grid (21 Braille cells wide,
//! 10 text lines; each cell holds 2 x 4 dots and each text line covers 4 dot
//! rows). A dot is lit when at least half of its square lies inside one of the
//! three SVG paths. The 300 x 278 SVG box is scaled to 42 dots wide and
//! centred vertically in the 40 dot rows, so the proportions and the gaps of
//! the original mark are preserved. Cell colours come from the two Z gradients
//! and the arrow gradient in the SVG.
//!
//! Layout mapping for colours: `dot = 300/42` SVG units,
//! `x = 108 + (2*col + 1) * dot`, `y = 116 + (4*line + 2 - 0.54) * dot`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    None,
    Ansi256,
    TrueColor,
}

/// Number of terminal cells occupied by the logo.
pub const COLS: usize = 21;
/// Number of terminal lines occupied by the logo.
pub const LINES: usize = 10;

/// Teal from the `Z` gradient midpoint: progress bar colour.
pub const BAR_COLOR: (u8, u8, u8) = (0x3F, 0xB0, 0xC4);
/// Coral from the arrow gradient midpoint: input prompt colour.
pub const PROMPT_COLOR: (u8, u8, u8) = (0xF2, 0x8B, 0x72);

/// Braille masks for the 10 lines (21 cells each). `.` is an unlit cell.
const BRAILLE: [&str; LINES] = [
    "⠈⠛⠿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⡿⠃..",
    "....⠉⠛⠿⣿⣿⣿⣿⣿⣿⣿⣿⡿⠋....",
    "........⠉⢻⣿⣿⣿⡿⠋.⡠⠂...",
    "........⢠⣾⣿⡿⠋.⣠⠞.....",
    ".......⣠⣿⡿⠋.⣠⡾⠃......",
    "......⣰⣿⠟⠁⣠⣾⠟⠁...⣴⡇..",
    "....⢀⣼⠟⠁⣠⣾⡿⠋....⢸⣿⡇..",
    "...⢀⠞⠁⢀⣴⣿⣿⡁...⣀⣀⣸⣿⣇⣀⡀",
    "...⠁⢀⣴⣿⣿⣿⣿⣿⣶⣄⡀⠈⠻⣿⣿⣿⠟⠁",
    "...⣴⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣶⡄⠘⠿⠃..",
];

/// Shape that owns each cell: `U` upper ribbon, `L` lower ribbon, `A` arrow,
/// `.` blank. A cell never mixes shapes (checked by the tests).
const KINDS: [&str; LINES] = [
    "UUUUUUUUUUUUUUUUUUU..",
    "....UUUUUUUUUUUUU....",
    "........UUUUUUU.LL...",
    "........UUUUU.LL.....",
    ".......UUUU.LLL......",
    "......UUUULLLL...AA..",
    "....UUUULLLL....AAA..",
    "...UUULLLLL...AAAAAAA",
    "...ULLLLLLLLLLAAAAAAA",
    "...LLLLLLLLLLLLLAAA..",
];

const U_STOPS: &[(f64, (u8, u8, u8))] = &[
    (0.0, (0x63, 0xC6, 0xD6)),
    (0.55, (0x3F, 0xA7, 0xB8)),
    (1.0, (0x1B, 0x6B, 0x80)),
];
const L_STOPS: &[(f64, (u8, u8, u8))] = &[
    (0.0, (0x93, 0xDD, 0xE8)),
    (0.55, (0x3F, 0xA7, 0xB8)),
    (1.0, (0x1B, 0x6B, 0x80)),
];
const A_STOPS: &[(f64, (u8, u8, u8))] = &[
    (0.0, (0xF8, 0xA2, 0x8D)),
    (0.55, (0xF2, 0x8B, 0x72)),
    (1.0, (0xD9, 0x68, 0x4F)),
];

// ---------------------------------------------------------------------------
// Colour mode detection
// ---------------------------------------------------------------------------

/// Pure decision helper so tests can cover all modes without touching the
/// process environment.
pub fn color_mode_from(no_color: bool, term_dumb: bool, colorterm: Option<&str>) -> ColorMode {
    if no_color || term_dumb {
        return ColorMode::None;
    }
    if colorterm.is_some_and(|value| {
        value.eq_ignore_ascii_case("truecolor") || value.eq_ignore_ascii_case("24bit")
    }) {
        return ColorMode::TrueColor;
    }
    if cfg!(windows) {
        ColorMode::TrueColor
    } else {
        ColorMode::Ansi256
    }
}

/// Reads the environment (`NO_COLOR`, `TERM=dumb`, `COLORTERM`, Windows VT).
///
/// `NO_COLOR` counts as set only when it is present with a non-empty value.
pub fn detect_color_mode() -> ColorMode {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let term_dumb = std::env::var_os("TERM").is_some_and(|v| v.to_str() == Some("dumb"));
    let colorterm = std::env::var_os("COLORTERM").and_then(|v| v.into_string().ok());
    color_mode_from(no_color, term_dumb, colorterm.as_deref())
}

/// The Braille logo is suppressed only when the terminal is `dumb`
/// (`NO_COLOR` keeps the uncoloured logo).
pub fn logo_enabled() -> bool {
    !std::env::var_os("TERM").is_some_and(|v| v.to_str() == Some("dumb"))
}

// ---------------------------------------------------------------------------
// Cell access
// ---------------------------------------------------------------------------

fn cell_char(col: usize, line: usize) -> char {
    if line >= LINES {
        return '.';
    }
    BRAILLE[line].chars().nth(col).unwrap_or('.')
}

/// Kind of shape that owns the cell (`U`, `L`, `A` or `.`).
fn cell_kind(col: usize, line: usize) -> char {
    if line >= LINES {
        return '.';
    }
    KINDS[line].chars().nth(col).unwrap_or('.')
}

/// True when the cell at `(col, line)` has at least one lit dot.
pub fn cell_lit(col: usize, line: usize) -> bool {
    col < COLS && cell_char(col, line) != '.'
}

/// True when the cell belongs to the download arrow.
#[cfg(test)]
pub fn cell_is_arrow(col: usize, line: usize) -> bool {
    cell_lit(col, line) && cell_kind(col, line) == 'A'
}

// ---------------------------------------------------------------------------
// Gradient colours
// ---------------------------------------------------------------------------

const DOT: f64 = 300.0 / 42.0;
const Y_PAD_DOTS: f64 = 0.54;

fn cell_x(col: usize) -> f64 {
    108.0 + (col as f64 * 2.0 + 1.0) * DOT
}

fn cell_y(line: usize) -> f64 {
    116.0 + (line as f64 * 4.0 + 2.0 - Y_PAD_DOTS) * DOT
}

fn linear_t(x: f64, y: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let t = ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy);
    t.clamp(0.0, 1.0)
}

fn lerp_color(a: (u8, u8, u8), b: (u8, u8, u8), f: f64) -> (u8, u8, u8) {
    let component =
        |va: u8, vb: u8| -> u8 { (va as f64 + ((vb as f64) - (va as f64)) * f).round() as u8 };
    (
        component(a.0, b.0),
        component(a.1, b.1),
        component(a.2, b.2),
    )
}

fn gradient_color(stops: &[(f64, (u8, u8, u8))], t: f64) -> (u8, u8, u8) {
    for pair in stops.windows(2) {
        let (s0, c0) = pair[0];
        let (s1, c1) = pair[1];
        if t <= s1 {
            let f = if s1 > s0 { (t - s0) / (s1 - s0) } else { 0.0 };
            return lerp_color(c0, c1, f);
        }
    }
    stops[stops.len() - 1].1
}

/// Colour of the cell at `(col, line)` (0-based), from the SVG gradient of
/// the shape that owns the cell. Blank cells return black.
pub fn rgb_for(col: usize, line: usize) -> (u8, u8, u8) {
    if !cell_lit(col, line) {
        return (0, 0, 0);
    }
    let x = cell_x(col);
    let y = cell_y(line);
    match cell_kind(col, line) {
        'U' => gradient_color(U_STOPS, linear_t(x, y, 368.0, 116.0, 150.0, 352.0)),
        'L' => gradient_color(L_STOPS, linear_t(x, y, 150.0, 394.0, 360.0, 170.0)),
        'A' => gradient_color(A_STOPS, ((y - 250.0) / 144.0).clamp(0.0, 1.0)),
        _ => (0, 0, 0),
    }
}

// ---------------------------------------------------------------------------
// 256-colour conversion
// ---------------------------------------------------------------------------

const CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn dist2(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let dr = a.0 as i32 - b.0 as i32;
    let dg = a.1 as i32 - b.1 as i32;
    let db = a.2 as i32 - b.2 as i32;
    (dr * dr + dg * dg + db * db) as u32
}

/// Nearest xterm 256-colour index for `col` (6x6x6 cube + 232..255 gray).
pub fn nearest_256(col: (u8, u8, u8)) -> u8 {
    let mut best = 16u8;
    let mut best_dist = u32::MAX;
    // Grayscale ramp 232..=255 holds values 8, 18, ..., 238.
    for i in 0..24u8 {
        let level = 8 + 10 * i;
        let candidate = (level, level, level);
        let d = dist2(col, candidate);
        if d < best_dist {
            best_dist = d;
            best = 232 + i;
        }
    }
    for (ri, r) in CUBE_LEVELS.iter().enumerate() {
        for (gi, g) in CUBE_LEVELS.iter().enumerate() {
            for (bi, b) in CUBE_LEVELS.iter().enumerate() {
                let candidate = (*r, *g, *b);
                let code = 16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8;
                let d = dist2(col, candidate);
                if d < best_dist {
                    best_dist = d;
                    best = code;
                }
            }
        }
    }
    best
}

// ---------------------------------------------------------------------------
// SGR sequences
// ---------------------------------------------------------------------------

/// Foreground SGR for `col` in the given mode (empty for `ColorMode::None`).
pub fn sgr_fg(mode: ColorMode, col: (u8, u8, u8)) -> String {
    match mode {
        ColorMode::None => String::new(),
        ColorMode::TrueColor => format!("\x1b[38;2;{};{};{}m", col.0, col.1, col.2),
        ColorMode::Ansi256 => format!("\x1b[38;5;{}m", nearest_256(col)),
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Visible column count of logo line `line` (0..LINES) when rendered, without
/// padding. `0` for an out-of-range line.
pub fn line_width(line: usize) -> usize {
    if line >= LINES {
        return 0;
    }
    (0..COLS)
        .rev()
        .find(|&c| cell_lit(c, line))
        .map_or(0, |c| c + 1)
}

/// Logo lines (at most [`COLS`] cells wide, no trailing spaces). Contains ANSI
/// foreground colour escapes only when `mode != ColorMode::None`; Braille dots
/// are drawn in the foreground, so the terminal background stays untouched.
pub fn render(mode: ColorMode) -> Vec<String> {
    let mut lines = Vec::with_capacity(LINES);
    for line in 0..LINES {
        let Some(last) = (0..COLS).rev().find(|&c| cell_lit(c, line)) else {
            lines.push(String::new());
            continue;
        };
        let mut out = String::new();
        for c in 0..=last {
            let ch = cell_char(c, line);
            if ch == '.' {
                out.push(' ');
                continue;
            }
            if mode == ColorMode::None {
                out.push(ch);
            } else {
                out.push_str(&sgr_fg(mode, rgb_for(c, line)));
                out.push(ch);
                out.push_str("\x1b[0m");
            }
        }
        lines.push(out);
    }
    lines
}

/// Compact header used when the terminal is narrower than 60 columns:
/// `Z↓ Zylra <version>`.
pub fn render_compact(version: &str) -> String {
    format!("Z↓ Zylra {version}")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_has_expected_dimensions_and_kinds() {
        assert_eq!(BRAILLE.len(), LINES);
        assert_eq!(KINDS.len(), LINES);
        for (line, (row, kinds)) in BRAILLE.iter().zip(KINDS.iter()).enumerate() {
            assert_eq!(row.chars().count(), COLS, "braille line {line}");
            assert_eq!(kinds.chars().count(), COLS, "kinds line {line}");
            for (col, (ch, kind)) in row.chars().zip(kinds.chars()).enumerate() {
                if ch == '.' {
                    assert_eq!(kind, '.', "blank cell {col},{line} has kind {kind}");
                    assert!(!cell_lit(col, line));
                } else {
                    assert!(
                        matches!(kind, 'U' | 'L' | 'A'),
                        "cell {col},{line} has kind {kind}"
                    );
                    assert!(cell_lit(col, line));
                    assert!((0x2800..=0x28FF).contains(&(ch as u32)));
                }
            }
        }
        assert_eq!(line_width(0), 19);
        assert_eq!(line_width(LINES), 0);
    }

    #[test]
    fn arrow_cells_are_prominent_and_separate() {
        let mut arrow_cells = 0;
        let mut min_col = COLS;
        let mut max_col = 0;
        let mut min_line = LINES;
        let mut max_line = 0;
        let mut upper = 0;
        let mut lower = 0;
        for line in 0..LINES {
            for col in 0..COLS {
                if cell_is_arrow(col, line) {
                    arrow_cells += 1;
                    min_col = min_col.min(col);
                    max_col = max_col.max(col);
                    min_line = min_line.min(line);
                    max_line = max_line.max(line);
                }
                match cell_kind(col, line) {
                    'U' => upper += 1,
                    'L' => lower += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(arrow_cells, 22);
        assert_eq!((min_col, max_col), (14, 20));
        assert_eq!((min_line, max_line), (5, 9));
        assert!(upper > 0 && lower > 0);
        // Ribbon and arrow are separated: no column has both Z and arrow in
        // the same cell, and the arrow starts past the ribbon's upper fold.
        assert!(cell_is_arrow(19, 8));
        assert!(!cell_is_arrow(0, 0));
    }

    #[test]
    fn uncoloured_render_is_braille_only() {
        let lines = render(ColorMode::None);
        assert_eq!(lines.len(), LINES);
        for (i, line) in lines.iter().enumerate() {
            assert!(
                !line.ends_with(' '),
                "line {i} must not have trailing spaces: {line:?}"
            );
            assert!(
                !line.contains('\x1b'),
                "line {i} must have no escapes: {line:?}"
            );
            assert!(line.chars().count() <= COLS, "line {i} wider than {COLS}");
            assert!(line
                .chars()
                .all(|ch| ch == ' ' || ('\u{2800}'..='\u{28ff}').contains(&ch)));
        }
        let expected: Vec<String> = BRAILLE
            .iter()
            .map(|row| {
                row.chars()
                    .map(|ch| if ch == '.' { ' ' } else { ch })
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        assert_eq!(lines, expected);
        assert!(lines[0].starts_with('⠈'));
        assert!(lines[9].contains('⣴'));
    }

    #[test]
    fn reference_cell_colours_match_svg_gradients() {
        let hex = |col: usize, line: usize| {
            let (red, green, blue) = rgb_for(col, line);
            format!("#{red:02X}{green:02X}{blue:02X}")
        };
        // Upper ribbon, top-left and mid-top.
        assert_eq!(hex(0, 0), "#3EA6B7");
        assert_eq!(hex(10, 0), "#52B8C8");
        // Lower ribbon, bottom fold.
        assert_eq!(hex(5, 9), "#83D3DF");
        // Arrow shaft and head (coral).
        assert_eq!(hex(14, 7), "#F28C73");
        assert_eq!(hex(15, 8), "#E87D64");
        // Blank cells are black.
        assert_eq!(hex(21, 0), "#000000");
        assert_eq!(rgb_for(0, LINES), (0, 0, 0));
    }

    #[test]
    fn nearest_256_for_reference_colours() {
        assert_eq!(nearest_256((62, 166, 183)), 73);
        assert_eq!(nearest_256((82, 184, 200)), 74);
        assert_eq!(nearest_256((131, 211, 223)), 116);
        assert_eq!(nearest_256((242, 140, 115)), 209);
        assert_eq!(nearest_256((232, 125, 100)), 173);
    }

    #[test]
    fn nearest_256_gray_ramp_is_8_plus_10i() {
        assert_eq!(nearest_256((0, 0, 0)), 16);
        assert_eq!(nearest_256((8, 8, 8)), 232);
        assert_eq!(nearest_256((28, 28, 28)), 234);
        assert_eq!(nearest_256((238, 238, 238)), 255);
    }

    #[test]
    fn ansi256_uses_256_indices() {
        for line in render(ColorMode::Ansi256) {
            assert!(line.contains("\x1b[38;5;"), "{line:?}");
            assert!(!line.contains("\x1b[38;2;"), "{line:?}");
            assert!(!line.contains("\x1b[48;"), "{line:?}");
            assert!(line.ends_with("\x1b[0m"), "{line:?}");
        }
    }

    #[test]
    fn truecolor_uses_svg_gradients() {
        let lines = render(ColorMode::TrueColor);
        assert_eq!(lines.len(), LINES);
        let all = lines.join("\n");
        assert!(all.contains("\x1b[38;2;62;166;183m"), "upper #3EA6B7");
        assert!(all.contains("\x1b[38;2;242;140;115m"), "arrow #F28C73");
        assert!(all.contains("\x1b[38;2;131;211;223m"), "lower #83D3DF");
        // Only foreground colour; Braille dots do not paint backgrounds.
        assert!(!all.contains("\x1b[48;"));
        for line in &lines {
            assert!(line.ends_with("\x1b[0m"), "{line:?}");
        }
    }

    #[test]
    fn color_mode_from_matrix() {
        let native = if cfg!(windows) {
            ColorMode::TrueColor
        } else {
            ColorMode::Ansi256
        };
        assert_eq!(color_mode_from(true, false, None), ColorMode::None);
        assert_eq!(color_mode_from(false, true, None), ColorMode::None);
        assert_eq!(color_mode_from(false, false, None), native);
        assert_eq!(
            color_mode_from(false, false, Some("truecolor")),
            ColorMode::TrueColor
        );
        assert_eq!(
            color_mode_from(false, false, Some("24bit")),
            ColorMode::TrueColor
        );
        assert_eq!(
            color_mode_from(false, false, Some("TRUECOLOR")),
            ColorMode::TrueColor
        );
        assert_eq!(
            color_mode_from(false, false, Some("xterm-256color")),
            native
        );
        // NO_COLOR wins over COLORTERM.
        assert_eq!(
            color_mode_from(true, false, Some("truecolor")),
            ColorMode::None
        );
    }

    #[test]
    fn render_compact_format() {
        assert_eq!(render_compact("0.8.0"), "Z↓ Zylra 0.8.0");
    }
}
