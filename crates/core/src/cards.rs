//! Image cards for the bot's answers: a banner for every notice (success,
//! warning, error, access denied, confirmation...), the settings panel and
//! the leaderboard. Same black, dashed-frame style as the dashboard.

use std::fmt::Write;

use crate::{
    render::{fit_text, frame, wrap},
    thousands,
};

const WIDTH: u32 = 1000;
const TEXT: &str = "#ededed";
const MUTED: &str = "#8f8f8f";
const DIM: &str = "#5c5c5c";
const LINE: &str = "#222222";

/// The kind of a notice: its color and its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    Success,
    Warning,
    Error,
    Denied,
    Info,
    Confirm,
    Gift,
    Announce,
    Maintenance,
}

impl Tone {
    pub fn color(self) -> &'static str {
        match self {
            Self::Success => "#3ecf8e",
            Self::Warning | Self::Confirm => "#f5a524",
            Self::Error | Self::Denied => "#ff5c5c",
            Self::Info => "#ededed",
            Self::Gift => "#f5c542",
            Self::Announce => "#7aa2ff",
            Self::Maintenance => "#f5a524",
        }
    }

    /// Icon drawn in a 64 × 64 box centered on (0, 0).
    fn icon(self) -> &'static str {
        match self {
            Self::Success => r#"<path d="M-15 1 L-5 11 L16 -11" fill="none" stroke-width="6"/>"#,
            Self::Error => {
                r#"<path d="M-12 -12 L12 12 M12 -12 L-12 12" fill="none" stroke-width="6"/>"#
            }
            Self::Warning => {
                r#"<path d="M0 -16 V5" fill="none" stroke-width="6"/><circle cx="0" cy="16" r="3.6" stroke="none"/>"#
            }
            Self::Denied => {
                r#"<rect x="-15" y="-3" width="30" height="22" rx="5" stroke="none"/><path d="M-9 -3 V-9 a9 9 0 0 1 18 0 V-3" fill="none" stroke-width="5"/>"#
            }
            Self::Info => {
                r#"<circle cx="0" cy="-14" r="3.6" stroke="none"/><path d="M0 -4 V16" fill="none" stroke-width="6"/>"#
            }
            Self::Confirm => {
                r#"<path d="M-9 -9 a9 9 0 1 1 13 8 c-4 2 -4 4 -4 8" fill="none" stroke-width="6"/><circle cx="0" cy="17" r="3.6" stroke="none"/>"#
            }
            Self::Announce => {
                r#"<path d="M-16 -6 h8 l16 -10 v32 l-16 -10 h-8 z" stroke="none"/><path d="M-12 6 l3 12" fill="none" stroke-width="5"/><path d="M14 -6 a8 8 0 0 1 0 12 M18 -12 a15 15 0 0 1 0 24" fill="none" stroke-width="3.5"/>"#
            }
            Self::Maintenance => {
                r#"<path d="M9 -17 a10 10 0 0 0 -11 13 l-14 14 a4 4 0 0 0 6 6 l14 -14 a10 10 0 0 0 13 -11 l-6 6 l-6 -2 l-2 -6 z" stroke="none"/>"#
            }
            Self::Gift => {
                r#"<rect x="-17" y="-4" width="34" height="22" rx="3" fill="none" stroke-width="4.5"/><rect x="-20" y="-11" width="40" height="8" rx="2.5" stroke="none"/><path d="M0 -11 V18" fill="none" stroke-width="4.5"/><path d="M0 -11 c-4 -9 -15 -9 -11 -2 c2 3 7 2 11 2 c4 0 9 1 11 -2 c4 -7 -7 -7 -11 2" fill="none" stroke-width="3.5"/>"#
            }
        }
    }
}

/// Approximate width of a text in Inter, to size chips.
fn text_width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => 0.28,
            'f' | 't' | 'r' | ' ' | '(' | ')' | '-' | '#' => 0.38,
            'm' | 'w' | 'M' | 'W' | '@' => 0.86,
            c if c.is_uppercase() => 0.68,
            c if c.is_ascii_digit() => 0.6,
            _ => 0.56,
        })
        .sum::<f32>()
        * size
}

/// Round badge with the tone's icon.
fn badge(out: &mut String, cx: u32, cy: u32, tone: Tone) {
    let color = tone.color();
    let _ = write!(
        out,
        r##"<circle cx="{cx}" cy="{cy}" r="46" fill="{color}" fill-opacity="0.1" stroke="{color}" stroke-opacity="0.45" stroke-width="2"/>
<g transform="translate({cx} {cy})" fill="{color}" stroke="{color}" stroke-linecap="round" stroke-linejoin="round">{}</g>"##,
        tone.icon()
    );
}

/// Banner: icon, a small label (the bot's name), a title and up to four
/// lines of plain text.
pub fn banner(tone: Tone, label: &str, title: &str, body: &str) -> String {
    let mut lines = wrap(body, 52);
    lines.truncate(4);
    let height = 232 + 34 * lines.len() as u32;
    let center = height / 2;
    let text_top = center - (90 + 34 * lines.len() as u32) / 2;
    let mut out = String::new();
    badge(&mut out, 132, center, tone);
    let _ = write!(
        out,
        r##"<text x="216" y="{}" font-size="18" font-weight="600" fill="{}" letter-spacing="4">{}</text>
<text x="214" y="{}" font-size="44" font-weight="700" fill="{TEXT}">{}</text>"##,
        text_top + 18,
        tone.color(),
        fit_text(&label.to_uppercase(), 40),
        text_top + 70,
        fit_text(title, 30),
    );
    for (index, line) in lines.iter().enumerate() {
        let _ = write!(
            out,
            r##"<text x="216" y="{}" font-size="24" fill="{MUTED}">{}</text>"##,
            text_top + 112 + 34 * index as u32,
            fit_text(line, 60),
        );
    }
    frame(WIDTH, height, &out)
}

/// Right-hand side of a settings row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A drawn on/off switch.
    Switch(bool),
    /// A channel, a role, a mode: text in a pill.
    Chip(String),
    /// "Not set", "None": discreet text.
    Muted(String),
    /// Module state: a switch and, left of it, its channel.
    Module(bool, Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub hint: String,
    pub value: Value,
}

impl Row {
    pub fn new(label: &str, hint: &str, value: Value) -> Self {
        Self {
            label: label.to_owned(),
            hint: hint.to_owned(),
            value,
        }
    }
}

fn switch(out: &mut String, right: f32, cy: f32, on: bool) {
    let (w, h) = (64.0, 34.0);
    let x = right - w;
    let (track, stroke, knob, knob_x) = if on {
        (TEXT, TEXT, "#050505", x + w - h / 2.0)
    } else {
        ("#050505", "#3d3d3d", "#666666", x + h / 2.0)
    };
    let _ = write!(
        out,
        r##"<rect x="{x}" y="{}" width="{w}" height="{h}" rx="17" fill="{track}" stroke="{stroke}" stroke-width="1.5"/><circle cx="{knob_x}" cy="{cy}" r="12" fill="{knob}"/>"##,
        cy - h / 2.0,
    );
}

fn chip(out: &mut String, right: f32, cy: f32, label: &str) {
    let label: String = label.chars().take(28).collect();
    let w = text_width(&label, 18.0) + 32.0;
    let x = right - w;
    let _ = write!(
        out,
        r##"<rect x="{x}" y="{}" width="{w}" height="36" rx="18" fill="#161616" stroke="#333333"/>
<text x="{}" y="{}" font-size="18" font-weight="600" fill="{TEXT}" text-anchor="middle">{}</text>"##,
        cy - 18.0,
        x + w / 2.0,
        cy + 6.0,
        fit_text(&label, 28),
    );
}

fn muted(out: &mut String, right: f32, cy: f32, label: &str) {
    let _ = write!(
        out,
        r##"<text x="{right}" y="{}" font-size="19" fill="{DIM}" text-anchor="end">{}</text>"##,
        cy + 7.0,
        fit_text(label, 30),
    );
}

/// Settings panel: a header (badge, label, title, description) and one row
/// per setting with its value on the right.
pub fn settings(label: &str, title: &str, description: &str, rows: &[Row]) -> String {
    let mut lines = wrap(description, 56);
    lines.truncate(3);
    let header = 176 + 30 * lines.len() as u32;
    let row_h = 84;
    let height = header + row_h * rows.len() as u32 + 44;
    let mut out = String::new();
    badge(&mut out, 132, 128, Tone::Info);
    let _ = write!(
        out,
        r##"<text x="216" y="100" font-size="18" font-weight="600" fill="{MUTED}" letter-spacing="4">{}</text>
<text x="214" y="150" font-size="42" font-weight="700" fill="{TEXT}">{}</text>"##,
        fit_text(&label.to_uppercase(), 40),
        fit_text(title, 30),
    );
    for (index, line) in lines.iter().enumerate() {
        let _ = write!(
            out,
            r##"<text x="216" y="{}" font-size="21" fill="{MUTED}">{}</text>"##,
            186 + 30 * index as u32,
            fit_text(line, 64),
        );
    }

    let right = (WIDTH - 72) as f32;
    for (index, row) in rows.iter().enumerate() {
        let top = header + 16 + row_h * index as u32;
        let cy = (top + row_h / 2) as f32;
        let _ = write!(
            out,
            r##"<line x1="72" y1="{top}" x2="{}" y2="{top}" stroke="{LINE}" stroke-width="1"/>"##,
            WIDTH - 72
        );
        let (label_y, hint) = if row.hint.is_empty() {
            (cy + 8.0, None)
        } else {
            (cy - 4.0, Some(&row.hint))
        };
        let _ = write!(
            out,
            r##"<text x="72" y="{label_y}" font-size="23" font-weight="600" fill="{TEXT}">{}</text>"##,
            fit_text(&row.label, 30)
        );
        if let Some(hint) = hint {
            let _ = write!(
                out,
                r##"<text x="72" y="{}" font-size="16" fill="{DIM}">{}</text>"##,
                cy + 22.0,
                fit_text(hint, 46)
            );
        }
        match &row.value {
            Value::Switch(on) => switch(&mut out, right, cy, *on),
            Value::Chip(text) => chip(&mut out, right, cy, text),
            Value::Muted(text) => muted(&mut out, right, cy, text),
            Value::Module(on, channel) => {
                switch(&mut out, right, cy, *on);
                match channel {
                    Some(channel) => chip(&mut out, right - 84.0, cy, channel),
                    None => muted(&mut out, right - 84.0, cy, "No channel"),
                }
            }
        }
    }
    frame(WIDTH, height, &out)
}

/// Banner in the style of the Misty bot: a small label, a large title and a
/// subtitle on the bot's card background, with a colored bar at the bottom.
pub fn hero(label: &str, title: &str, subtitle: &str, accent: u32) -> String {
    let height = 250;
    let mut out = String::new();
    let _ = write!(
        out,
        r##"<text x="72" y="98" font-size="17" font-weight="600" fill="#9cc0ff" letter-spacing="4">{}</text>
<text x="70" y="152" font-size="46" font-weight="700" fill="{TEXT}">{}</text>"##,
        fit_text(&label.to_uppercase(), 48),
        fit_text(title, 34),
    );
    if !subtitle.is_empty() {
        let _ = write!(
            out,
            r##"<text x="72" y="192" font-size="21" fill="{MUTED}">{}</text>"##,
            fit_text(subtitle, 70)
        );
    }
    let _ = write!(
        out,
        r##"<rect x="28" y="{}" width="{}" height="5" fill="#{accent:06x}"/>"##,
        height - 33,
        WIDTH - 56
    );
    frame(WIDTH, height, &out)
}

/// A number on the release banner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chip {
    /// Plain text, e.g. "12 commits since 1.4.0".
    Text(String),
    /// Text in the banner's color, e.g. "First release".
    Accent(String),
    /// Lines added (green) and removed (red).
    Lines(u64, u64),
}

/// The banner of a new version.
pub struct ReleaseCard<'a> {
    /// "New version", "Pre-release".
    pub label: &'a str,
    pub project: &'a str,
    pub version: &'a str,
    /// Name of the release, date, author.
    pub subtitle: &'a str,
    pub chips: &'a [Chip],
    /// Picture of the project (its GitHub owner's); its initial otherwise.
    pub logo: Option<&'a [u8]>,
    pub accent: u32,
}

const GREEN: &str = "#3ecf8e";
const RED: &str = "#ff5c5c";

/// The accent, or white when it is too dark to read on the black card.
fn readable(accent: u32) -> String {
    let channel = |shift: u32| {
        let c = ((accent >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0);
    if luminance < 0.06 {
        TEXT.to_owned()
    } else {
        format!("#{:06x}", accent & 0xFF_FFFF)
    }
}

/// `text` cut to fit `room` pixels at `size` (bold), escaped.
fn fit_width(text: &str, size: f32, room: f32) -> String {
    if text_width(text, size * 1.06) <= room {
        return fit_text(text, 200);
    }
    let mut kept = String::new();
    for c in text.chars() {
        let next = format!("{kept}{c}…");
        if text_width(&next, size * 1.06) > room {
            break;
        }
        kept.push(c);
    }
    fit_text(&format!("{}…", kept.trim_end()), 200)
}

/// Release banner: the project's picture, the version in color, the date
/// and author, then chips with the changes since the previous version.
pub fn release(card: &ReleaseCard) -> String {
    use base64::Engine;
    let height = if card.chips.is_empty() { 250 } else { 306 };
    let accent = format!("#{:06x}", card.accent & 0xFF_FFFF);
    let bright = readable(card.accent);
    let (lx, ly, side) = (72, 62, 120);
    let mut out = String::new();
    let logo = card
        .logo
        .and_then(|bytes| Some((bytes, crate::render::image_type(bytes)?)));
    match logo {
        Some((bytes, mime)) => {
            let _ = write!(
                out,
                r##"<clipPath id="logo"><rect x="{lx}" y="{ly}" width="{side}" height="{side}" rx="28"/></clipPath>
<image href="data:{mime};base64,{}" x="{lx}" y="{ly}" width="{side}" height="{side}" clip-path="url(#logo)" preserveAspectRatio="xMidYMid slice"/>
<rect x="{lx}" y="{ly}" width="{side}" height="{side}" rx="28" fill="none" stroke="#ffffff" stroke-opacity="0.14" stroke-width="2"/>"##,
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
        }
        None => {
            let initial: String = card
                .project
                .chars()
                .find(|c| c.is_alphanumeric())
                .map_or("#".to_owned(), |c| c.to_uppercase().collect());
            let _ = write!(
                out,
                r##"<rect x="{lx}" y="{ly}" width="{side}" height="{side}" rx="28" fill="{accent}" fill-opacity="0.14" stroke="{accent}" stroke-opacity="0.5" stroke-width="2"/>
<text x="{}" y="{}" font-size="60" font-weight="700" fill="{bright}" text-anchor="middle">{}</text>"##,
                lx + side / 2,
                ly + side / 2 + 21,
                fit_text(&initial, 2),
            );
        }
    }
    // Label, then the project and its version (in color) on one line.
    let x = lx + side + 30;
    let room = (WIDTH - 72 - x) as f32;
    let version: String = card.version.chars().take(24).collect();
    let mut size = 46.0;
    let version_width = |size: f32| text_width(&version, size * 1.06) + size * 0.3;
    if text_width(card.project, size * 1.06) + version_width(size) > room {
        size = 38.0;
    }
    let project = fit_width(card.project, size, room - version_width(size));
    let _ = write!(
        out,
        r##"<text x="{}" y="96" font-size="17" font-weight="600" fill="{bright}" letter-spacing="4">{}</text>
<text x="{x}" y="149" font-size="{size}" font-weight="700" fill="{TEXT}">{project} <tspan fill="{bright}">{}</tspan></text>"##,
        x + 2,
        fit_text(&card.label.to_uppercase(), 40),
        fit_text(&version, 24),
    );
    if !card.subtitle.is_empty() {
        let _ = write!(
            out,
            r##"<text x="{}" y="187" font-size="21" fill="{MUTED}">{}</text>"##,
            x + 2,
            fit_text(card.subtitle, 60)
        );
    }
    // Chips, as many as fit on the line.
    let (top, chip_h) = (216, 42);
    let mut cx = lx as f32;
    for chip in card.chips {
        let parts: Vec<(String, &str)> = match chip {
            Chip::Text(text) => vec![(text.clone(), "#d4d4d4")],
            Chip::Accent(text) => vec![(text.clone(), bright.as_str())],
            Chip::Lines(added, removed) => vec![
                (format!("+{}", thousands(*added)), GREEN),
                (format!("–{}", thousands(*removed)), RED),
            ],
        };
        let gap = 12.0;
        let inner: f32 = parts.iter().map(|(t, _)| text_width(t, 19.0)).sum::<f32>()
            + gap * (parts.len() as f32 - 1.0);
        let width = inner + 40.0;
        if cx + width > (WIDTH - 72) as f32 {
            break;
        }
        let mut spans = String::new();
        for (index, (text, color)) in parts.iter().enumerate() {
            let dx = if index == 0 { 0.0 } else { gap };
            let _ = write!(
                spans,
                r##"<tspan dx="{dx}" fill="{color}">{}</tspan>"##,
                fit_text(text, 60)
            );
        }
        let _ = write!(
            out,
            r##"<rect x="{cx}" y="{top}" width="{width}" height="{chip_h}" rx="21" fill="#0d0d0d" fill-opacity="0.85" stroke="#2c2c2c"/>
<text x="{}" y="{}" font-size="19" font-weight="600">{spans}</text>"##,
            cx + 20.0,
            top + 28,
        );
        cx += width + 12.0;
    }
    let _ = write!(
        out,
        r##"<rect x="28" y="{}" width="{}" height="5" fill="{accent}"/>"##,
        height - 33,
        WIDTH - 56
    );
    frame(WIDTH, height, &out)
}

/// State of a website at one check of the status panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Beat {
    Up,
    Slow,
    Down,
}

impl Beat {
    fn color(self) -> &'static str {
        match self {
            Self::Up => "#3ecf8e",
            Self::Slow => "#f5a524",
            Self::Down => "#ff5c5c",
        }
    }
}

/// One website of the status panel.
pub struct SiteRow {
    pub name: String,
    pub detail: String,
    /// `None`: no answer.
    pub status: Option<u16>,
    pub latency_ms: u64,
    /// Older first.
    pub history: Vec<Beat>,
}

/// Number of past checks drawn per website.
pub const HISTORY_LEN: usize = 40;

fn tiles(out: &mut String, top: u32, list: &[(String, String)]) {
    if list.is_empty() {
        return;
    }
    let gap = 16;
    let width = (WIDTH - 144 - gap * (list.len() as u32 - 1)) / list.len() as u32;
    for (index, (label, value)) in list.iter().enumerate() {
        let x = 72 + (width + gap) * index as u32;
        // Long values get a smaller font before being cut.
        let room = (width - 44) as f32;
        let size = if text_width(value, 30.0) <= room {
            30.0
        } else {
            22.0
        };
        let max_chars = (room / (size * 0.6)) as usize;
        let _ = write!(
            out,
            r##"<rect x="{x}" y="{top}" width="{width}" height="96" rx="14" fill="#0d0d0d" fill-opacity="0.85" stroke="#2a2a2a"/>
<text x="{}" y="{}" font-size="15" font-weight="600" fill="{MUTED}" letter-spacing="2">{}</text>
<text x="{}" y="{}" font-size="{size}" font-weight="700" fill="{TEXT}">{}</text>"##,
            x + 22,
            top + 34,
            fit_text(&label.to_uppercase(), 18),
            x + 22,
            top + 74,
            fit_text(value, max_chars),
        );
    }
}

/// Status panel: one row per website (state, latency, recent history) and
/// tiles with numbers (version, downloads, players, stars).
pub fn status(label: &str, title: &str, sites: &[SiteRow], numbers: &[(String, String)]) -> String {
    let row_h = 78;
    let header = 190;
    let tiles_h = if numbers.is_empty() { 0 } else { 128 };
    let height = header + row_h * sites.len().max(1) as u32 + tiles_h + 48;
    let up = sites
        .iter()
        .filter(|s| matches!(s.status, Some(200..=399)))
        .count();
    let (summary, color) = if sites.is_empty() {
        ("No website watched".to_owned(), MUTED)
    } else if up == sites.len() {
        ("All systems up".to_owned(), "#3ecf8e")
    } else if up == 0 {
        ("Everything is down".to_owned(), "#ff5c5c")
    } else {
        (format!("{up} of {} up", sites.len()), "#f5a524")
    };
    let mut out = String::new();
    let _ = write!(
        out,
        r##"<text x="72" y="100" font-size="18" font-weight="600" fill="{MUTED}" letter-spacing="4">{}</text>
<text x="70" y="150" font-size="44" font-weight="700" fill="{TEXT}">{}</text>
<circle cx="{}" cy="132" r="9" fill="{color}"/>
<text x="{}" y="139" font-size="20" font-weight="600" fill="{color}" text-anchor="end">{}</text>"##,
        fit_text(&label.to_uppercase(), 40),
        fit_text(title, 24),
        WIDTH - 72 - text_width(&summary, 20.0) as u32 - 20,
        WIDTH - 72,
        fit_text(&summary, 30),
    );
    if sites.is_empty() {
        let _ = write!(
            out,
            r##"<text x="72" y="{}" font-size="22" fill="{MUTED}">Add websites on the dashboard.</text>"##,
            header + 44
        );
    }
    let bar_w = 7;
    let bars_right = WIDTH - 72;
    let bars_left = bars_right - (bar_w + 3) * HISTORY_LEN as u32;
    for (index, site) in sites.iter().enumerate() {
        let top = header + row_h * index as u32;
        let cy = top + row_h / 2;
        let state = match site.status {
            Some(200..=399) if site.latency_ms > 1500 => Beat::Slow,
            Some(200..=399) => Beat::Up,
            _ => Beat::Down,
        };
        let latency = match site.status {
            Some(200..=399) => format!("{} ms", site.latency_ms),
            Some(code) => format!("HTTP {code}"),
            None => "No answer".to_owned(),
        };
        let _ = write!(
            out,
            r##"<line x1="72" y1="{top}" x2="{}" y2="{top}" stroke="{LINE}"/>
<circle cx="84" cy="{cy}" r="8" fill="{}"/>
<text x="106" y="{}" font-size="22" font-weight="600" fill="{TEXT}">{}</text>
<text x="106" y="{}" font-size="15" fill="{DIM}">{}</text>
<text x="{}" y="{}" font-size="17" font-weight="600" fill="{}" text-anchor="end">{}</text>"##,
            WIDTH - 72,
            state.color(),
            cy - 3,
            fit_text(&site.name, 20),
            cy + 19,
            fit_text(&site.detail, 30),
            bars_left - 18,
            cy + 6,
            state.color(),
            fit_text(&latency, 12),
        );
        // Older checks on the left; missing ones as empty slots.
        let missing = HISTORY_LEN.saturating_sub(site.history.len());
        for slot in 0..HISTORY_LEN {
            let x = bars_left + (bar_w + 3) * slot as u32;
            let fill = if slot < missing {
                "#1c1c1c"
            } else {
                site.history[slot - missing].color()
            };
            let _ = write!(
                out,
                r##"<rect x="{x}" y="{}" width="{bar_w}" height="26" rx="2" fill="{fill}"/>"##,
                cy - 13
            );
        }
    }
    tiles(
        &mut out,
        header + row_h * sites.len().max(1) as u32 + 24,
        numbers,
    );
    frame(WIDTH, height, &out)
}

/// A Minecraft server: icon, name, address, online state, message of the
/// day and numbers (players, version, ping).
pub struct ServerCard<'a> {
    pub label: &'a str,
    pub name: &'a str,
    pub address: &'a str,
    pub online: bool,
    pub motd: &'a [String],
    pub icon: Option<&'a [u8]>,
    pub numbers: &'a [(String, String)],
}

pub fn server(card: &ServerCard) -> String {
    use base64::Engine;
    let motd: Vec<&String> = card.motd.iter().take(2).collect();
    let header = 250 + 30 * motd.len() as u32;
    let tiles_h = if card.numbers.is_empty() { 0 } else { 128 };
    let height = header + tiles_h + 40;
    let mut out = String::new();
    let icon = match card.icon.filter(|bytes| crate::render::image_type(bytes).is_some()) {
        Some(bytes) => format!(
            r##"<image href="data:image/png;base64,{}" x="72" y="76" width="112" height="112" style="image-rendering:pixelated"/>"##,
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ),
        None => r##"<rect x="72" y="76" width="112" height="112" rx="18" fill="#121212" stroke="#2e2e2e"/><path d="M104 108 h48 v48 h-48 z M116 120 h8 v8 h-8 z M132 120 h8 v8 h-8 z M120 136 h16 v12 h-16 z" fill="#3ecf8e" fill-rule="evenodd"/>"##.to_owned(),
    };
    let (state, color) = if card.online {
        ("Online", "#3ecf8e")
    } else {
        ("Offline", "#ff5c5c")
    };
    let pill_w = text_width(state, 18.0) + 46.0;
    let _ = write!(
        out,
        r##"{icon}
<text x="214" y="104" font-size="18" font-weight="600" fill="{MUTED}" letter-spacing="4">{}</text>
<text x="212" y="152" font-size="42" font-weight="700" fill="{TEXT}">{}</text>
<text x="214" y="186" font-size="20" fill="{MUTED}">{}</text>
<rect x="{}" y="84" width="{pill_w}" height="38" rx="19" fill="{color}" fill-opacity="0.12" stroke="{color}" stroke-opacity="0.5"/>
<circle cx="{}" cy="103" r="6" fill="{color}"/>
<text x="{}" y="110" font-size="18" font-weight="600" fill="{color}">{state}</text>"##,
        fit_text(&card.label.to_uppercase(), 34),
        fit_text(card.name, 26),
        fit_text(card.address, 44),
        WIDTH as f32 - 72.0 - pill_w,
        WIDTH as f32 - 72.0 - pill_w + 22.0,
        WIDTH as f32 - 72.0 - pill_w + 34.0,
    );
    for (index, line) in motd.iter().enumerate() {
        let _ = write!(
            out,
            r##"<text x="72" y="{}" font-size="21" fill="{TEXT}" fill-opacity="0.85">{}</text>"##,
            242 + 30 * index as u32,
            fit_text(line, 70),
        );
    }
    tiles(&mut out, header, card.numbers);
    frame(WIDTH, height, &out)
}

pub struct LeaderboardRow {
    pub name: String,
    pub level: u64,
    pub xp: u64,
}

/// The ten most active members of a server.
pub fn leaderboard(server: &str, rows: &[LeaderboardRow]) -> String {
    let row_h = 66;
    let header = 190;
    let height = header + row_h * rows.len().max(1) as u32 + 40;
    let mut out = String::new();
    let _ = write!(
        out,
        r##"<text x="72" y="104" font-size="18" font-weight="600" fill="{MUTED}" letter-spacing="4">{}</text>
<text x="70" y="154" font-size="44" font-weight="700" fill="{TEXT}">Leaderboard</text>"##,
        fit_text(&server.to_uppercase(), 44),
    );
    if rows.is_empty() {
        let _ = write!(
            out,
            r##"<text x="72" y="{}" font-size="22" fill="{MUTED}">Nobody has earned XP yet.</text>"##,
            header + 40
        );
    }
    for (index, row) in rows.iter().enumerate() {
        let top = header + row_h * index as u32;
        let cy = top + row_h / 2;
        let rank_color = match index {
            0 => "#f5c542",
            1 => "#c9d1d9",
            2 => "#d58b4a",
            _ => MUTED,
        };
        if index % 2 == 0 {
            let _ = write!(
                out,
                r##"<rect x="56" y="{}" width="{}" height="{}" rx="12" fill="#0f0f0f"/>"##,
                top + 4,
                WIDTH - 112,
                row_h - 8
            );
        }
        let _ = write!(
            out,
            r##"<text x="104" y="{}" font-size="24" font-weight="700" fill="{rank_color}" text-anchor="middle">#{}</text>
<text x="152" y="{}" font-size="24" font-weight="600" fill="{TEXT}">{}</text>
<text x="660" y="{}" font-size="20" fill="{MUTED}" text-anchor="end">Level <tspan fill="{TEXT}" font-weight="600">{}</tspan></text>
<text x="{}" y="{}" font-size="20" fill="{MUTED}" text-anchor="end">{} XP</text>"##,
            cy + 8,
            index + 1,
            cy + 8,
            fit_text(&row.name, 26),
            cy + 7,
            row.level,
            WIDTH - 84,
            cy + 7,
            thousands(row.xp),
        );
    }
    frame(WIDTH, height, &out)
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn release_banners_draw() {
        let chips = vec![
            Chip::Text("12 commits since 1.4.0".into()),
            Chip::Lines(1204, 310),
            Chip::Text("18 files changed".into()),
            Chip::Accent("A chip too many to fit on the line, really".into()),
        ];
        let card = ReleaseCard {
            label: "New version",
            project: "Mistly-Installer",
            version: "1.4.1",
            subtitle: "Nov 11, 2026 · by EnderMythex",
            chips: &chips,
            logo: None,
            accent: 0x6F9CFF,
        };
        let svg = release(&card);
        assert!(svg.contains(r##"<tspan dx="0" fill="#3ecf8e">"##));
        assert!(svg.contains(r##"<tspan fill="#6f9cff">1.4.1</tspan>"##));
        assert!(svg.contains("+1,204") && svg.contains("–310"));
        assert!(!svg.contains("A chip too many"));
        assert!(svg.contains(r#"height="306""#));
        let png = crate::render::png_with(&svg, None).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));

        // A long name is cut, the version is kept; a dark color is not used
        // for text; no chips: the short banner.
        let long = ReleaseCard {
            project: "A-really-very-long-project-name-that-cannot-fit",
            version: "v10.20.30-beta.4",
            chips: &[],
            accent: 0x101010,
            ..card
        };
        let svg = release(&long);
        assert!(svg.contains("…") && svg.contains("v10.20.30-beta.4"));
        assert!(svg.contains(r#"height="250""#));
        assert!(svg.contains(&format!(r#"fill="{TEXT}" letter-spacing="4""#)));
        assert!(!svg.contains("#101010\" letter-spacing"));
        crate::render::png_with(&svg, None).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::png;

    const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G'];

    #[test]
    fn heroes_render() {
        let svg = hero(
            "Welcome",
            "Server rules",
            "Read the rules <then> verify.",
            0x6F9CFF,
        );
        assert!(svg.contains("WELCOME") && svg.contains("#6f9cff") && svg.contains("&lt;then&gt;"));
        assert!(png(&svg).unwrap().starts_with(PNG_MAGIC));
        assert!(
            png(&hero("", "Title", "", 0))
                .unwrap()
                .starts_with(PNG_MAGIC)
        );
    }

    #[test]
    fn integration_cards_render() {
        let sites = vec![
            SiteRow {
                name: "Site".into(),
                detail: "misty-launcher.online".into(),
                status: Some(200),
                latency_ms: 80,
                history: vec![Beat::Up, Beat::Slow, Beat::Down],
            },
            SiteRow {
                name: "API <x>".into(),
                detail: "misty-launcher.online/api".into(),
                status: None,
                latency_ms: 10_000,
                history: vec![Beat::Up; 50],
            },
        ];
        let numbers = vec![
            ("Version".to_owned(), "0.3.4".to_owned()),
            ("Downloads".to_owned(), "12,345".to_owned()),
        ];
        let svg = status("Misty", "Status", &sites, &numbers);
        assert!(svg.contains("1 of 2 up") && svg.contains("API &lt;x&gt;"));
        assert!(png(&svg).unwrap().starts_with(PNG_MAGIC));
        assert!(
            png(&status("Misty", "Status", &[], &[]))
                .unwrap()
                .starts_with(PNG_MAGIC)
        );
        let motd = vec!["Misty SMP".to_owned(), "Survie".to_owned()];
        for online in [true, false] {
            let svg = server(&ServerCard {
                label: "Minecraft server",
                name: "Misty SMP",
                address: "play.misty.fr",
                online,
                motd: &motd,
                icon: None,
                numbers: &numbers,
            });
            assert!(png(&svg).unwrap().starts_with(PNG_MAGIC));
        }
    }

    #[test]
    fn every_card_renders() {
        for tone in [
            Tone::Success,
            Tone::Warning,
            Tone::Error,
            Tone::Denied,
            Tone::Info,
            Tone::Confirm,
            Tone::Gift,
            Tone::Announce,
            Tone::Maintenance,
        ] {
            let svg = banner(
                tone,
                "Sang",
                "Access denied",
                "Only admins <can> do this & more.",
            );
            assert!(png(&svg).unwrap().starts_with(PNG_MAGIC), "{tone:?}");
        }
        let rows = [
            Row::new(
                "Welcome",
                "New members",
                Value::Module(true, Some("#welcome".into())),
            ),
            Row::new("Logs", "", Value::Module(false, None)),
            Row::new("Image", "", Value::Switch(true)),
            Row::new("Role", "", Value::Chip("@Verified".into())),
            Row::new("Category", "", Value::Muted("Not set".into())),
        ];
        let svg = settings("Sang · Settings", "Settings", "Pick a module below.", &rows);
        assert!(png(&svg).unwrap().starts_with(PNG_MAGIC));

        let top = [LeaderboardRow {
            name: "Ender".into(),
            level: 12,
            xp: 15_730,
        }];
        assert!(
            png(&leaderboard("My server", &top))
                .unwrap()
                .starts_with(PNG_MAGIC)
        );
        assert!(
            png(&leaderboard("Empty", &[]))
                .unwrap()
                .starts_with(PNG_MAGIC)
        );
    }

    #[test]
    fn banner_grows_with_its_text() {
        let short = banner(Tone::Info, "x", "Title", "");
        let long = banner(Tone::Info, "x", "Title", &"word ".repeat(60));
        let height = |svg: &str| {
            let start = svg.find("height=\"").unwrap() + 8;
            svg[start..]
                .split('"')
                .next()
                .unwrap()
                .parse::<u32>()
                .unwrap()
        };
        assert!(height(&long) > height(&short));
        // At most four lines of text.
        assert_eq!(height(&long), 232 + 34 * 4);
    }

    /// Writes every card to `DC_PREVIEW_DIR`, to check them by eye:
    /// `DC_PREVIEW_DIR=out cargo test -p dc-core cards_preview -- --ignored`
    #[test]
    #[ignore]
    fn cards_preview() {
        let dir = std::path::PathBuf::from(std::env::var("DC_PREVIEW_DIR").unwrap());
        let rows = [
            Row::new(
                "Welcome",
                "Message and image for new members",
                Value::Module(true, Some("#welcome".into())),
            ),
            Row::new(
                "Rules & verification",
                "Captcha image · @Verified",
                Value::Module(true, Some("#rules".into())),
            ),
            Row::new(
                "Tickets",
                "Private channels with the staff",
                Value::Module(false, None),
            ),
            Row::new("Levels", "15–25 XP per message", Value::Module(true, None)),
            Row::new("Bot admins", "", Value::Chip("2 members · 1 role".into())),
        ];
        let top: Vec<LeaderboardRow> = (0..10)
            .map(|i| LeaderboardRow {
                name: ["EnderMythex", "Lyra", "Kaito", "Mélodie", "Zed"][i % 5].into(),
                level: 30 - i as u64 * 2,
                xp: 52_000 - i as u64 * 4_100,
            })
            .collect();
        let cards = [
            (
                "banner-denied.png",
                banner(
                    Tone::Denied,
                    "Sang",
                    "Access denied",
                    "This command is reserved for the administrators of this bot.",
                ),
            ),
            (
                "banner-success.png",
                banner(Tone::Success, "Sang", "Member banned", ""),
            ),
            (
                "banner-announce.png",
                banner(Tone::Announce, "Sang", "Summer event this weekend", ""),
            ),
            (
                "banner-maintenance.png",
                banner(
                    Tone::Maintenance,
                    "Sang",
                    "Maintenance in progress",
                    "We are updating the server.",
                ),
            ),
            (
                "banner-gift.png",
                banner(
                    Tone::Gift,
                    "Sang · Giveaway",
                    "Discord Nitro (1 month)",
                    "2 winners. Click Enter below to take part.",
                ),
            ),
            (
                "banner-confirm.png",
                banner(
                    Tone::Confirm,
                    "Sang",
                    "Ban EnderMythex?",
                    "They will be removed from the server and cannot come back until unbanned.",
                ),
            ),
            (
                "settings.png",
                settings(
                    "Sang · Settings",
                    "Settings",
                    "Choose a module in the menu below to change it. Everything is also on the dashboard.",
                    &rows,
                ),
            ),
            ("leaderboard.png", leaderboard("Sang Community", &top)),
        ];
        for (name, svg) in cards {
            std::fs::write(dir.join(name), png(&svg).unwrap()).unwrap();
        }
    }
}
