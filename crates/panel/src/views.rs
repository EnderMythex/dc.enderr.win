//! HTML pages, server-rendered with Maud. No inline style or script (the CSP
//! forbids them): all visuals live in `assets/app.css`.
//!
//! Layout: every page sits in a `.frame` with dashed vertical rails. Pages are
//! split into horizontal bands separated by full-width dashed rules, with a
//! square marker where each rule crosses a rail.

use std::sync::LazyLock;

use dc_core::{
    guild::GuildConfig,
    settings::{ACTIVITY_TYPES, BotSettings, PRESENCE_STATUSES},
    thousands,
};
use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::{
    auth::Session,
    discord::{Channel, Discord, Guild, GuildContext, Role},
    docker::{ActionError, HealthState, LogLine, Status},
    guilds::{BACKUP, DANGER, HOME, MODULES},
    routes::BotView,
};

const BRAND: &str = "dc.enderr.win";
/// Stylesheet URL carrying a hash of its content, so a new build is never
/// served from the browser cache.
static STYLESHEET: LazyLock<String> = LazyLock::new(|| {
    let hash = dc_core::crypto::sha256_hex(include_str!("../assets/app.css"));
    format!("/assets/app.css?v={}", &hash[..12])
});

/// `?v=` of the verification page's script and stylesheet. Discord's proxy
/// caches the Activity's files: a new version needs a new URL.
static VERIFY_VERSION: LazyLock<String> = LazyLock::new(|| {
    let both = format!(
        "{}{}",
        include_str!("../assets/activity.js"),
        include_str!("../assets/app.css")
    );
    dc_core::crypto::sha256_hex(&both)[..12].to_owned()
});

static THEME_SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let hash = dc_core::crypto::sha256_hex(include_str!("../assets/theme.js"));
    format!("/assets/theme.js?v={}", &hash[..12])
});

// Line icons (24×24, drawn with the current color): the paths only.
const ICON_SEARCH: &str = r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>"#;
const ICON_APPEARANCE: &str = r#"<path d="M12 3a9 9 0 1 0 0 18c1.1 0 2-.9 2-2 0-.5-.2-1-.5-1.3-.3-.4-.5-.8-.5-1.3 0-1.1.9-2 2-2h2.4A4.6 4.6 0 0 0 21 9.8C21 6 17 3 12 3z"/><circle cx="7.5" cy="11" r="1"/><circle cx="10" cy="7" r="1"/><circle cx="15" cy="7" r="1"/>"#;
const ICON_MOON_LINE: &str = r#"<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>"#;
const ICON_SPARK: &str = r#"<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/>"#;
const ICON_LOGOUT: &str = r#"<path d="M15 4h4v16h-4M10 8l-4 4 4 4M6 12h10"/>"#;
const ICON_LOGOUT_ALL: &str =
    r#"<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/><path d="M9 12h6"/>"#;
const ICON_CARET: &str = r#"<path d="M6 9l6 6 6-6"/>"#;
const ICON_CLOSE: &str = r#"<path d="M6 6l12 12M18 6L6 18"/>"#;
const ICON_HOME: &str = r#"<path d="M4 11l8-7 8 7v9h-5v-6H9v6H4z"/>"#;
const ICON_SWITCH: &str = r#"<path d="M7 7h13l-4-4M17 17H4l4 4"/>"#;
const ICON_CHECK_CIRCLE: &str = r#"<circle cx="12" cy="12" r="9"/><path d="M8 12.5l3 3 5-6"/>"#;
const ICON_BOT: &str = r#"<rect x="4" y="7" width="16" height="12" rx="3"/><path d="M12 3v4M9 12h.01M15 12h.01M9.5 16h5"/>"#;
const ICON_TERMINAL: &str =
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9l3 3-3 3M13 15h4"/>"#;
const ICON_SLASH: &str =
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M14 8l-4 8"/>"#;
const ICON_GEAR: &str = r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1"/>"#;
const ICON_SERVERS: &str = r#"<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>"#;
const ICON_GRID: &str = r#"<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>"#;

/// A line icon (see the `ICON_*` paths above). Only constant markup.
fn line_icon(paths: &'static str, size: u32) -> Markup {
    html! {
        svg viewBox="0 0 24 24" width=(size) height=(size) fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
            (PreEscaped(paths))
        }
    }
}

/// "Patch notes", with a dot until the newest notes were read (app.js).
fn notes_link() -> Markup {
    html! {
        a.notes-link href="/patch-notes" data-notes=(crate::changelog::latest()) {
            span.new-dot aria-hidden="true" {}
            "Patch notes"
        }
    }
}

static SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let hash = dc_core::crypto::sha256_hex(include_str!("../assets/app.js"));
    format!("/assets/app.js?v={}", &hash[..12])
});
const CDN: &str = "https://cdn.discordapp.com";

// ---------------------------------------------------------------- icons

const ICON_LOGO: &str = r#"<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><rect width="24" height="24" rx="6" fill="currentColor"/><path class="logo-lines" d="M7 8.5h10M7 12h10M7 15.5h6" stroke="black" stroke-width="1.8" stroke-linecap="round"/></svg>"#;
const ICON_DISCORD: &str = r#"<svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor" aria-hidden="true"><path d="M19.6 5.3A17.5 17.5 0 0 0 15.3 4l-.5 1.1a16.2 16.2 0 0 0-5.6 0L8.7 4a17.5 17.5 0 0 0-4.3 1.3C1.7 9.4.9 13.3 1.3 17.2a17.6 17.6 0 0 0 5.3 2.7l1.1-1.8c-.6-.2-1.2-.5-1.8-.9l.4-.3a12.5 12.5 0 0 0 11.4 0l.4.3c-.6.4-1.2.7-1.8.9l1.1 1.8a17.6 17.6 0 0 0 5.3-2.7c.5-4.5-.8-8.4-3.1-11.9ZM8.7 14.8c-1 0-1.9-1-1.9-2.1s.8-2.1 1.9-2.1 1.9 1 1.9 2.1-.8 2.1-1.9 2.1Zm6.6 0c-1 0-1.9-1-1.9-2.1s.8-2.1 1.9-2.1 1.9 1 1.9 2.1-.8 2.1-1.9 2.1Z"/></svg>"#;
const ICON_PLAY: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15l12-7.5z"/></svg>"#;
const ICON_STOP: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="1.5"/></svg>"#;
const ICON_RESTART: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 6.3"/><path d="M20 4v7h-7"/></svg>"#;
const ICON_EXTERNAL: &str = r#"<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 5h5v5M19 5l-8 8M11 6H6v12h12v-5"/></svg>"#;
const ICON_DOWNLOAD: &str = r#"<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg>"#;
const ICON_BACK: &str = r#"<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 6l-6 6 6 6"/></svg>"#;
const ICON_ARROW: &str = r#"<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>"#;

fn icon(svg: &'static str) -> Markup {
    PreEscaped(svg.to_owned())
}

// ---------------------------------------------------------------- helpers

pub fn flash_text(code: &str) -> Option<&'static str> {
    Some(match code {
        "saved" => "Settings saved. The bot applies them within a few seconds.",
        "guild" => "Saved. The bot applies the change within a few seconds.",
        "started" => "The bot is starting.",
        "limits" => "Limits saved. Docker applies them within a few seconds.",
        "stopped" => "The bot has been stopped.",
        "restarted" => "The bot is restarting.",
        "profile" => "Profile updated. Discord can take a minute to show it everywhere.",
        "reset" => "All settings of this server were reset.",
        "background" => "Card background saved. The bot uses it within a few seconds.",
        "captcha" => "Slide captcha picture saved. New captchas use it right away.",
        "commands" => {
            "Commands saved. The bot updates them on Discord within a few seconds; Discord can take a moment to show the change."
        }
        _ => return None,
    })
}

fn avatar_url(id: &str, hash: Option<&str>) -> String {
    match hash {
        Some(hash) => format!("{CDN}/avatars/{id}/{hash}.png?size=128"),
        None => default_avatar(id),
    }
}

fn default_avatar(seed: &str) -> String {
    let index = seed
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_add(u32::from(b)))
        % 6;
    format!("{CDN}/embed/avatars/{index}.png")
}

fn bot_avatar(bot: &BotView) -> String {
    match &bot.identity {
        Some(user) => avatar_url(&user.id, user.avatar.as_deref()),
        None => default_avatar(&bot.def.slug),
    }
}

fn status_label(status: &Status) -> (&'static str, &'static str) {
    match status {
        Status::Running {
            health: Some(HealthState::Unhealthy),
            ..
        } => ("Unhealthy", "badge bad"),
        Status::Running {
            health: Some(HealthState::Starting),
            ..
        } => ("Starting", "badge warn"),
        Status::Running { .. } => ("Online", "badge ok"),
        Status::Restarting => ("Restarting", "badge warn"),
        Status::Paused => ("Paused", "badge warn"),
        Status::Stopped { .. } => ("Stopped", "badge"),
        Status::Missing => ("Not deployed", "badge"),
        Status::Unmanaged => ("Misconfigured", "badge bad"),
        Status::Unavailable => ("Unknown", "badge"),
    }
}

fn badge(status: &Status) -> Markup {
    let (label, class) = status_label(status);
    html! { span class=(class) { span.dot {} (label) } }
}

/// "2026-11-11T10:12:33.12Z" -> "2026-11-11 10:12 UTC".
fn format_started(rfc3339: &str) -> Option<String> {
    let short = rfc3339.get(..16)?;
    (short.as_bytes()[10] == b'T' && !short.starts_with("0001"))
        .then(|| format!("{} UTC", short.replace('T', " ")))
}

/// Seconds since an RFC 3339 time from Docker ("2026-11-11T10:12:33.12Z").
fn seconds_since(rfc3339: &str, now: i64) -> Option<i64> {
    let b = rfc3339.as_bytes();
    if b.len() < 19 || b[10] != b'T' {
        return None;
    }
    let num = |range: std::ops::Range<usize>| rfc3339.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if year < 1970 {
        return None;
    }
    let date = time::Date::from_calendar_date(
        year as i32,
        time::Month::try_from(month as u8).ok()?,
        day as u8,
    )
    .ok()?;
    let started = date
        .with_hms(hour as u8, minute as u8, second as u8)
        .ok()?
        .assume_utc()
        .unix_timestamp();
    Some((now - started).max(0))
}

/// "3d 4h", "2h 15m", "12m", "less than a minute".
fn format_uptime(seconds: i64) -> String {
    let (days, hours, minutes) = (
        seconds / 86_400,
        seconds % 86_400 / 3600,
        seconds % 3600 / 60,
    );
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        "less than a minute".to_owned()
    }
}

/// How long a running bot has been online.
fn online_for(status: &Status) -> Option<String> {
    match status {
        Status::Running {
            since: Some(since), ..
        } => seconds_since(since, dc_core::now()).map(format_uptime),
        _ => None,
    }
}

fn presence_label(value: &str) -> &'static str {
    match value {
        "online" => "Online",
        "idle" => "Idle",
        "dnd" => "Do not disturb",
        "invisible" => "Invisible",
        _ => "—",
    }
}

fn activity_label(value: &str) -> &'static str {
    match value {
        "none" => "None",
        "playing" => "Playing…",
        "watching" => "Watching…",
        "listening" => "Listening to…",
        "competing" => "Competing in…",
        "custom" => "Custom status",
        "sol_price" => "SOL price (Watching SOL: $…)",
        "project_stats" => "Players or downloads · version (Status panel)",
        _ => "—",
    }
}

fn csrf_field(session: &Session) -> Markup {
    html! { input type="hidden" name="csrf" value=(session.csrf); }
}

/// Full-width dashed line with square markers on the frame rails.
fn rule() -> Markup {
    html! { div.rule aria-hidden="true" { span.mk.l {} span.mk.r {} } }
}

// ---------------------------------------------------------------- layout

fn document(title: &str, body_class: &str, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="dark light";
                meta name="robots" content="noindex";
                title { (title) " · " (BRAND) }
                // Before the stylesheet applies: no flash of the wrong theme.
                script src=(THEME_SCRIPT.as_str()) {}
                link rel="stylesheet" href=(STYLESHEET.as_str());
                link rel="icon" type="image/svg+xml" href="/assets/favicon.svg";
                script src=(SCRIPT.as_str()) defer {}
            }
            body class=(body_class) { (body) }
        }
    }
}

fn footer() -> Markup {
    html! {
        footer.foot {
            span { (BRAND) }
            nav.foot-links aria-label="Links" {
                a href="/patch-notes" { "Patch notes" }
                button type="button" data-theme-toggle { "Switch the theme" }
                a href="/legal" { "Legal notice" }
                a href="/privacy" { "Privacy" }
                a href="/terms" { "Terms" }
            }
        }
    }
}

/// A legal page (notice, privacy, terms): readable text in the site's frame.
pub fn legal_page(title: &str, updated: &str, body: Markup) -> Markup {
    document(
        title,
        "public",
        html! {
            div.frame {
                div.band.legal-head {
                    a.back href="/" { (icon(ICON_BACK)) "Back to " (BRAND) }
                    p.eyebrow { "Legal" }
                    h1 { (title) }
                    p.muted { "Last updated: " (updated) }
                }
                (rule())
                main.band.prose { (body) }
                (rule())
                (footer())
            }
        },
    )
}

/// The patch notes of the panel and its bots.
pub fn patch_notes() -> Markup {
    let latest = crate::changelog::latest();
    document(
        "Patch notes",
        "public",
        html! {
            div.frame {
                div.band.legal-head {
                    a.back href="/" { (icon(ICON_BACK)) "Back to " (BRAND) }
                    p.eyebrow { "What's new" }
                    h1 { "Patch notes" }
                    p.muted { "The updates of the panel and of the bots." }
                }
                (rule())
                main.band {
                    div.notes data-notes-seen=(latest) {
                        @for entry in crate::changelog::ENTRIES {
                            article.note id=(entry.id) {
                                div.note-head {
                                    h2 { (entry.title) }
                                    @if entry.id == latest { span.note-tag { "New" } }
                                    span.note-date { (entry.date) }
                                }
                                ul { @for item in entry.items { li { (item) } } }
                            }
                        }
                    }
                }
                (rule())
                (footer())
            }
        },
    )
}

/// Page of a logged-in user: top bar, a header band and a content band.
fn app_page(
    title: &str,
    session: &Session,
    flash: Option<&str>,
    head_class: &str,
    head: Markup,
    body: Markup,
) -> Markup {
    let user = &session.user;
    let avatar = avatar_url(&user.id, user.avatar.as_deref());
    document(
        title,
        "",
        html! {
            div.frame {
                header.topbar {
                    div.bar {
                        a.brand href="/dashboard" { (icon(ICON_LOGO)) span { (BRAND) } }
                        div.account {
                            // Shown when the page has a search (server pages).
                            button.search-btn type="button" data-palette-open aria-label="Search settings" {
                                (line_icon(ICON_SEARCH, 15)) span { "Search settings…" } kbd data-shortcut { "Ctrl K" }
                            }
                            (notes_link())
                            button.icon-btn.js-only type="button" data-appearance-open
                                title="Appearance" aria-label="Appearance" {
                                (line_icon(ICON_APPEARANCE, 17))
                            }
                            @if session.is_admin { span.tag { "Admin" } }
                            details.menu {
                                summary.menu-trigger aria-label="Account menu" {
                                    img.avatar.sm src=(avatar) alt="" width="28" height="28";
                                    span.account-name { (user.display_name()) }
                                    span.caret { (line_icon(ICON_CARET, 14)) }
                                }
                                div.menu-panel {
                                    div.menu-user {
                                        img.avatar.sm src=(avatar) alt="" width="28" height="28";
                                        div.row-text {
                                            strong { (user.display_name()) }
                                            span.mono.muted { (user.id) }
                                        }
                                    }
                                    button.menu-item.js-only type="button" data-appearance-open {
                                        (line_icon(ICON_APPEARANCE, 16)) "Appearance"
                                    }
                                    button.menu-item.js-only type="button" data-theme-toggle {
                                        (line_icon(ICON_MOON_LINE, 16)) "Switch the theme"
                                    }
                                    a.menu-item href="/patch-notes" { (line_icon(ICON_SPARK, 16)) "Patch notes" }
                                    div.menu-sep {}
                                    form method="post" action="/auth/logout" {
                                        (csrf_field(session))
                                        button.menu-item type="submit" { (line_icon(ICON_LOGOUT, 16)) "Log out" }
                                    }
                                    form method="post" action="/auth/logout-all" {
                                        (csrf_field(session))
                                        button.menu-item.danger type="submit"
                                            title="Ends the sessions of your account on every device" {
                                            (line_icon(ICON_LOGOUT_ALL, 16)) "Log out everywhere"
                                        }
                                    }
                                }
                            }
                        }
                    }
                    (rule())
                }
                section class={ "band head " (head_class) } {
                    @if let Some(message) = flash {
                        div.notice.ok role="status" { (message) }
                    }
                    (head)
                }
                (rule())
                main.band.body { (body) }
                (rule())
                (footer())
            }
            (appearance_sheet())
        },
    )
}

/// Accent colors of the Appearance panel (their swatches are in app.css).
const ACCENTS: &[(&str, &str)] = &[
    ("blurple", "Blurple"),
    ("violet", "Violet"),
    ("pink", "Pink"),
    ("red", "Red"),
    ("orange", "Orange"),
    ("amber", "Amber"),
    ("green", "Green"),
    ("teal", "Teal"),
    ("sky", "Sky"),
    ("mono", "Black and white"),
];

/// The Appearance panel: how the panel looks in this browser (app.js).
fn appearance_sheet() -> Markup {
    let choice = |key: &str, options: &[(&str, &str)]| {
        html! {
            div.seg role="group" data-look=(key) {
                @for (value, label) in options {
                    button type="button" data-value=(value) aria-pressed="false" { (label) }
                }
            }
        }
    };
    html! {
        dialog.sheet.appearance aria-labelledby="appearance-title" {
            div.sheet-box {
                div.sheet-head {
                    div {
                        h2 #appearance-title { "Appearance" }
                        p { "Make the panel yours. Saved in this browser." }
                    }
                    button.icon-btn.plain type="button" data-close aria-label="Close" { (line_icon(ICON_CLOSE, 16)) }
                }
                div.sheet-body {
                    section.look-group {
                        h3 { "Theme" }
                        (choice("theme", &[("system", "System"), ("light", "Light"), ("dark", "Dark")]))
                    }
                    section.look-group data-look="accent" {
                        h3 { "Accent color" span { "Buttons, switches, highlights" } }
                        div.swatches {
                            @for (value, label) in ACCENTS {
                                button.swatch type="button" data-value=(value) title=(label)
                                    aria-label=(label) aria-pressed="false" {}
                            }
                        }
                        label.custom-color {
                            span { "Your own color" }
                            code data-look-hex { "#5865f2" }
                            input type="color" data-look-custom value="#5865f2" aria-label="Your own color";
                        }
                    }
                    section.look-group {
                        h3 { "Density" span { "Space around things" } }
                        (choice("density", &[("comfortable", "Comfortable"), ("compact", "Compact")]))
                    }
                    section.look-group {
                        h3 { "Corners" }
                        (choice("radius", &[("round", "Round"), ("soft", "Soft"), ("sharp", "Sharp")]))
                    }
                    section.look-group {
                        h3 { "Size" span { "Text and controls" } }
                        (choice("size", &[("small", "Small"), ("normal", "Normal"), ("large", "Large")]))
                    }
                    section.look-group {
                        h3 { "Contrast" span { "Stronger lines and secondary text" } }
                        (choice("contrast", &[("normal", "Normal"), ("high", "High")]))
                    }
                    section.look-group {
                        h3 { "Live preview" span { "On wide screens" } }
                        (choice("preview", &[("side", "Beside the form"), ("below", "Below the form")]))
                    }
                    section.look-group {
                        h3 { "Background glow" }
                        (choice("glow", &[("on", "On"), ("off", "Off")]))
                    }
                    section.look-group {
                        h3 { "Blueprint lines" span { "The dashed frame of the classic look" } }
                        (choice("lines", &[("off", "Off"), ("on", "On")]))
                    }
                    section.look-group {
                        h3 { "Animations" }
                        (choice("motion", &[("on", "On"), ("off", "Off")]))
                    }
                    div.look-sample aria-hidden="true" {
                        div.look-sample-row {
                            span.btn.primary { "Save" }
                            span.btn { "Cancel" }
                            span.chip.on { "On" }
                            span.badge.ok { span.dot {} "Online" }
                        }
                        div.switch {
                            span.switch-text {
                                strong { "A setting" }
                                span.muted { "Switches, fields and cards follow your choices." }
                            }
                            span.switch-track.sample-on {}
                        }
                    }
                }
                div.sheet-foot {
                    button.btn.ghost type="button" data-look-reset { "Reset to default" }
                    button.btn.primary type="button" data-close { "Done" }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- public pages

pub fn login(error: Option<&str>, totals: Option<crate::stats::Totals>) -> Markup {
    document(
        "Log in",
        "public",
        html! {
            div.frame {
                div.band.spacer {}
                (rule())
                main.band.hero {
                    div.login-mark { (icon(ICON_LOGO)) }
                    h1 { "Manage your Discord bots" }
                    p.lead {
                        "Start, stop and configure the bots assigned to you. "
                        "Log in with your Discord account to find them."
                    }
                    @if let Some(message) = error {
                        div.notice.bad role="alert" { (message) }
                    }
                    a.btn.primary.large href="/auth/login" {
                        (icon(ICON_DISCORD)) "Continue with Discord"
                    }
                    p.fineprint {
                        "Only your id, username and avatar are read. "
                        "The panel never accesses your messages or servers."
                    }
                    @if let Some(totals) = totals.filter(|t| t.servers > 0) {
                        div.stats aria-label="Bots in numbers" {
                            div.stat {
                                strong { (thousands(totals.servers as u64)) }
                                span { @if totals.servers == 1 { "server" } @else { "servers" } }
                            }
                            div.stat {
                                strong { (thousands(totals.members)) }
                                span { @if totals.members == 1 { "member" } @else { "members" } }
                            }
                        }
                    }
                }
                (rule())
                div.band.spacer {}
                (footer())
            }
        },
    )
}

/// Shown by the service worker while the panel restarts; reloads itself
/// once the panel answers again (see `assets/app.js`).
pub fn offline() -> Markup {
    document(
        "Reconnecting",
        "public",
        html! {
            div.frame data-offline {
                div.band.spacer {}
                (rule())
                main.band.hero {
                    div.login-mark { (icon(ICON_LOGO)) }
                    h1 { "Recovering connection" }
                    p.lead { "The panel is restarting. This page comes back by itself in a few seconds." }
                }
                (rule())
                div.band.spacer {}
                (footer())
            }
        },
    )
}

/// `retry`: a passing problem; the page reloads itself after a few seconds.
pub fn error_page(status: u16, title: &str, message: &str, retry: bool) -> Markup {
    document(
        title,
        "public",
        html! {
            div.frame {
                div.band.spacer {}
                (rule())
                main.band.hero data-retry=[retry.then_some("5")] {
                    p.error-code { (status) }
                    h1 { (title) }
                    p.lead { (message) }
                    div.hero-actions {
                        @if retry { a.btn.primary href="" { "Try again" } }
                        a.btn href="/" { "Back to home" }
                    }
                }
                (rule())
                div.band.spacer {}
                (footer())
            }
        },
    )
}

// ---------------------------------------------------------------- dashboard

pub fn dashboard(
    session: &Session,
    bots: &[BotView],
    config_errors: &[String],
    flash: Option<&str>,
) -> Markup {
    let online = bots
        .iter()
        .filter(|bot| matches!(bot.status, Status::Running { .. }))
        .count();
    let head = html! {
        p.eyebrow { "Dashboard" }
        h1 { "Your bots" }
        p.muted { "Welcome back, " (session.user.display_name()) ". Pick a bot to manage it." }
        div.dash-stats {
            div.dash-stat { span.dash-stat-value { (bots.len()) } span.dash-stat-label { @if bots.len() == 1 { "Bot" } @else { "Bots" } } }
            div.dash-stat.ok { span.dash-stat-value { (online) } span.dash-stat-label { "Online" } }
            div.dash-stat.off[bots.len() > online] { span.dash-stat-value { (bots.len() - online) } span.dash-stat-label { "Offline" } }
        }
    };
    let body = html! {
        @if !config_errors.is_empty() {
            div.notice.warn role="alert" {
                strong { "Some bot folders are invalid and were skipped:" }
                ul.error-list { @for error in config_errors { li.mono { (error) } } }
            }
        }
        @if bots.is_empty() {
            section.empty {
                h2 { "No bots yet" }
                p.muted {
                    "No bot is assigned to your Discord account. "
                    "Once the administrator assigns one to you, it will show up here."
                }
                p.mono.muted { "Your Discord id: " (session.user.id) }
            }
        } @else {
            // One card per bot: the whole card opens it, the links below
            // go straight to a tab.
            div.bot-grid {
                @for bot in bots {
                    @let base = format!("/bots/{}", bot.def.slug);
                    article.bot-card {
                        div.bot-card-top {
                            img.avatar src=(bot_avatar(bot)) alt="" width="48" height="48";
                            div.bot-card-title {
                                a.bot-card-link href=(base) { (bot.def.name) }
                                span.mono.muted { (bot.def.slug) }
                            }
                            (badge(&bot.status))
                        }
                        @if let Some(description) = &bot.def.description {
                            p.bot-card-desc { (description) }
                        }
                        @if let Some(usage) = &bot.usage {
                            @let running = matches!(bot.status, Status::Running { .. });
                            div.bot-card-stats {
                                @if let Some(memory) = usage.memory_bytes.filter(|_| running) { span { "RAM " strong { (format_bytes(memory)) } } }
                                @if let Some(cpu) = usage.cpu_percent.filter(|_| running) { span { "CPU " strong { (format_cpu(cpu)) } } }
                                @if usage.container_bytes.is_some() || usage.data_bytes.is_some() {
                                    span { "Disk " strong { (format_bytes(usage.container_bytes.unwrap_or(0) + usage.data_bytes.unwrap_or(0))) } }
                                }
                            }
                        }
                        div.bot-card-foot {
                            span.bot-card-uptime {
                                @if let Some(uptime) = online_for(&bot.status) {
                                    "Online for " strong { (uptime) }
                                } @else {
                                    (status_label(&bot.status).0)
                                }
                            }
                            nav.bot-card-tabs aria-label={ (bot.def.name) " sections" } {
                                a href={ (base) "/servers" } { "Servers" }
                                a href={ (base) "/logs" } { "Logs" }
                                a href={ (base) "/settings" } { "Settings" }
                            }
                        }
                    }
                }
            }
        }
    };
    app_page("Your bots", session, flash, "", head, body)
}

// ---------------------------------------------------------------- bot pages

#[derive(PartialEq)]
enum Tab {
    Overview,
    Servers,
    Commands,
    Logs,
    Settings,
}

/// Header shared by every tab of a bot.
fn bot_page(
    session: &Session,
    bot: &BotView,
    tab: Tab,
    flash: Option<&str>,
    content: Markup,
) -> Markup {
    let base = format!("/bots/{}", bot.def.slug);
    let tab_link = |target: Tab, href: String, label: &str| {
        let active = tab == target;
        html! {
            a.tab.active[active] href=(href) aria-current=[active.then_some("page")] { (label) }
        }
    };
    let head = html! {
        a.back href="/dashboard" { (icon(ICON_BACK)) "All bots" }
        div.bot-head {
            img.avatar.lg src=(bot_avatar(bot)) alt="" width="64" height="64";
            div.bot-head-text {
                h1 { (bot.def.name) }
                span.mono.muted {
                    @if let Some(user) = &bot.identity { "@" (user.username) " · " }
                    (bot.def.slug)
                }
            }
            (badge(&bot.status))
        }
        nav.tabs aria-label="Bot sections" {
            (tab_link(Tab::Overview, base.clone(), "Overview"))
            (tab_link(Tab::Servers, format!("{base}/servers"), "Servers"))
            (tab_link(Tab::Commands, format!("{base}/commands"), "Commands"))
            (tab_link(Tab::Logs, format!("{base}/logs"), "Logs"))
            (tab_link(Tab::Settings, format!("{base}/settings"), "Settings"))
        }
    };
    app_page(&bot.def.name, session, flash, "has-tabs", head, content)
}

/// Explains why the bot cannot be controlled, if that is the case.
fn status_notice(bot: &BotView) -> Markup {
    html! {
        @match &bot.status {
            Status::Missing => div.notice.warn role="status" {
                "This bot has not been deployed yet. Its controls will unlock "
                "as soon as its container exists."
            },
            Status::Unmanaged => div.notice.bad role="alert" {
                "The container " code { (bot.def.container) }
                " is not registered for this bot. Contact the administrator."
            },
            Status::Unavailable => div.notice.warn role="status" {
                "Docker cannot be reached right now, so the bot status is unknown "
                "and its controls are disabled."
            },
            Status::Stopped { error: Some(error), .. } => div.notice.bad role="alert" {
                "The bot failed to run: " (error)
            },
            _ => {}
        }
    }
}

/// "512 B", "42.1 MB", "1.3 GB" (1 MB = 1024 KB, as Docker counts).
fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn format_cpu(percent: f64) -> String {
    if percent < 10.0 {
        format!("{percent:.1}%")
    } else {
        format!("{percent:.0}%")
    }
}

/// Share of a total as a bar: `meter` with no inline style (CSP).
fn meter(value: u64, max: u64) -> Markup {
    html! { meter.usage-meter min="0" max=(max) value=(value.min(max)) low=(max * 7 / 10) high=(max * 9 / 10) optimum="0" {} }
}

/// Processor, memory and disk of the bot, against its limits. Panel
/// admins change the limits here; owners are told whom to ask.
fn resources(session: &Session, bot: &BotView) -> Markup {
    let running = matches!(bot.status, Status::Running { .. });
    let usage = bot.usage.clone().unwrap_or_default();
    let limits = &bot.limits;
    let disk = usage.container_bytes.unwrap_or(0) + usage.data_bytes.unwrap_or(0);
    let disk_known = usage.container_bytes.is_some() || usage.data_bytes.is_some();
    let over_disk = disk_known && disk > limits.disk_bytes();
    let near = |used: u64, max: u64| max > 0 && used * 10 >= max * 9;
    let ask = if session.is_admin {
        "Change the limits below."
    } else {
        "Need more? Ask an administrator."
    };
    html! {
        section.card.form {
            h2 { "Resources" }
            p.muted {
                @if bot.usage.is_some() {
                    "Use and limits of the bot, measured from Docker about every minute (disk every 15 minutes)."
                } @else {
                    "Being measured: reload the page in a few seconds."
                }
            }
            @if bot.limit_report.out_of_memory {
                div.notice.bad role="alert" {
                    "The bot went over its memory limit (" (limits.memory_mb) " MB): Docker stopped it and it restarts. " (ask)
                }
            }
            @if over_disk {
                div.notice.warn role="status" {
                    "The bot uses more disk than allowed (" (format_bytes(disk)) " of " (limits.disk_mb) " MB). " (ask)
                }
            }
            @if session.is_admin && let Some(error) = &bot.limit_report.error {
                div.notice.bad role="alert" { "Docker refused the limits: " (error) }
            }
            div.usage-grid {
                div.usage-tile {
                    span.usage-label { "Processor" }
                    @match usage.cpu_percent.filter(|_| running) {
                        Some(cpu) => {
                            span.usage-value { (format_cpu(cpu)) }
                            (meter((cpu * 10.0) as u64, u64::from(limits.cpu_percent) * 10))
                        }
                        None => span.usage-value.muted { "—" }
                    }
                    span.usage-sub { "Limit: " (limits.cpu_percent) "% of a core" }
                }
                div.usage-tile {
                    span.usage-label { "Memory (RAM)" }
                    @match usage.memory_bytes.filter(|_| running) {
                        Some(used) => {
                            span.usage-value { (format_bytes(used)) }
                            (meter(used / 1024, limits.memory_bytes() / 1024))
                            @if near(used, limits.memory_bytes()) {
                                span.usage-sub.warn-text { "Close to the limit" }
                            }
                        }
                        None => span.usage-value.muted { "—" }
                    }
                    span.usage-sub { "Limit: " (limits.memory_mb) " MB" }
                }
                div.usage-tile {
                    span.usage-label { "Storage" }
                    @if disk_known {
                        span.usage-value { (format_bytes(disk)) }
                        (meter(disk / 1024, limits.disk_bytes() / 1024))
                        span.usage-sub {
                            @if let Some(data) = usage.data_bytes { "Data " (format_bytes(data)) }
                            @if let Some(container) = usage.container_bytes { " · container " (format_bytes(container)) }
                        }
                    } @else {
                        span.usage-value.muted { "—" }
                    }
                    span.usage-sub { "Limit: " (limits.disk_mb) " MB" }
                }
            }
            @if !running {
                p.hint { "Processor and memory show once the bot is running." }
            }
            @if session.is_admin {
                form.limits-form method="post" action={ "/bots/" (bot.def.slug) "/limits" } {
                    (csrf_field(session))
                    p.hint {
                        "Memory and processor are enforced by Docker (a bot over its memory is stopped and restarted); "
                        "the disk limit only warns. Only panel admins can change these."
                    }
                    div.field-row {
                        (number_input("memory_mb", "Memory (MB)", "", limits.memory_mb, crate::limits::MEMORY_RANGE.0, crate::limits::MEMORY_RANGE.1))
                        (number_input("cpu_percent", "Processor (% of a core)", "", limits.cpu_percent, crate::limits::CPU_RANGE.0, crate::limits::CPU_RANGE.1))
                        (number_input("disk_mb", "Disk (MB)", "", limits.disk_mb, crate::limits::DISK_RANGE.0, crate::limits::DISK_RANGE.1))
                    }
                    div.form-actions { button.btn.primary type="submit" { "Save the limits" } }
                }
            } @else {
                p.hint { "These limits are set by the administrators. Need more memory, processor or disk? Ask an administrator." }
            }
        }
    }
}

pub fn bot_overview(
    session: &Session,
    bot: &BotView,
    settings: &BotSettings,
    flash: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let status = &bot.status;
    let power_button =
        |action: &str, class: &str, svg: &'static str, label: &str, enabled: bool| {
            html! {
                button class=(class) type="submit" name="action" value=(action) disabled[!enabled] {
                    (icon(svg)) (label)
                }
            }
        };
    let content = html! {
        @if let Some(message) = error {
            div.notice.bad role="alert" { (message) }
        }
        (status_notice(bot))
        div.columns {
            section.card {
                h2 { "Power" }
                p.muted { "The bot runs in its own container. A stopped bot stays stopped until you start it again." }
                form.actions method="post" action={ "/bots/" (bot.def.slug) "/power" } {
                    (csrf_field(session))
                    (power_button("start", "btn primary", ICON_PLAY, "Start", status.can_start()))
                    (power_button("restart", "btn", ICON_RESTART, "Restart", status.can_stop()))
                    (power_button("stop", "btn danger", ICON_STOP, "Stop", status.can_stop()))
                }
            }
            section.card {
                h2 { "Invite" }
                @if let Some(user) = &bot.identity {
                    p.muted { "Add the bot to a server where you have the Manage Server permission." }
                    div.actions {
                        a.btn href=(Discord::invite_url(&user.id)) target="_blank" rel="noopener noreferrer" {
                            "Invite to a server " (icon(ICON_EXTERNAL))
                        }
                    }
                } @else {
                    p.muted { "The invite link will be available once the bot's Discord account is configured." }
                }
            }
        }
        (resources(session, bot))
        section.card {
            h2 { "Details" }
            dl.details {
                div { dt { "Status" } dd { (status_label(status).0) } }
                @if let Some(uptime) = online_for(status) {
                    div { dt { "Online for" } dd { (uptime) } }
                }
                @if let Status::Running { since: Some(since), .. } = status
                    && let Some(started) = format_started(since) {
                    div { dt { "Running since" } dd { (started) } }
                }
                @if let Status::Stopped { exit_code: Some(code), .. } = status {
                    div { dt { "Last exit code" } dd.mono { (code) } }
                }
                div { dt { "Presence" } dd { (presence_label(&settings.presence_status)) } }
                div {
                    dt { "Activity" }
                    dd {
                        (activity_label(&settings.activity_type))
                        @if settings.activity_type != "none" && !settings.activity_text.is_empty() {
                            " " span.muted { (settings.activity_text) }
                        }
                    }
                }
                @if let Some(user) = &bot.identity {
                    div { dt { "Application id" } dd.mono { (user.id) } }
                }
                @if session.is_admin {
                    div { dt { "Container" } dd.mono { (bot.def.container) } }
                    div {
                        dt { "Owners" }
                        dd.mono {
                            @for (i, owner) in bot.def.owners.iter().enumerate() {
                                @if i > 0 { ", " }
                                (owner)
                            }
                            @if bot.def.owners.is_empty() { "—" }
                        }
                    }
                }
            }
        }
    };
    bot_page(session, bot, Tab::Overview, flash, content)
}

pub fn bot_servers(
    session: &Session,
    bot: &BotView,
    guilds: Result<Vec<Guild>, &str>,
    flash: Option<&str>,
) -> Markup {
    let content = html! {
        @match guilds {
            Err(message) => { div.notice.bad role="alert" { (message) } }
            Ok(guilds) if guilds.is_empty() => {
                section.empty {
                    h2 { "No servers" }
                    p.muted { "This bot has not joined any server yet." }
                    @if let Some(user) = &bot.identity {
                        a.btn href=(Discord::invite_url(&user.id)) target="_blank" rel="noopener noreferrer" {
                            "Invite to a server " (icon(ICON_EXTERNAL))
                        }
                    }
                }
            }
            Ok(guilds) => {
                section.card.flush {
                    div.card-head {
                        h2 { "Servers" }
                        span.muted { (guilds.len()) }
                    }
                    ul.rows {
                        @for guild in &guilds {
                            li {
                                a.row.row-link href={ "/bots/" (bot.def.slug) "/servers/" (guild.id) } {
                                @if let Some(hash) = &guild.icon {
                                    img.avatar.sq src={ (CDN) "/icons/" (guild.id) "/" (hash) ".png?size=64" }
                                        alt="" width="36" height="36" loading="lazy";
                                } @else {
                                    span.avatar.sq.placeholder aria-hidden="true" {
                                        (guild.name.chars().next().unwrap_or('?'))
                                    }
                                }
                                div.row-text {
                                    span { (guild.name) }
                                    span.mono.muted { (guild.id) }
                                }
                                @if let Some(members) = guild.approximate_member_count {
                                    span.muted.nowrap { (thousands(members)) " members" }
                                }
                                span.chevron { (icon(ICON_ARROW)) }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    bot_page(session, bot, Tab::Servers, flash, content)
}

pub fn bot_logs(
    session: &Session,
    bot: &BotView,
    logs: Result<Vec<LogLine>, ActionError>,
    activity: &[crate::audit::Entry],
) -> Markup {
    let content = html! {
        @match logs {
            Err(error) => { div.notice.warn role="status" { (error) } }
            Ok(lines) => {
                section.card.flush {
                    div.card-head {
                        h2 { "Console" }
                        a.btn.small href={ "/bots/" (bot.def.slug) "/logs" } { (icon(ICON_RESTART)) "Refresh" }
                    }
                    @if lines.is_empty() {
                        p.muted.logs-empty { "No output yet." }
                    } @else {
                        // column-reverse keeps the scroll pinned to the latest line.
                        div.logs tabindex="0" aria-label="Bot console output" {
                            div {
                                @for line in &lines {
                                    div.ll {
                                        @if let Some(time) = &line.time { span.lt { (time) } }
                                        span { (line.text) }
                                    }
                                }
                            }
                        }
                    }
                }
                p.hint { "Last 300 lines of the container output." }
            }
        }
        section.card.flush {
            div.card-head {
                h2 { "Panel activity" }
            }
            @if activity.is_empty() {
                p.muted.logs-empty { "Nothing done on the panel yet." }
            } @else {
                ul.audit {
                    @for entry in activity {
                        li {
                            span.audit-time { (crate::audit::format_time(entry.at)) }
                            span.audit-who title=(entry.user_id) { (entry.user_name) }
                            span.audit-what { (entry.action) }
                        }
                    }
                }
            }
        }
        p.hint {
            "Changes made on this panel: profile, presence, power, server settings, tests and backups. Latest "
            (crate::audit::SHOWN) " entries."
        }
    };
    bot_page(session, bot, Tab::Logs, None, content)
}

pub fn bot_settings(
    session: &Session,
    bot: &BotView,
    settings: &BotSettings,
    bio: Option<&str>,
    flash: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let option = |value: &str, label: &str, current: &str| {
        html! { option value=(value) selected[value == current] { (label) } }
    };
    let content = html! {
        @if let Some(message) = error {
            div.notice.bad role="alert" { (message) }
        }
        @if let Some(user) = &bot.identity {
            form.card.form method="post" enctype="multipart/form-data" data-track
                action={ "/bots/" (bot.def.slug) "/profile" } {
                (csrf_field(session))
                h2 { "Profile" }
                p.muted { "How the bot's profile looks on Discord." }
                @if let Some(hash) = &user.banner {
                    img.banner-preview src={ (CDN) "/banners/" (user.id) "/" (hash) ".png?size=600" }
                        alt="Current banner" width="600" height="240";
                }
                div.profile {
                    img.avatar.lg src=(bot_avatar(bot)) alt="" width="64" height="64";
                    div.field.grow {
                        label for="username" { "Name" }
                        input #username type="text" name="username" value=(user.username)
                            minlength="2" maxlength="32" required autocomplete="off";
                        p.hint { "Discord allows two name changes per hour." }
                    }
                }
                @match bio {
                    Some(bio) => div.field {
                        label for="bio" { "Bio" }
                        textarea #bio name="bio" rows="4" maxlength=(crate::routes::MAX_BIO_CHARS) { (bio) }
                        p.hint { "The \"About me\" of the bot's profile, 400 characters at most. Discord formatting works." }
                    },
                    None => p.hint { "The bio cannot be read right now; it is left unchanged." },
                }
                div.field-row {
                    div.field {
                        label for="avatar" { "New picture" }
                        input #avatar type="file" name="avatar" accept="image/png,image/jpeg,image/gif,image/webp";
                        p.hint { "PNG, JPEG, GIF or WebP, 2 MB at most." }
                    }
                    div.field {
                        label for="banner" { "New banner" }
                        input #banner type="file" name="banner" accept="image/png,image/jpeg,image/gif,image/webp";
                        p.hint { "Wide image (about 600 × 240), 4 MB at most." }
                    }
                }
                @if user.banner.is_some() {
                    label.check {
                        input type="checkbox" name="remove_banner" value="on";
                        span { "Remove the current banner" }
                    }
                }
                p.hint { "Leave the files empty to keep the current images." }
                div.form-actions {
                    button.btn.primary type="submit" { "Save profile" }
                }
            }
        }
        form.card.form method="post" action={ "/bots/" (bot.def.slug) "/settings" } data-track {
            (csrf_field(session))
            h2 { "Presence" }
            p.muted { "How the bot appears on Discord. Server features are configured per server, in the Servers tab." }
            div.field-row {
                div.field {
                    label for="presence_status" { "Presence" }
                    select #presence_status name="presence_status" {
                        @for value in PRESENCE_STATUSES {
                            (option(value, presence_label(value), &settings.presence_status))
                        }
                    }
                }
            }
            div.field-row {
                div.field {
                    label for="activity_type" { "Activity" }
                    select #activity_type name="activity_type" {
                        @for value in ACTIVITY_TYPES {
                            (option(value, activity_label(value), &settings.activity_type))
                        }
                    }
                }
                div.field.grow {
                    label for="activity_text" { "Activity text" }
                    input #activity_text type="text" name="activity_text" value=(settings.activity_text)
                        maxlength="128" autocomplete="off" placeholder="e.g. your commands";
                }
            }
            p.hint {
                "Players or downloads · version: like the Misty bot, \"Watching 1,234 players · 0.3.7\". "
                "The numbers come from the Status panel section of a server: its player count address "
                "(downloads when there is none) and its repository. Refreshed every 5 minutes; the text above is not used."
            }
            div.form-actions {
                button.btn.primary type="submit" { "Save" }
            }
        }
        @let has_background = bot.def.dir.join(dc_core::render::BACKGROUND_FILE).is_file();
        form.card.form method="post" enctype="multipart/form-data" data-track
            action={ "/bots/" (bot.def.slug) "/background" } {
            (csrf_field(session))
            h2 { "Card background" }
            p.muted {
                "A picture drawn behind every image the bot sends: error and success messages, "
                "welcome card, rank card, leaderboard, settings panel. Darkened so the text stays readable."
            }
            div.preview-pair {
                img.dimg src={ "/bots/" (bot.def.slug) "/background/notice.png" } alt="Sample message" width="1000" height="266" loading="lazy";
                img.dimg src={ "/bots/" (bot.def.slug) "/background/welcome.png" } alt="Sample welcome card" width="1000" height="360" loading="lazy";
            }
            div.field-row {
                div.field {
                    label for="picture" { "New picture" }
                    input #picture type="file" name="picture" accept="image/png,image/jpeg,image/gif,image/webp";
                    p.hint { "PNG, JPEG, GIF or WebP, 3 MB at most. Wide pictures fit best (about 1000 × 300); it is cropped to each card." }
                }
                div.field {
                    label for="dim" { "Darkening (%)" }
                    input #dim type="number" name="dim" min="0" max="90" step="5" value=(settings.background_dim);
                    p.hint { "0: the picture as is. 50 to 70 keeps the text easy to read." }
                }
            }
            @if has_background {
                label.check {
                    input type="checkbox" name="remove" value="on";
                    span { "Remove the picture (back to the plain black cards)" }
                }
            }
            div.form-actions {
                button.btn.primary type="submit" { "Save background" }
            }
        }
        @let has_captcha = bot.def.dir.join(dc_core::render::CAPTCHA_FILE).is_file();
        form.card.form method="post" enctype="multipart/form-data" data-track
            action={ "/bots/" (bot.def.slug) "/captcha" } {
            (csrf_field(session))
            h2 { "Slide captcha picture" }
            p.muted {
                "The picture of the slide captcha (Verification → Slide, on the website and in the Activity). "
                "Each captcha zooms and moves it at random and adds a few faint shapes, so no two are the same."
            }
            img.captcha-sample src={ "/bots/" (bot.def.slug) "/captcha/preview.png" } alt="Sample slide captcha" width="460" height="220" loading="lazy";
            div.field {
                label for="captcha_picture" { "New picture" }
                input #captcha_picture type="file" name="picture" accept="image/png,image/jpeg,image/gif,image/webp";
                p.hint { "PNG, JPEG, GIF or WebP, 3 MB at most. A busy, detailed picture makes the hole harder to spot for robots (about 460 × 220 or larger)." }
            }
            @if has_background {
                @let uses_background = crate::routes::captcha_uses_background(&bot.def.dir);
                @if uses_background {
                    input type="hidden" name="was_background" value="on";
                }
                label.check {
                    input type="checkbox" name="from_background" value="on" checked[uses_background];
                    span { "Use the card background picture" }
                }
                p.hint { "It follows the card background when you change it. Untick to go back to random shapes." }
            }
            @if has_captcha {
                label.check {
                    input type="checkbox" name="remove" value="on";
                    span { "Remove the picture (back to random shapes)" }
                }
            }
            div.form-actions {
                button.btn.primary type="submit" { "Save captcha picture" }
            }
        }
    };
    bot_page(session, bot, Tab::Settings, flash, content)
}

/// Every slash command of the bot, with who can use it.
pub fn bot_commands(
    session: &Session,
    bot: &BotView,
    commands: &[dc_core::commands::Listed],
    settings: &dc_core::settings::BotSettings,
    flash: Option<&str>,
) -> Markup {
    let group = |public: bool| {
        html! {
            ul.commands {
                @for (index, command) in commands.iter().enumerate().filter(|(_, c)| c.public == public) {
                    @let first = index == 0 || commands[index - 1].command != command.command;
                    @let on = settings.command_on(&command.command);
                    li.off[!on].sub[!first] {
                        @if first {
                            label.command-switch title={ "Turn /" (command.command) " on or off" } {
                                input type="checkbox" name="on" value=(command.command) checked[on]
                                    aria-label={ "/" (command.command) " on" };
                                span.switch-track aria-hidden="true" {}
                            }
                        }
                        div.command-line {
                            code.command-name { (command.usage) }
                            @for option in &command.options {
                                @if let Some(name) = option.strip_suffix('?') {
                                    span.command-option.optional title="Optional" { (name) }
                                } @else {
                                    span.command-option title="Required" { (option) }
                                }
                            }
                        }
                        p.muted { (command.description) }
                    }
                }
            }
        }
    };
    let off = settings.disabled_commands.len();
    let content = html! {
        form.commands-form method="post" action={ "/bots/" (bot.def.slug) "/commands" } data-track {
            (csrf_field(session))
            section.card.flush {
                div.card-head { h2 { "Everyone" } }
                (group(true))
            }
            section.card.flush {
                div.card-head { h2 { "Bot admins" } }
                p.hint.commands-hint {
                    "The server owner, members with the Administrator permission, the bot's owners and the "
                    "admins of the server's Admins section (or added with /ownerbot)."
                }
                (group(false))
            }
            p.hint {
                "Type / in a channel of the server to use them. Options in grey are optional. "
                "Moderation commands only work on members below the bot's role. "
                "A command turned off disappears from Discord on every server"
                @if off > 0 { " (" (off) " off now)" }
                ". Everything stays configurable on this dashboard whatever is turned off."
            }
            div.form-actions {
                button.btn.primary type="submit" { "Save" }
            }
        }
    };
    bot_page(session, bot, Tab::Commands, flash, content)
}

// ---------------------------------------------------------------- server configuration

/// On/off switch (a styled checkbox).
fn switch(name: &str, label: &str, hint: &str, checked: bool) -> Markup {
    html! {
        label.switch {
            input type="checkbox" name=(name) value="on" checked[checked];
            span.switch-track aria-hidden="true" {}
            span.switch-text {
                strong { (label) }
                @if !hint.is_empty() { span.muted { (hint) } }
            }
        }
    }
}

fn field(id: &str, label: &str, hint: &str, control: Markup) -> Markup {
    html! {
        div.field {
            label for=(id) { (label) }
            (control)
            @if !hint.is_empty() { p.hint { (hint) } }
        }
    }
}

/// Dropdown of channels; `None` is always offered.
fn channel_select<'a>(
    name: &str,
    label: &str,
    hint: &str,
    channels: impl Iterator<Item = &'a Channel>,
    current: &Option<String>,
) -> Markup {
    field(
        name,
        label,
        hint,
        html! {
            select #(name) name=(name) {
                option value="" { "— None —" }
                @for channel in channels {
                    option value=(channel.id) selected[current.as_deref() == Some(channel.id.as_str())] {
                        @if channel.is_text() { "# " }
                        (channel.name)
                    }
                }
            }
        },
    )
}

/// The options of a role menu. Each carries why giving it to members may be
/// a mistake (`data-give-risk`), read by the warning before saving.
fn role_options(roles: &[Role], current: Option<&str>) -> Markup {
    html! {
        option value="" { "— None —" }
        @for role in roles {
            option value=(role.id) selected[current == Some(role.id.as_str())]
                data-give-risk=[role.staff_risk()] { "@" (role.name) }
        }
    }
}

/// A role with what could make picking it a mistake: given to members
/// (`give`), or trusted as staff (`staff`).
struct RoleRisk<'a> {
    role: &'a Role,
    give: Option<String>,
    staff: Option<String>,
}

fn role_risks<'a>(roles: &'a [Role], config: &GuildConfig) -> Vec<RoleRisk<'a>> {
    roles
        .iter()
        .map(|role| {
            let staff = if config.welcome.auto_roles.contains(&role.id) {
                Some("it is given to every new member (Welcome)".to_owned())
            } else if config.rules.verified_role.as_deref() == Some(role.id.as_str()) {
                Some("it is given to every verified member (Verification)".to_owned())
            } else if role.sounds_common() {
                Some("its name sounds like a role every member has".to_owned())
            } else {
                None
            };
            RoleRisk {
                role,
                give: role.staff_risk(),
                staff,
            }
        })
        .collect()
}

/// Checkboxes of roles. `warn` is `give` when the roles are handed to
/// members, `staff` when they get staff rights: risky picks ask for a
/// confirmation before saving.
fn role_checks(
    name: &str,
    legend: &str,
    hint: &str,
    roles: &[RoleRisk],
    selected: &[String],
    warn: &str,
) -> Markup {
    html! {
        fieldset.checks data-warn=(warn) data-warn-label=(legend) {
            legend { (legend) }
            @if !hint.is_empty() { p.hint { (hint) } }
            @if roles.is_empty() {
                p.muted { "Nothing to choose from on this server." }
            } @else {
                div.checks-list {
                    @for risk in roles {
                        @let id = risk.role.id.as_str();
                        label.check {
                            input type="checkbox" name=(name) value=(id)
                                checked[selected.iter().any(|s| s == id)]
                                data-role=(risk.role.name)
                                data-give-risk=[risk.give.as_deref()]
                                data-staff-risk=[risk.staff.as_deref()];
                            span { "@" (risk.role.name) }
                        }
                    }
                }
            }
        }
    }
}

/// Scrollable list of checkboxes: `(id, label)`.
fn checks(
    name: &str,
    legend: &str,
    hint: &str,
    items: &[(&str, String)],
    selected: &[String],
) -> Markup {
    html! {
        fieldset.checks {
            legend { (legend) }
            @if !hint.is_empty() { p.hint { (hint) } }
            @if items.is_empty() {
                p.muted { "Nothing to choose from on this server." }
            } @else {
                div.checks-list {
                    @for (id, label) in items {
                        label.check {
                            input type="checkbox" name=(name) value=(id)
                                checked[selected.iter().any(|s| s == id)];
                            span { (label) }
                        }
                    }
                }
            }
        }
    }
}

/// The sub-parts of a long section: listed under it in the side menu,
/// shown one at a time with the script (all of them without it).
fn module_parts(module: &str) -> &'static [(&'static str, &'static str)] {
    match module {
        "welcome" => &[
            ("message", "Welcome message"),
            ("roles", "Roles on arrival"),
            ("mentions", "Channel mentions"),
            ("dm", "Private message"),
        ],
        "tickets" => &[
            ("panel", "Panel and staff"),
            ("topics", "Topics and links"),
            ("look", "Look and form"),
        ],
        "levels" => &[
            ("settings", "XP and announcements"),
            ("rewards", "Role rewards"),
            ("channels", "Channels without XP"),
        ],
        _ => &[],
    }
}

/// One sub-part of a section (see [`module_parts`]); its title comes from
/// there. The module is found from the part id, unique per section.
fn part(id: &str, content: Markup) -> Markup {
    let title = ["welcome", "tickets", "levels"]
        .iter()
        .flat_map(|module| module_parts(module))
        .find(|(part, _)| *part == id)
        .map_or("", |(_, title)| title);
    html! {
        section.part id={ "part-" (id) } data-part=(id) {
            h3.part-title { (title) }
            (content)
        }
    }
}

/// Repeatable rows (links, buttons…): every row up to `max` is in the
/// page, saved ones first. With the script, empty rows wait behind an Add
/// button and each row gets a Remove button; without it they all show.
fn row_editor(
    legend: &str,
    hint: &str,
    add_label: &str,
    max: usize,
    row: impl Fn(usize) -> Markup,
) -> Markup {
    html! {
        fieldset.checks.rows data-rows {
            legend { (legend) }
            @if !hint.is_empty() { p.hint { (hint) } }
            div.rows-list {
                @for index in 0..max {
                    div.rows-item data-row {
                        div.rows-fields { (row(index)) }
                        button.btn.ghost.rows-remove type="button" data-row-remove aria-label="Remove this row" title="Remove" { "✕" }
                    }
                }
            }
            button.btn.rows-add type="button" data-row-add { "+ " (add_label) }
        }
    }
}

/// One labelled input of a [`row_editor`] row.
fn row_input(
    name: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    max: u32,
    kind: &str,
) -> Markup {
    html! {
        label.rows-field {
            span.label-text { (label) }
            input type=(kind) name=(name) value=(value) placeholder=(placeholder) maxlength=(max);
        }
    }
}

/// Rows of link buttons (label and https link), named `link_label` and
/// `link_url`.
fn link_rows(legend: &str, hint: &str, links: &[dc_core::guild::LinkButton], max: usize) -> Markup {
    row_editor(legend, hint, "Add a button", max, |index| {
        let link = links.get(index);
        html! {
            (row_input("link_label", "Button text", link.map_or("", |l| l.label.as_str()), "Bug reports", 80, "text"))
            (row_input("link_url", "Link", link.map_or("", |l| l.url.as_str()), "https://example.com", 512, "url"))
        }
    })
}

fn textarea(name: &str, label: &str, hint: &str, value: &str, rows: u8, max: u32) -> Markup {
    field(
        name,
        label,
        hint,
        html! {
            textarea #(name) name=(name) rows=(rows) maxlength=(max) { (value) }
        },
    )
}

fn number_input(name: &str, label: &str, hint: &str, value: u32, min: u32, max: u32) -> Markup {
    field(
        name,
        label,
        hint,
        html! {
            input #(name) type="number" name=(name) value=(value) min=(min) max=(max) required;
        },
    )
}

fn choice(name: &str, label: &str, hint: &str, options: &[(&str, &str)], current: &str) -> Markup {
    field(
        name,
        label,
        hint,
        html! {
            select #(name) name=(name) {
                @for (value, text) in options {
                    option value=(value) selected[*value == current] { (text) }
                }
            }
        },
    )
}

/// The form fields of one section of a server's configuration.
/// Is a secret configured for this bot (`.env` or `KEY_<SLUG>`)?
fn has_secret(bot: &BotView, key: &str) -> bool {
    dc_core::registry::read_env(&bot.def.dir, key).is_some()
}

/// Side color and banner of a panel. `banner`: the section can have a
/// banner (not the GitHub cards).
fn look_fields(look: &dc_core::guild::Look, banner: bool) -> Markup {
    let custom = !look.color.is_empty();
    let color = if custom {
        look.color.as_str()
    } else {
        "#6f9cff"
    };
    html! {
        h2.section-title { "Look" }
        div.look-row {
            label.check {
                input type="checkbox" name="custom_color" value="on" checked[custom];
                span { "Custom side color" }
            }
            input.color-input type="color" name="color" value=(color) aria-label="Side color";
        }
        (switch("hide_bar", "Hide the colored bar", "No colored bar on the side of the card: a plain look (the side color is then not shown).", look.hide_bar))
        @if banner {
            (switch("banner", "Show a banner", "The title drawn on the bot's card background (Settings → Card background), with a small label above and a subtitle, like the Misty bot.", look.banner))
            div.field-row {
                (field("look_label", "Small label", "Empty: the bot's name.", html! {
                    input #look_label type="text" name="look_label" value=(look.label) maxlength="40" placeholder="Welcome";
                }))
                (field("look_subtitle", "Subtitle", "", html! {
                    input #look_subtitle type="text" name="look_subtitle" value=(look.subtitle) maxlength="120";
                }))
            }
        }
    }
}

/// GitHub works without a token, but checks less often. Only panel admins,
/// who can set the token, are told.
fn github_token_hint(bot: &BotView, is_admin: bool) -> Markup {
    let key = format!(
        "GITHUB_TOKEN_{}",
        bot.def.slug.to_uppercase().replace('-', "_")
    );
    html! {
        @if is_admin && !has_secret(bot, "GITHUB_TOKEN") {
            div.notice role="status" {
                "Without " code { (key) } " (a GitHub token with no permission) GitHub allows 60 requests per hour: "
                "the bot then checks every 10 to 15 minutes instead of every 1 to 2."
            }
        }
    }
}

/// A feature that needs a key set on the server. Panel admins get the
/// variable to set; bot owners, who cannot set it, are told whom to ask.
fn missing_secret(what: &str, keys: &str, is_admin: bool) -> Markup {
    html! {
        div.notice.warn role="status" {
            @if is_admin {
                (what) " needs " code { (keys) } " in the bot's settings on the server (Coolify "
                "environment variables). Until then it stays off, even when enabled here."
            } @else {
                (what) " is not available on this bot yet: ask your administrator to add it. "
                "Until then it stays off, even when enabled here."
            }
        }
    }
}

fn guild_fields(
    is_admin: bool,
    module: &str,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
) -> Markup {
    let text_channels = || context.channels.iter().filter(|c| c.is_text());
    let categories = || context.channels.iter().filter(|c| c.is_category());
    let roles = &context.roles;
    let risks = role_risks(roles, config);
    let channel_items: Vec<(&str, String)> = text_channels()
        .map(|c| (c.id.as_str(), format!("# {}", c.name)))
        .collect();

    match module {
        "style" => {
            let style = &config.style;
            let look = dc_core::guild::Look {
                color: style.color.clone(),
                hide_bar: style.hide_bar,
                ..Default::default()
            };
            html! {
                h2 { "Message style" }
                p.muted { "The look of every message of the bot on this server: answers to commands, notices, welcome and log messages, panels." }
                (look_fields(&look, false))
                p.hint { "The color applies to the cards without a color of their own (answers, information, panels without a custom color). Green, orange and red keep meaning success, warning and error. Panels with their own look keep it. With the bar hidden, no color shows at all." }
            }
        }
        "admins" => {
            let admins = &config.admins;
            html! {
                h2 { "Bot admins" }
                p.muted {
                    "Admins can use the moderation and settings commands. The server owner, members with "
                    "Discord's Administrator permission and the owners of this bot are always admins."
                }
                (textarea("users", "Admin members", "One Discord user id per line. In Discord: enable Developer Mode, then right-click a member and choose Copy User ID. The /ownerbot command edits this list too.", &admins.users.join("\n"), 5, 1200))
                (role_checks("roles", "Admin roles", "Every member with one of these roles is an admin.", &risks, &admins.roles, "staff"))
            }
        }
        "welcome" => {
            let welcome = &config.welcome;
            html! {
                h2 { "Welcome" }
                (part("message", html! {
                    (switch("enabled", "Welcome new members", "Posts a message when someone joins.", welcome.enabled))
                    (channel_select("channel", "Welcome channel", "", text_channels(), &welcome.channel))
                    (textarea("text", "Message", "Placeholders: {user} mentions the member, {name} their name, {server} the server name, {count} the member number.", &welcome.message, 4, 1800))
                    (switch("image", "Attach the welcome image", "A card with the member's avatar, name and member number.", welcome.image))
                    (switch("thread", "Open a thread on each welcome message", "Members can greet the newcomer there without filling the channel. The bot needs the Create Public Threads permission in the welcome channel.", welcome.thread))
                    (field("thread_name", "Thread name", "Placeholders: {name} the member's name, {server} the server name.", html! {
                        input #thread_name type="text" name="thread_name" value=(welcome.thread_name) maxlength="100";
                    }))
                }))
                (part("roles", html! {
                    (role_checks("roles", "Roles given on arrival", "The bot's role must be above these roles.", &risks, &welcome.auto_roles, "give"))
                }))
                (part("mentions", html! {
                    (checks("channels", "Mention new members in these channels", "Optional, up to 10. The bot mentions each new member in every channel ticked here, then deletes the mention after a few seconds: the channels light up for them without leaving messages behind. Works even if the welcome message is off.", &channel_items, &welcome.ping_channels))
                    (number_input("ping_seconds", "Delete the mentions after (seconds)", "", welcome.ping_seconds, 1, 60))
                }))
                (part("dm", html! {
                    (switch("dm_enabled", "Send a private message to new members", "Members who do not accept DMs simply do not get it. Works even if the welcome message is off.", welcome.dm_enabled))
                    (textarea("dm_text", "Message", "Placeholders: {user}, {server}. Discord formatting works.", &welcome.dm_text, 5, 1800))
                    (textarea("dm_text_en", "English version (optional)", "When filled in, the message gets a language button to switch between the two.", &welcome.dm_text_en, 5, 1800))
                    (switch("dm_safety", "Add the anti-scam tips", "Staff never DMs first, never share your seed phrase, and how to turn off DMs (with a picture).", welcome.dm_safety))
                    (link_rows("Link buttons", "Up to 3 buttons under the private message, each opening a link (https://…).", &welcome.dm_links, dc_core::guild::MAX_DM_LINKS))
                }))
            }
        }
        "rules" => {
            let rules = &config.rules;
            html! {
                h2 { "Rules" }
                (switch("enabled", "Post the rules message", "The bot posts it in the channel below and keeps it up to date. Turn it off to only use the verification.", rules.enabled))
                (channel_select("channel", "Rules channel", "", text_channels(), &rules.channel))
                (field("title", "Title", "", html! {
                    input #title type="text" name="title" value=(rules.title) maxlength="80" required;
                }))
                (textarea("text", "Rules", "Discord formatting works: **bold**, lists, links.", &rules.text, 9, 1800))
                p.hint {
                    @if rules.verify_under_rules() {
                        "The Verify button is shown under the rules. To post it in a message of its own, choose another channel in the Verification section."
                    } @else if rules.verifying() {
                        "The verification has its own message (Verification section)."
                    } @else {
                        "The verification is off (Verification section)."
                    }
                }
                (look_fields(&rules.look, true))
            }
        }
        "verification" => {
            let rules = &config.rules;
            let modes = [
                ("button", "Button — one click to accept"),
                ("colors", "Colors — click the button of the right color"),
                ("captcha", "Captcha — type the code from an image"),
                ("activity", "Activity — captcha in a Discord Activity"),
                ("web", "Website — captcha on a page of this site, by link"),
            ];
            let styles = [
                ("text", "Text — type the code shown in an image"),
                ("slide", "Slide — slide a puzzle piece into place"),
            ];
            html! {
                h2 { "Verification" }
                (switch("enabled", "Verify new members", "Members click Verify, pass the check below and get the verified role.", rules.verifying()))
                @if rules.verifying() && rules.verified_role.is_none() {
                    div.notice.warn role="status" { "Choose the verified role below, or nobody can be verified." }
                }
                @if rules.verifying() && !rules.verify_under_rules() && rules.verify_message_channel().is_none() {
                    div.notice.warn role="status" { "The Verify button is posted nowhere yet: choose a verification channel, or turn the rules message on." }
                }
                (channel_select("channel", "Verification channel", "Empty or the rules channel: the Verify button goes under the rules. Another channel: the bot posts a verification message of its own there, with the title and text below.", text_channels(), &rules.verify_channel))
                (field("title", "Title of the verification message", "", html! {
                    input #title type="text" name="title" value=(rules.verify_title) maxlength="80" required;
                }))
                (textarea("text", "Text of the verification message", "", &rules.verify_text, 3, 1800))
                (look_fields(&rules.verify_look, true))
                (choice("verification", "How members verify", "Website gives each member a personal link to a captcha page. The Activity opens it inside Discord but needs a one-time setup by the administrator; until then members get the image captcha.", &modes, &rules.verification))
                (choice("captcha_style", "Captcha on the website and in the Activity", "", &styles, &rules.captcha_style))
                (field("role", "Verified role", "Given once verified. Use it to unlock the rest of the server.", html! {
                    select #role name="role" data-warn="give" data-warn-label="Verified role" { (role_options(roles, rules.verified_role.as_deref())) }
                }))
                (field("remove_role", "Role removed once verified", "Optional. For example an \"Unverified\" role given on arrival in the Welcome section.", html! {
                    select #remove_role name="remove_role" { (role_options(roles, rules.remove_role.as_deref())) }
                }))
            }
        }
        "tickets" => {
            let tickets = &config.tickets;
            html! {
                h2 { "Tickets" }
                (part("panel", html! {
                    (switch("enabled", "Enable tickets", "The bot posts a panel members use to open a private channel with the staff.", tickets.enabled))
                    (channel_select("channel", "Panel channel", "", text_channels(), &tickets.panel_channel))
                    (channel_select("category", "Ticket category", "New ticket channels are created in this category. Inside tickets, members can post anything (links, invites, the scam they report): the anti-scam, link lock and AutoMod leave tickets alone, so nobody is banned by mistake.", categories(), &tickets.category))
                    (channel_select("log_channel", "Transcript channel", "A transcript is sent here when a ticket is closed.", text_channels(), &tickets.log_channel))
                    (role_checks("roles", "Staff roles", "These roles can see, claim and close tickets.", &risks, &tickets.staff_roles, "staff"))
                    (field("title", "Panel title", "", html! {
                        input #title type="text" name="title" value=(tickets.title) maxlength="80" required;
                    }))
                    (textarea("text", "Panel text", "", &tickets.text, 4, 1800))
                }))
                (part("topics", html! {
                    (textarea("topics", "Topics", "Optional, one per line (10 max). Members then pick a topic from a menu.", &tickets.topics.join("\n"), 4, 900))
                    (row_editor(
                        "Topics answered with a link",
                        "When a member picks one of these topics, they first get the link privately (e.g. your bug report page), with a Human assistance button to open the ticket anyway.",
                        "Add a topic with a link",
                        dc_core::guild::MAX_TICKET_REDIRECTS,
                        |index| {
                            let redirect = tickets.redirects.get(index);
                            let current = redirect.map_or("", |r| r.topic.as_str());
                            html! {
                                label.rows-field {
                                    span.label-text { "Topic" }
                                    @if tickets.topics.is_empty() {
                                        input type="text" name="redirect_topic" value=(current) placeholder="bug" maxlength="80";
                                    } @else {
                                        select name="redirect_topic" {
                                            option value="" { "— Pick a topic —" }
                                            @for topic in &tickets.topics {
                                                option value=(topic) selected[topic == current] { (topic) }
                                            }
                                            @if !current.is_empty() && !tickets.topics.iter().any(|t| t == current) {
                                                option value=(current) selected { (current) " (word)" }
                                            }
                                        }
                                    }
                                }
                                (row_input("redirect_url", "Link", redirect.map_or("", |r| r.url.as_str()), "https://mistly.cc/bugs", 512, "url"))
                                label.rows-field.wide {
                                    span.label-text { "Message (optional)" }
                                    input type="text" name="redirect_text" value=(redirect.map_or("", |r| r.text.as_str()))
                                        placeholder="Default: a sentence with the link and the Human assistance button" maxlength="1000";
                                }
                            }
                        },
                    ))
                    @if tickets.topics.is_empty() {
                        p.hint { "Tip: add topics above (e.g. Report a bug) so members pick one from a menu; a link then applies to the topics containing its word." }
                    }
                    (number_input("max_open", "Open tickets per member", "", tickets.max_open, 1, 5))
                }))
                (part("look", html! {
                    (look_fields(&tickets.look, true))
                    (field("panel_image", "Extra picture above the panel", "Optional https:// picture (PNG, JPG, GIF) in its own block above the panel. Not needed with the banner above, which the bot draws itself.", html! {
                        input #panel_image type="url" name="panel_image" value=(tickets.panel_image) maxlength="300" placeholder="https://example.com/support-banner.png";
                    }))
                    h2.section-title { "Inside a ticket" }
                    (switch("priority", "Let members pick a priority", "A menu in the ticket: Low 🟢, Normal 🟡, High 🟠 or Urgent 🔴. The member and the staff can change it; the ticket's color follows it, and Urgent pings the staff roles.", tickets.priority))
                    (switch("intro_banner", "Banner in tickets", "A banner drawn by the bot at the top of each ticket, like the welcome cards: the ticket number, its topic and its priority, on the bot's card background (Settings → Card background), in the ticket's color.", tickets.intro_banner))
                    (field("image_url", "Or a picture link", "Optional https:// picture shown at the top of each ticket when the banner is off.", html! {
                        input #image_url type="url" name="image_url" value=(tickets.image) maxlength="300" placeholder="https://example.com/ticket.png";
                    }))
                    (textarea("greeting", "Greeting", "First words of a new ticket. {user} mentions the member. Empty: a short default sentence (in French for French topics).", &tickets.greeting, 3, 1800))
                    (switch("questions", "Ask questions before opening", "A form opens first; the answers are posted in the ticket. Topics with \"bug\" in their name ask for the steps, what happened, what was expected, whether it happens every time and a crash code; topics about an idea or a feature ask for the idea, why and how; the others ask for the request. In French when the topic is in French.", tickets.questions))
                }))
            }
        }
        "levels" => {
            let xp = &config.xp;
            let announce = [
                ("off", "Do not announce"),
                ("same", "In the channel where it happened"),
                ("channel", "In the channel below"),
            ];
            let rows = (xp.rewards.len() + 1).clamp(5, dc_core::guild::MAX_REWARDS);
            html! {
                h2 { "Levels" }
                (part("settings", html! {
                    (switch("enabled", "Enable levels", "Members earn XP by chatting. Commands: /rank and /leaderboard.", xp.enabled))
                    div.field-row {
                        (number_input("min_xp", "Minimum XP per message", "", xp.min_xp, 1, 500))
                        (number_input("max_xp", "Maximum XP per message", "", xp.max_xp, 1, 500))
                        (number_input("cooldown", "Cooldown (seconds)", "", xp.cooldown_secs, 0, 3600))
                    }
                    (choice("announce", "Level-up announcements", "", &announce, &xp.announce))
                    (channel_select("channel", "Announcement channel", "Used when announcements go to a specific channel.", text_channels(), &xp.announce_channel))
                }))
                (part("rewards", html! {
                    fieldset.checks {
                        legend { "Role rewards" }
                        p.hint { "Give a role when a member reaches a level. Leave a level empty to skip the row." }
                        @for index in 0..rows {
                            @let reward = xp.rewards.get(index);
                            div.reward-row {
                                input type="number" name="reward_level" min="1" max="500" placeholder="Level"
                                    aria-label="Level" value=[reward.map(|r| r.level)];
                                select name="reward_role" aria-label="Role" data-warn="give" data-warn-label="Role rewards" {
                                    (role_options(roles, reward.map(|r| r.role.as_str())))
                                }
                            }
                        }
                    }
                }))
                (part("channels", html! {
                    (checks("channels", "Channels without XP", "", &channel_items, &xp.ignored_channels))
                }))
            }
        }
        "logs" => {
            let logs = &config.logs;
            html! {
                h2 { "Logs" }
                (switch("enabled", "Enable logs", "", logs.enabled))
                (channel_select("channel", "Log channel", "Keep it private to the staff.", text_channels(), &logs.channel))
                (switch("log_message_delete", "Deleted messages", "", logs.message_delete))
                (switch("log_message_edit", "Edited messages", "With the text before and after.", logs.message_edit))
                (switch("log_channels", "Channels", "Created, deleted, renamed or topic changed.", logs.channels))
                (switch("log_members", "Members", "Arrivals, departures and verifications.", logs.members))
                (switch("log_moderation", "Moderation", "Mutes, kicks, bans, locks and setting changes made with the bot.", logs.moderation))
            }
        }
        "security" => {
            let rules = &config.anti_scam;
            html! {
                h2 { "Anti-scam" }
                p.muted { "Automatic checks on every message. Bot admins and members who can manage messages, kick or manage the server are never affected." }
                (switch("invites", "Block Discord invites", "Even disguised ones (line breaks, look-alike dots, invisible characters). The message is deleted and its author kicked (1 hour timeout if the kick fails).", rules.invites))
                (switch("insider", "Block the \"insider\" scam pitch", "The recurring \"new to crypto? join an insider, text me\" message, even reworded. Deleted, author banned. Also: the same message posted in 3 channels within 15 minutes is removed everywhere and its author timed out for a day.", rules.insider))
                (switch("images", "Check pictures with AI", "Recruiting ads such as \"I make 10 people rich, DM me on Telegram\" are deleted and their author banned. A ban needs both a promise of gains and an invitation to get in touch, written in the picture.", rules.images))
                @if rules.images && !has_secret(bot, "GEMINI_API_KEY") {
                    (missing_secret("Checking pictures", &format!("GEMINI_API_KEY_{}", bot.def.slug.to_uppercase().replace('-', "_")), is_admin))
                }
                (switch("new_member_ca", "Block token addresses from new members", "A memecoin contract address (CA) posted by a member who joined recently, on any chain (Solana, Ethereum, Base, BSC, Arbitrum, Tron, TON, Sui…): the message is deleted, the member is timed out briefly and gets a private message explaining why. Wallet addresses are allowed: the bot asks Solana and DexScreener whether the address is a token.", rules.blocks_new_member_ca(&bot.def.packs)))
                div.field-row {
                    (number_input("ca_days", "New member: on the server for less than (days)", "", rules.ca_min_days, 1, 90))
                    (number_input("ca_timeout", "Timeout (seconds)", "0: none. 60 = 1 minute.", rules.ca_timeout_secs, 0, 86_400))
                }
                (channel_select("channel", "Staff channel", "Scam pictures are reposted here with an Unban button, and failed sanctions are reported. Keep it private.", text_channels(), &rules.staff_channel))
                p.hint { "A ban falls back to a kick, then to a 28 day timeout, when Discord refuses it." }
            }
        }
        "roles" => {
            let panel = &config.role_panel;
            let rows = (panel.buttons.len() + 1).clamp(5, dc_core::guild::MAX_ROLE_BUTTONS);
            html! {
                h2 { "Role panel" }
                (switch("enabled", "Post the role panel", "Members click a button to take or drop a role. The bot posts the panel and keeps it up to date.", panel.enabled))
                (channel_select("channel", "Panel channel", "", text_channels(), &panel.channel))
                (field("title", "Title", "", html! {
                    input #title type="text" name="title" value=(panel.title) maxlength="80" required;
                }))
                (look_fields(&panel.look, true))
                fieldset.checks {
                    legend { "Buttons" }
                    p.hint { "Up to 10. Roles with moderation or admin permissions are never given, and the bot's role must be above these roles. Leave the role empty to skip a row." }
                    @for index in 0..rows {
                        @let button = panel.buttons.get(index);
                        div.role-row {
                            select name="button_role" aria-label="Role" data-warn="give" data-warn-label="Role panel buttons" {
                                (role_options(roles, button.map(|b| b.role.as_str())))
                            }
                            input type="text" name="button_label" placeholder="Label" maxlength="80" aria-label="Label"
                                value=[button.map(|b| b.label.as_str())];
                            input type="text" name="button_emoji" placeholder="Emoji" maxlength="8" aria-label="Emoji"
                                value=[button.map(|b| b.emoji.as_str())];
                            input type="text" name="button_description" placeholder="Description (optional)" maxlength="200"
                                aria-label="Description" value=[button.map(|b| b.description.as_str())];
                        }
                    }
                }
            }
        }
        "assistant" => {
            let assistant = &config.assistant;
            html! {
                h2 { "AI assistant" }
                (switch("enabled", "Answer members who mention the bot", "Short answers (1 to 3 sentences) in the language of the question, powered by Gemini.", assistant.enabled))
                @if !has_secret(bot, "GEMINI_API_KEY") {
                    (missing_secret("The assistant", &format!("GEMINI_API_KEY_{}", bot.def.slug.to_uppercase().replace('-', "_")), is_admin))
                }
                (textarea("context", "What the assistant knows", "Examples of questions and answers, facts about the server, links it may give, rules to follow. Empty: the bot's default knowledge.", &assistant.context, 12, 12000))
                (checks("channels", "Channels where it answers", "None ticked: everywhere.", &channel_items, &assistant.channels))
                div.field-row {
                    (number_input("max_length", "Longest question (characters)", "", assistant.max_length, 50, 2000))
                    (number_input("cooldown", "Seconds between two questions of a member", "", assistant.cooldown_secs, 1, 600))
                }
            }
        }
        "twitch" => {
            let twitch = &config.twitch;
            html! {
                h2 { "Twitch alerts" }
                (switch("enabled", "Announce when streamers go live", "Checked every minute.", twitch.enabled))
                @if !has_secret(bot, "TWITCH_CLIENT_ID") || !has_secret(bot, "TWITCH_CLIENT_SECRET") {
                    @let slug = bot.def.slug.to_uppercase().replace('-', "_");
                    (missing_secret("Twitch alerts", &format!("TWITCH_CLIENT_ID_{slug} and TWITCH_CLIENT_SECRET_{slug}"), is_admin))
                }
                (channel_select("channel", "Alert channel", "", text_channels(), &twitch.channel))
                (field("role", "Role mentioned", "Optional, e.g. a \"Twitch alerts\" role members can take in the role panel.", html! {
                    select #role name="role" { (role_options(roles, twitch.role.as_deref())) }
                }))
                (textarea("logins", "Streamers", "Twitch user names, one per line (10 at most), e.g. dh_trenches.", &twitch.logins.join("\n"), 4, 400))
            }
        }
        "reminders" => {
            let reminders = &config.reminders;
            html! {
                h2 { "Safety reminders" }
                (switch("enabled", "Post an anti-scam reminder regularly", "Staff never DMs first, never share your seed phrase, how to turn off DMs.", reminders.enabled))
                (channel_select("channel_fr", "French channel", "", text_channels(), &reminders.channel_fr))
                (channel_select("channel_en", "English channel", "", text_channels(), &reminders.channel_en))
                (number_input("interval", "Every (hours)", "", reminders.interval_hours, 6, 336))
            }
        }
        "releases" => {
            let releases = &config.releases;
            html! {
                h2 { "Release announcements" }
                (switch("enabled", "Announce new versions", "Each new GitHub release of the repository is posted with a banner (the project's picture, the version and what changed since the previous one), its notes, its files and buttons. Checked every 2 minutes.", releases.enabled))
                (github_token_hint(bot, is_admin))
                (field("repo", "Repository", "owner/name of a public repository, e.g. Misty-MC/Misty.", html! {
                    input #repo type="text" name="repo" value=(releases.repo) maxlength="200" placeholder="owner/name";
                }))
                (channel_select("channel", "Announcement channel", "", text_channels(), &releases.channel))
                (field("role", "Role mentioned", "Optional.", html! {
                    select #role name="role" { (role_options(roles, releases.role.as_deref())) }
                }))
                (switch("prereleases", "Announce pre-releases too", "", releases.prereleases))
                (field("download_url", "Download link", "Optional. The Download button; empty: the file itself when the release has only one, else the files are listed with their links. Also used by /download and the status panel.", html! {
                    input #download_url type="url" name="download_url" value=(releases.download_url) maxlength="300" placeholder="https://";
                }))
                (field("website", "Website", "Optional. Shown by /download and the status panel.", html! {
                    input #website type="url" name="website" value=(releases.website) maxlength="300" placeholder="https://";
                }))
                p.hint { "/release and /download show the latest version of this repository." }
                fieldset.checks {
                    legend { "More repositories" }
                    p.hint {
                        "Up to " (dc_core::guild::MAX_RELEASE_ALERTS) ", each announced in its own channel with its own role. "
                        "They use the switch, the website and the look of this section. Leave the repository empty to remove a row."
                    }
                    @let rows = (releases.alerts.len() + 1).clamp(2, dc_core::guild::MAX_RELEASE_ALERTS);
                    @for index in 0..rows {
                        @let alert = releases.alerts.get(index);
                        div.alert-row {
                            input type="text" name="alert_repo" maxlength="200" placeholder="owner/name"
                                aria-label="Repository" value=[alert.map(|a| a.repo.as_str())];
                            select name="alert_channel" aria-label="Channel" {
                                option value="" { "— Channel —" }
                                @for channel in text_channels() {
                                    option value=(channel.id) selected[alert.and_then(|a| a.channel.as_deref()) == Some(channel.id.as_str())] {
                                        "# " (channel.name)
                                    }
                                }
                            }
                            select name="alert_role" aria-label="Role mentioned" data-warn="give" data-warn-label="Release role" {
                                (role_options(roles, alert.and_then(|a| a.role.as_deref())))
                            }
                            select name="alert_pre" aria-label="Pre-releases" {
                                option value="no" selected[!alert.is_some_and(|a| a.prereleases)] { "Releases only" }
                                option value="yes" selected[alert.is_some_and(|a| a.prereleases)] { "With pre-releases" }
                            }
                            input type="url" name="alert_download" maxlength="300" placeholder="Download link (optional)"
                                aria-label="Download link" value=[alert.map(|a| a.download_url.as_str())];
                        }
                    }
                }
                (look_fields(&releases.look, false))
                p.hint { "Default: blue, amber for pre-releases." }
            }
        }
        "github" => {
            let feed = &config.github;
            let events = [
                ("push", "Commits"),
                ("pull_request", "Pull requests"),
                ("issues", "Issues"),
                ("star", "Stars"),
                ("fork", "Forks"),
                ("tag", "Tags and branches"),
            ];
            let items: Vec<(&str, String)> = events
                .iter()
                .map(|(id, label)| (*id, (*label).to_owned()))
                .collect();
            html! {
                h2 { "GitHub activity" }
                (switch("enabled", "Post the activity of repositories", "Commits, pull requests, issues, stars, forks and tags, with the author's picture. Checked every minute; the first check only records where each repository stands.", feed.enabled))
                (github_token_hint(bot, is_admin))
                (channel_select("channel", "Channel", "", text_channels(), &feed.channel))
                (textarea("repos", "Repositories", "Public repositories, one per line (10 at most): owner/name or their GitHub link.", &feed.repos.join("\n"), 4, 2000))
                (checks("events", "What to post", "", &items, &feed.events))
                h2.section-title { "Details" }
                (switch("stats", "Show lines added and removed", "Under each push and pull request: the lines added and removed, and the number of files changed.", feed.stats))
                (switch("threads", "Open a thread with the full commit messages", "Under each push, a thread with one message per commit: its whole message, its lines and its files. The bot needs the Create Public Threads and Send Messages in Threads permissions.", feed.threads))
                (look_fields(&dc_core::guild::Look { color: feed.color.clone(), hide_bar: feed.hide_bar, ..Default::default() }, false))
                p.hint { "Default: one color per kind of activity (green opened, purple merged, red closed…)." }
            }
        }
        "status" => {
            let status = &config.status;
            let sites: Vec<String> = status
                .sites
                .iter()
                .map(|s| format!("{} | {}", s.name, s.url))
                .collect();
            html! {
                h2 { "Status panel" }
                (switch("enabled", "Keep a status panel up to date", "One message, edited every 5 minutes: each website up or down with its recent history, and the numbers below. Members can refresh it.", status.enabled))
                (channel_select("channel", "Channel", "", text_channels(), &status.channel))
                (textarea("sites", "Websites", "Up to 8, one per line: Name | https://address", &sites.join("\n"), 5, 3000))
                (field("repo", "Repository for the numbers", "Optional: latest version, downloads and stars. Empty: the repository of the release announcements.", html! {
                    input #repo type="text" name="repo" value=(status.repo) maxlength="200" placeholder="owner/name";
                }))
                (field("players_url", "Player count", "Optional: an address answering {\"players\": 123}.", html! {
                    input #players_url type="url" name="players_url" value=(status.players_url) maxlength="300" placeholder="https://";
                }))
            }
        }
        "todo" => {
            let todo = &config.todo;
            html! {
                h2 { "Staff tasks" }
                (switch("enabled", "Show the staff tasks", "A panel lists the tasks to do. Each one has a Claim button on its right; once claimed it becomes Finish. The staff adds tasks with the Add a task button or /todo add.", todo.enabled))
                (channel_select("channel", "Panel channel", "A channel only the staff can see.", text_channels(), &todo.channel))
                (role_checks("roles", "Staff roles", "These roles can add, claim and finish tasks. The bot admins always can. Only the member who claimed a task (or an admin) can finish it or give it back.", &risks, &todo.staff_roles, "staff"))
                (field("title", "Panel title", "", html! {
                    input #title type="text" name="title" value=(todo.title) maxlength="80" required;
                }))
                (textarea("text", "Panel text", "Optional, shown above the tasks.", &todo.text, 3, 1800))
                (switch("show_done", "Show the last finished tasks", "The 3 last ones, crossed out, under the open tasks.", todo.show_done))
                (look_fields(&todo.look, true))
                p.hint { "The panel shows 7 tasks at most (a Discord limit); /todo list shows all of them." }
            }
        }
        "games" => {
            let games = &config.games;
            let max = dc_core::guild::MAX_GAME_SERVERS;
            // The saved servers, then one empty row to add another.
            let rows = (games.servers.len() + 1).min(max);
            html! {
                h2 { "Game servers" }
                (switch("enabled", "Show the game servers", "Their state, players and ping, with /server and a panel per server kept up to date (every 5 minutes) in its channel.", games.enabled))
                p.hint {
                    "Up to " (max) " servers, Minecraft (Java edition) or Rust. Fill the empty row to add one, empty an address to remove one. "
                    "/server shows the first one, or the one named: /server name:Rust. "
                    "/map shows the map of the first Rust server (or the one named)."
                }
                @for index in 0..rows {
                    @let server = games.servers.get(index);
                    @let kind = server.map(|s| s.kind).unwrap_or_default();
                    fieldset.game-server {
                        legend { @if let Some(server) = server { (server.name) } @else { "New server" } }
                        div.game-row {
                            label {
                                span.label-text { "Game" }
                                select name="game_kind" {
                                    @for option in dc_core::guild::GameKind::ALL {
                                        option value=(option.id()) selected[option == kind] { (option.label()) }
                                    }
                                }
                            }
                            label {
                                span.label-text { "Address" }
                                input type="text" name="game_address" maxlength="120" placeholder="play.example.com"
                                    value=[server.map(|s| s.address.as_str())];
                            }
                            label {
                                span.label-text { "Name" }
                                input type="text" name="game_name" maxlength="80" placeholder="Default: the game's name"
                                    value=[server.map(|s| s.name.as_str())];
                            }
                            label {
                                span.label-text { "Panel channel" }
                                select name="game_channel" {
                                    option value="" { "— None: /server only —" }
                                    @for channel in text_channels() {
                                        option value=(channel.id) selected[server.and_then(|s| s.channel.as_deref()) == Some(channel.id.as_str())] {
                                            "# " (channel.name)
                                        }
                                    }
                                }
                            }
                            label {
                                span.label-text { "Players online" }
                                select name="game_players" {
                                    option value="yes" selected[server.is_none_or(|s| s.show_players)] { "Show their names" }
                                    option value="no" selected[server.is_some_and(|s| !s.show_players)] { "Count only" }
                                }
                            }
                        }
                        label.game-description {
                            span.label-text { "Map for /map (Rust only)" }
                            input type="text" name="game_map" maxlength="512"
                                placeholder="Empty: read from the server. Or: 4250 1337 (size seed), a rustmaps.com/map link, or a picture link"
                                value=[server.map(|s| s.map.as_str())];
                        }
                        label.game-description {
                            span.label-text { "Description" }
                            textarea name="game_description" rows="2" maxlength="1800" placeholder="Optional, shown under the picture." {
                                (server.map_or("", |s| s.description.as_str()))
                            }
                        }
                    }
                }
                p.hint {
                    "Minecraft: play.example.com or 1.2.3.4:25565, SRV records are followed; names of players online are a sample given by the server. "
                    "Rust: the address of client.connect, e.g. 1.2.3.4:28015 (28015 when no port is given); the bot also tries the two next ports, where the query port usually is. Rust gives the player count, not the names."
                }
            }
        }
        "resources" => {
            let resources = &config.resources;
            html! {
                h2 { "Resources" }
                p.muted { "One message gathering every useful link of your server: website, downloads, socials, docs… grouped in sections. The bot posts it and keeps it up to date when you save." }
                (switch("enabled", "Post the resources message", "", resources.enabled))
                (channel_select("channel", "Channel", "Tip: a read-only channel such as #resources.", text_channels(), &resources.channel))
                (field("title", "Title", "", html! {
                    input #title type="text" name="title" value=(resources.title) maxlength="80" required;
                }))
                (textarea("text", "Text under the title", "", &resources.text, 3, 1800))
                (field("image_url", "Picture link", "Optional https:// picture at the top. Or turn on the banner below: the bot draws the title on its card background, like the other panels.", html! {
                    input #image_url type="url" name="image_url" value=(resources.image) maxlength="300" placeholder="https://example.com/banner.png";
                }))
                (row_editor(
                    "Links",
                    "Links with the same section are shown together, in the order of their first link. With a description, a link gets its own line and a button on the right (Open, Download, Join…); without one, it is a button among the others at the end of its section. Discord shows 40 elements per message at most: extra links are left out.",
                    "Add a link",
                    dc_core::guild::MAX_RESOURCE_LINKS,
                    |index| {
                        let link = resources.links.get(index);
                        let cell = |f: fn(&dc_core::guild::ResourceLink) -> &str| link.map_or("", f);
                        html! {
                            (row_input("res_section", "Section", cell(|l| &l.section), "Play now", 80, "text"))
                            (row_input("res_label", "Name", cell(|l| &l.label), "Play in your browser", 80, "text"))
                            (row_input("res_description", "Description (optional)", cell(|l| &l.description), "Empty: a button with the others", 200, "text"))
                            (row_input("res_button", "Button", cell(|l| &l.button), "Open", 40, "text"))
                            label.rows-field.wide {
                                span.label-text { "Link" }
                                input type="url" name="res_url" value=(cell(|l| &l.url)) placeholder="https://example.com" maxlength="512";
                            }
                        }
                    },
                ))
                (field("footer", "Footer", "Small text at the bottom, e.g. Need a hand? Open a ticket.", html! {
                    input #footer type="text" name="footer" value=(resources.footer) maxlength="300";
                }))
                (look_fields(&resources.look, true))
            }
        }
        "forum" => {
            let forum = &config.forum;
            let forums: Vec<(&str, String)> = context
                .channels
                .iter()
                .filter(|c| matches!(c.kind, 15 | 16))
                .map(|c| (c.id.as_str(), format!("# {}", c.name)))
                .collect();
            html! {
                h2 { "Forum replies" }
                p.muted { "In a forum channel, each post is a thread with its own title. The bot can answer every new post automatically: a thank you, where to find help, what to add to a bug report…" }
                (switch("enabled", "Answer new forum posts", "The answer comes a few seconds after the post is created. The bot needs the Send Messages in Threads permission in the forums.", forum.enabled))
                @if forums.is_empty() {
                    div.notice role="status" {
                        strong { "This server has no forum channel yet." }
                        " Create one in Discord (Create Channel → Forum), then come back: it will show up here. "
                        "Until then the answer is sent in every forum created later."
                    }
                } @else {
                    (checks("channels", "Forums", "None ticked: every forum of the server, including those created later.", &forums, &forum.channels))
                }
                (textarea("text", "Answer", "Placeholders: {user} mentions the author, {title} the post's title, {server} the server name. Discord formatting works (**bold**, links…).", &forum.message, 5, 1800))
                (link_rows("Buttons under the answer", "Optional, up to 5 buttons opening a link: your bug page, a guide, the rules…", &forum.buttons, dc_core::guild::MAX_FORUM_BUTTONS))
            }
        }
        "automod" => {
            let automod = &config.automod;
            let presets: Vec<(&str, String)> = vec![
                ("profanity", "Profanity (insults, swearing)".to_owned()),
                ("sexual", "Sexual content".to_owned()),
                ("slurs", "Slurs and hate speech".to_owned()),
            ];
            html! {
                h2 { "AutoMod" }
                p.muted { "Anti-spam, mention spam and blocked words use Discord's own AutoMod: the bot creates the rules (Server Settings › AutoMod) and keeps them in line with this page, and Discord blocks the message before anyone sees it. Flood and raid detection run in the bot. The bot needs the Manage Server permission. Bot admins and members who can manage the server are never affected." }

                h3 { "Anti-spam" }
                (switch("spam", "Block suspected spam (Discord)", "Discord's own spam detection: messages it flags as spam are blocked.", automod.spam))
                (switch("flood", "Stop floods", "A member who sends too many messages in a row, or the same text again and again: the messages are deleted and the member is timed out.", automod.flood))
                div.field-row {
                    (number_input("flood_messages", "Messages", "", automod.flood_messages, 3, 30))
                    (number_input("flood_secs", "Within (seconds)", "", automod.flood_secs, 2, 60))
                    (number_input("flood_duplicates", "Same text, times in a minute", "0: not checked.", automod.flood_duplicates, 0, 20))
                    (number_input("flood_timeout", "Timeout (seconds)", "0: none. 300 = 5 minutes.", automod.flood_timeout_secs, 0, dc_core::guild::MAX_TIMEOUT_SECS))
                }

                h3 { "Anti-mention spam" }
                (switch("mentions", "Block mass mentions (Discord)", "Messages mentioning more members and roles than the limit are blocked and their author timed out.", automod.mentions))
                div.field-row {
                    (number_input("mention_limit", "Mentions allowed per message", "1 to 50.", automod.mention_limit, 1, 50))
                    (number_input("mention_timeout", "Timeout (seconds)", "0: none. 600 = 10 minutes.", automod.mention_timeout_secs, 0, dc_core::guild::MAX_TIMEOUT_SECS))
                }
                (switch("mention_raid", "Detect mention raids", "Discord also stops a wave of mentions spread over many messages and members.", automod.mention_raid))

                h3 { "Blocked words" }
                (switch("words", "Block words (Discord)", "Messages with one of these words are blocked before anyone sees them.", automod.words))
                (textarea("keywords", "Words and phrases", "One per line (or separated by commas), 1000 max. word: the exact word. word*: words starting with it. *word: ending with it. *word*: anywhere, even inside another word.", &automod.keywords.join("\n"), 5, 70_000))
                (textarea("regex", "Regular expressions", "Optional, one per line, 10 max (Rust syntax), e.g. (?i)fr[e3]{2}\\s*n[i1]tro", &automod.regex.join("\n"), 3, 2700))
                (checks("presets", "Discord's ready-made lists", "Maintained by Discord, in many languages.", &presets, &automod.presets))
                (textarea("allowed_words", "Always allowed", "Words never blocked, even if they match above. One per line, 100 max.", &automod.allowed_words.join("\n"), 2, 6200))
                (number_input("word_timeout", "Timeout (seconds)", "0: none. Applies to your words, not to Discord's lists.", automod.word_timeout_secs, 0, dc_core::guild::MAX_TIMEOUT_SECS))

                h3 { "Anti-raid" }
                (switch("raid", "Detect raids", "Many members joining at once: the bot pauses the server's invites and posts an alert.", automod.raid))
                div.field-row {
                    (number_input("raid_joins", "Members joining", "", automod.raid_joins, 3, 100))
                    (number_input("raid_secs", "Within (seconds)", "", automod.raid_secs, 5, 300))
                    (number_input("raid_pause", "Pause invites for (minutes)", "24 hours max.", automod.raid_pause_minutes, 5, 1440))
                }
                (switch("raid_dms", "Also pause DMs between members", "Raiders often DM members a scam link.", automod.raid_pause_dms))
                (switch("raid_kick", "Kick the raiders", "The members who joined during the raid, and those who still join until the end of the pause.", automod.raid_kick))

                h3 { "For every rule" }
                (channel_select("channel", "Alert channel", "Discord posts here what it blocked, the bot reports floods and raids. Keep it private to the staff.", text_channels(), &automod.alert_channel))
                (field("block_message", "Message shown to the member", "Optional, 150 characters. Shown by Discord when it blocks a message.", html! {
                    input #block_message type="text" name="block_message" value=(automod.block_message) maxlength="150";
                }))
                (role_checks("roles", "Exempt roles", "20 max. Bot admin roles are always exempt.", &risks, &automod.exempt_roles, "staff"))
                (checks("channels", "Exempt channels", "", &channel_items, &automod.exempt_channels))
            }
        }
        _ => {
            let links = &config.lock_url;
            let scopes = [
                ("all", "Every channel, except the exempt ones below"),
                ("listed", "Only the channels listed below"),
            ];
            html! {
                h2 { "Link lock" }
                (switch("enabled", "Block links", "Messages with a link are deleted. Bot admins and staff are never affected. Same as the /lockurl command.", links.enabled))
                (choice("scope", "Where", "", &scopes, &links.scope))
                (checks("listed_channels", "Watched channels", "Used when \"Only the channels listed\" is chosen.", &channel_items, &links.channels))
                (checks("channels", "Channels where links are allowed", "Used when \"Every channel\" is chosen.", &channel_items, &links.exempt_channels))
                (textarea("domains", "Allowed websites", "One domain per line, for example tenor.com. Their subdomains are allowed too.", &links.allowed_domains.join("\n"), 4, 2000))
                (checks("x_channels", "Channels where x.com is blocked anyway", "x.com and twitter.com links are removed there even if allowed above.", &channel_items, &links.x_blocked_channels))
                (role_checks("roles", "Roles allowed to post links", "", &risks, &links.exempt_roles, "staff"))
                (number_input("timeout", "Timeout of the author (seconds)", "0: none.", links.timeout_secs, 0, 3600))
                (channel_select("review_channel", "Link review channel", "Optional. The member can send the removed link to the staff, who accepts it (the bot posts it) or refuses it here.", text_channels(), &links.review_channel))
            }
        }
    }
}

/// Fills the placeholders of the welcome text the way the bot does.
fn fill_welcome(template: &str, name: &str, server: &str, count: u64) -> String {
    template
        .replace("{user}", &format!("@{name}"))
        .replace("{name}", name)
        .replace("{server}", server)
        .replace("{count}", &thousands(count))
}

/// Mock of a message of the bot, as it appears on Discord.
fn discord_message(bot: &BotView, blocks: Markup) -> Markup {
    discord_message_colored(bot, blocks, None)
}

/// Same, with the side color of the card.
fn discord_message_colored(bot: &BotView, blocks: Markup, accent: Option<u32>) -> Markup {
    discord_message_look(bot, blocks, accent, false, html! {})
}

/// Same; `plain`: the section hides the colored bar; `after`: shown under
/// the card (a thread).
fn discord_message_look(
    bot: &BotView,
    blocks: Markup,
    accent: Option<u32>,
    plain: bool,
    after: Markup,
) -> Markup {
    // The server's message style: its color on neutral cards, or no bar.
    let (style_color, hide_bar) = PREVIEW_STYLE.with(|style| {
        let style = style.borrow();
        (style.color(), style.hide_bar || plain)
    });
    let neutral = |c: u32| [0xEDEDED, 0x7AA2FF, 0x4A4A4A].contains(&c);
    let accent = match (accent, style_color) {
        (Some(c), Some(color)) if neutral(c) => Some(color),
        (None, Some(color)) => Some(color),
        (accent, _) => accent,
    };
    let name = match &bot.identity {
        Some(user) => user.username.as_str(),
        None => bot.def.name.as_str(),
    };
    html! {
        div.dmsg {
            img.avatar src=(bot_avatar(bot)) alt="" width="40" height="40";
            div.dmsg-body {
                div.dmsg-head { strong { (name) } span.dtag { "APP" } }
                // Applied by app.js: the CSP allows no inline style.
                div.dbox.nobar[hide_bar] data-accent=[accent.filter(|_| !hide_bar).map(|c| format!("#{c:06x}"))] { (blocks) }
                (after)
            }
        }
    }
}

/// A picture given by its link, in a preview: pictures from other sites
/// are not loaded by the panel (privacy and its security rules), so a
/// placeholder names the site.
fn picture(url: &str) -> Markup {
    let host = url
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or_default();
    html! { div.dthumb { "Picture from " (host) } }
}

/// The banner of a panel in the preview, or its text title.
fn look_heading(look: &dc_core::guild::Look, title: &str, base: &str, module: &str) -> Markup {
    html! {
        @if look.banner {
            img.dimg src={ (base) "/preview/banner-" (module) ".png?v=" (dc_core::crypto::sha256_hex(&format!("{look:?}{title}"))[..8]) }
                alt="Banner" width="1000" height="250" loading="lazy";
        } @else {
            p.dtitle { (title) }
        }
    }
}

thread_local! {
    /// The server's message style, for the previews being drawn.
    static PREVIEW_STYLE: std::cell::RefCell<dc_core::guild::MessageStyle> = std::cell::RefCell::default();
    /// Side color of the preview being drawn (set by `guild_preview`).
    static PREVIEW_ACCENT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    /// The section being previewed hides the colored bar.
    static PREVIEW_PLAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Shown under the card of the preview, in the message (a thread).
    static PREVIEW_AFTER: std::cell::RefCell<Option<Markup>> = const { std::cell::RefCell::new(None) };
}

/// The side color and bar of the section being previewed.
fn preview_look(look: &dc_core::guild::Look, default: u32) {
    PREVIEW_ACCENT.with(|a| a.set(Some(look.color_or(default))));
    PREVIEW_PLAIN.with(|p| p.set(look.hide_bar));
}

/// What a section posts on Discord, built from the saved settings, and the
/// button that makes the bot send it for real.
fn guild_preview(
    session: &Session,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
    module: &str,
    base: &str,
) -> Markup {
    PREVIEW_STYLE.with(|style| *style.borrow_mut() = config.style.clone());
    let guild = &context.guild;
    let me = session.user.display_name();
    let image = |file: &str, alt: &str, width: u32, height: u32| {
        html! {
            img.dimg src={ (base) "/preview/" (file) } alt=(alt) width=(width) height=(height) loading="lazy";
        }
    };
    let (blocks, extra, test_label, test_hint) = match module {
        "welcome" => {
            let welcome = &config.welcome;
            let count = guild.approximate_member_count.unwrap_or(1);
            let blocks = html! {
                p.dtext { (fill_welcome(&welcome.message, me, &guild.name, count)) }
                @if welcome.image { (image("welcome.png", "Welcome image", 1000, 360)) }
                @if welcome.thread {
                    span.dthread {
                        "🧵 " (welcome.thread_name.replace("{name}", me).replace("{server}", &guild.name))
                        span.dsmall { " · thread · members greet the newcomer here" }
                    }
                }
            };
            let public = preview_card(
                session,
                bot,
                blocks,
                html! {},
                base,
                module,
                "Send a test",
                "Sends this message to the welcome channel, as if you had just joined.",
            );
            return html! {
                (public)
                @if welcome.dm_enabled { (dm_preview(bot, config, me, &guild.name, count, base)) }
            };
        }
        "roles" => {
            let panel = &config.role_panel;
            preview_look(&panel.look, 0xEDEDED);
            let blocks = html! {
                (look_heading(&panel.look, &panel.title, base, "roles"))
                @if panel.buttons.is_empty() {
                    p.dtext.muted { "Add buttons and save to see them here." }
                }
                @for button in &panel.buttons {
                    div.dsplit {
                        p.dtext {
                            strong { (button.label) }
                            @if !button.description.is_empty() { "\n" (button.description) }
                        }
                        span.dbtn {
                            @if !button.emoji.is_empty() { (button.emoji) " " }
                            (button.label)
                        }
                    }
                }
                p.dsmall { "Click a button to take or drop the role." }
            };
            (
                blocks,
                html! {},
                "Post the panel again",
                "Deletes the role panel and posts it again at the bottom of its channel.",
            )
        }
        "todo" => {
            let todo = &config.todo;
            preview_look(&todo.look, 0xEDEDED);
            let blocks = html! {
                (look_heading(&todo.look, &todo.title, base, "todo"))
                @if !todo.text.is_empty() { p.dtext { (todo.text) } }
                div.dsplit {
                    p.dtext {
                        strong { "#1 · Module Pizza Feature On Mistly Bot" }
                        "\n"
                        span.dsmall { "Open · added by @" (me) " just now" }
                    }
                    span.dbtn.primary { "🙋 Claim" }
                }
                div.dsplit {
                    p.dtext {
                        strong { "#2 · Update the wiki" }
                        "\n"
                        span.dsmall { "Claimed by @" (me) " 5 minutes ago" }
                    }
                    span.dbtn.ok { "✅ Finish" }
                }
                @if todo.show_done {
                    p.dtext { strong { "Done recently" } }
                    p.dsmall { "✅ " s { "#0 Launcher 0.3.7" } " · @" (me) " 1 hour ago" }
                }
                span.dbtn { "➕ Add a task" }
            };
            (
                blocks,
                html! {},
                "Post the panel again",
                "Deletes the task panel and posts it again at the bottom of its channel.",
            )
        }
        "reminders" => {
            let reminders = &config.reminders;
            let french = reminders.channel_fr.is_some() || reminders.channel_en.is_none();
            let blocks = html! {
                (image(if french { "reminder-fr.png" } else { "reminder-en.png" }, "Banner", 1000, 232))
                (tips(french, base))
            };
            let extra = html! {
                @if reminders.channel_fr.is_some() && reminders.channel_en.is_some() {
                    p.hint { "The English channel gets the same message in English." }
                }
            };
            (
                blocks,
                extra,
                "Send now",
                "Posts the reminder in its channels right away.",
            )
        }
        "releases" => {
            let releases = &config.releases;
            let name = releases
                .repo
                .rsplit('/')
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or("Project");
            let role = releases
                .role
                .as_deref()
                .and_then(|id| context.roles.iter().find(|r| r.id == id));
            preview_look(&releases.look, 0x6F9CFF);
            let version = dc_core::crypto::sha256_hex(&format!(
                "release-2{}{}",
                releases.look.color, releases.repo
            ));
            let owner = releases
                .repo
                .split_once('/')
                .map_or("octocat", |(owner, _)| owner);
            let blocks = html! {
                @if let Some(role) = role { p.dtext { span.dmention { "@" (role.name) } } }
                img.dimg src={ (base) "/preview/banner-releases.png?v=" (&version[..8]) }
                    alt="Banner" width="1000" height="306" loading="lazy";
                p.dtitle.small { "What's Changed" }
                p.dtext {
                    "• Faster start and a smaller download by " span.dlink { "@" (owner) } " in " span.dlink { "#15" } "\n"
                    "• A new settings page by " span.dlink { "@" (owner) } " in " span.dlink { "#16" }
                }
                div.dsep {}
                p.dtext {
                    strong { "Files" } "\n"
                    "🪟 " span.dlink { (name) "-Setup-1.2.0.exe" } " · 9.0\u{a0}MB\n"
                    "🐧 " span.dlink { (name) "-1.2.0.AppImage" } " · 10.0\u{a0}MB"
                }
                div.dbtns {
                    @if !releases.download_url.is_empty() { span.dbtn { "Download ↗" } }
                    span.dbtn { "Release notes ↗" }
                    span.dbtn { "Changelog ↗" }
                }
            };
            (
                blocks,
                html! {
                    p.hint {
                        "The banner shows the project's picture (its GitHub owner), the version, its title and day, "
                        "and what changed since the previous version. The notes are made readable on Discord "
                        "(short links, no HTML) and each file has a direct link."
                    }
                },
                "Send the latest",
                "Posts the latest release of each repository in its channel (without mentioning the roles).",
            )
        }
        "github" => {
            let repo = config
                .github
                .repos
                .first()
                .map_or("owner/name", String::as_str);
            let feed = &config.github;
            let accent = dc_core::guild::color_value(&feed.color).unwrap_or(0x6F9CFF);
            PREVIEW_ACCENT.with(|a| a.set(Some(accent)));
            PREVIEW_PLAIN.with(|p| p.set(feed.hide_bar));
            let blocks = html! {
                p.dsmall { (repo) " · just now" }
                p.dtext { strong { "octocat" } " pushed " strong { "2" } " commits to " code { "main" } }
                p.dtext { code { "2222222" } " Fix the launcher update\n" code { "1111111" } " Add a setting" }
                @if feed.stats {
                    p.dsmall { "🟩🟩🟩🟩🟥 " strong { "+128" } " " strong { "−37" } " · 6 files changed" }
                }
                span.dbtn { "View on GitHub ↗" }
            };
            if feed.threads {
                let thread = html! {
                    div.dthread-card {
                        div.dthread-head {
                            span { "🧵 Fix the launcher update" }
                            span.dthread-count { "2 Messages ›" }
                        }
                        span.dsmall {
                            "A thread with each commit's full message"
                            @if feed.stats { ", its lines and files" }
                        }
                    }
                };
                PREVIEW_AFTER.with(|after| *after.borrow_mut() = Some(thread));
            }
            (
                blocks,
                html! {},
                "Send a sample",
                "Posts the latest commit of the first repository as a sample, with its thread when it is on.",
            )
        }
        "games"
            if config
                .games
                .servers
                .iter()
                .any(|s| s.kind == dc_core::guild::GameKind::Rust) =>
        {
            let blocks = html! {
                p.dtitle.small { "🗺️ " (config.games.servers.iter().find(|s| s.kind == dc_core::guild::GameKind::Rust).map_or("Rust server", |s| s.name.as_str())) }
                p.dtext { "Size " strong { "4,250" } " · Seed " strong { "1337" } }
                div.dthumb { "Map picture (RustMaps)" }
                span.dbtn { "Open the map on RustMaps ↗" }
            };
            let extra = html! {
                p.hint {
                    "This is /map. The size and seed come from the server, or from the Map field. "
                    "Without a RustMaps key the picture is replaced by the button only."
                }
            };
            (
                blocks,
                extra,
                "Post the panel",
                "Checks right away and posts the server panels in their channels (the previous ones are deleted).",
            )
        }
        "status" | "games" => {
            let blocks = html! {
                p.dtext {
                    @if module == "status" {
                        "A picture with each website (green: up, amber: slow, red: down) and its last checks, then the latest version, downloads, players and stars."
                    } @else {
                        "One message per server with a channel: a picture with its icon, name, address, state, players, version or map and ping, then the players online."
                    }
                }
                span.dbtn { "Refresh" }
            };
            (
                blocks,
                html! {},
                "Post the panel",
                "Checks right away and posts the panel in its channel (the previous one is deleted).",
            )
        }
        "twitch" => {
            let twitch = &config.twitch;
            let login = twitch.logins.first().map_or("streamer", String::as_str);
            let role = twitch
                .role
                .as_deref()
                .and_then(|id| context.roles.iter().find(|r| r.id == id));
            let blocks = html! {
                @if let Some(role) = role { p.dtext { span.dmention { "@" (role.name) } } }
                p.dtitle.small { "🔴 " (login) " is live on Twitch!" }
                p.dtext { "Title of the stream" }
                p.dsmall { "Game of the stream" }
                div.dthumb { "Stream picture" }
                span.dbtn { "Watch the stream ↗" }
            };
            (
                blocks,
                html! {},
                "Send a test",
                "Sends a sample alert to the alert channel.",
            )
        }
        "rules" | "verification" => {
            let rules = &config.rules;
            let own = module == "verification" && !rules.verify_under_rules();
            let look = if own { &rules.verify_look } else { &rules.look };
            preview_look(look, 0xEDEDED);
            let blocks = if own {
                html! {
                    (look_heading(&rules.verify_look, &rules.verify_title, base, "verification"))
                    p.dtext { (rules.verify_text) }
                    span.dbtn.ok { "✅ Verify" }
                }
            } else {
                html! {
                    (look_heading(&rules.look, &rules.title, base, "rules"))
                    p.dtext { (rules.text) }
                    @if rules.verify_under_rules() {
                        div.dsplit {
                            p.dtext { strong { "Accept the rules" } " to get access to the server." }
                            span.dbtn.ok { "Verify" }
                        }
                    }
                }
            };
            let extra = html! {
                @if rules.verification == "captcha"
                    || (matches!(rules.verification.as_str(), "activity" | "web") && rules.captcha_style == "text") {
                    p.hint { "After clicking Verify, members type the code of an image like this one:" }
                    img.captcha src={ (base) "/preview/captcha.png" } alt="Sample captcha" width="460" height="170" loading="lazy";
                }
            };
            let (label, hint) = if own {
                (
                    "Post the message again",
                    "Deletes the verification message and posts it again at the bottom of its channel.",
                )
            } else {
                (
                    "Post the panel again",
                    "Deletes the rules panel and posts it again at the bottom of its channel.",
                )
            };
            let module = if own { "verification" } else { "rules" };
            return preview_card(session, bot, blocks, extra, base, module, label, hint);
        }
        "tickets" => {
            let tickets = &config.tickets;
            let color = tickets.look.color_or(0xEDEDED);
            let accent = Some(format!("#{color:06x}"));
            let blocks = html! {
                @if !tickets.panel_image.is_empty() {
                    div.dbox data-accent=[accent.clone()] { (picture(&tickets.panel_image)) }
                }
                div.dbox data-accent=[accent.clone()] {
                    (look_heading(&tickets.look, &tickets.title, base, "tickets"))
                    p.dtext data-live="text" { (tickets.text) }
                }
                div.dbox data-accent=[accent] {
                    @if tickets.topics.is_empty() {
                        div.dline {
                            div { p.dtext { strong { "Need assistance?" } } p.dsmall { "A private channel with the staff opens for you." } }
                            span.dbtn.ok { "Open a ticket" }
                        }
                    } @else {
                        p.dtext { strong { "Need assistance?" } }
                        p.dsmall { "Pick a topic: a private channel with the staff opens for you." }
                        span.dselect { "Choose a topic to open a ticket" }
                    }
                }
            };
            let topic = tickets.topics.first().map_or("New ticket", String::as_str);
            let (emoji, english, _, priority_color) =
                dc_core::guild::TICKET_PRIORITIES[dc_core::guild::DEFAULT_PRIORITY];
            let intro_color = if tickets.priority {
                priority_color
            } else {
                tickets.look.color_or(0xEDEDED)
            };
            let greeting = if tickets.greeting.trim().is_empty() {
                "Hello {user}! Describe your request here; the staff will answer as soon as possible."
            } else {
                tickets.greeting.as_str()
            };
            let mut extra = html! {
                p.hint { "When a member opens a ticket, its first message:" }
                (discord_message_colored(bot, html! {
                    @if tickets.intro_banner {
                        img.dimg src={ (base) "/preview/ticket-intro.png?v=" (dc_core::crypto::sha256_hex(&format!("{}{}{:?}", tickets.priority, topic, tickets.look))[..8]) }
                            alt="Ticket banner" width="1000" height="250" loading="lazy";
                    } @else {
                        @if !tickets.image.is_empty() { (picture(&tickets.image)) }
                        p.dsmall { "TICKET #0001" }
                        p.dtitle { (topic) }
                    }
                    p.dtext { (greeting.replace("{user}", &format!("@{me}"))) }
                    div.dsep {}
                    p.dtext { strong { "⏳ Waiting for a staff member" } }
                    p.dsmall {
                        @if tickets.priority { (emoji) " " (english) " · " }
                        "🕒 opened just now"
                    }
                    div.dbtns { span.dbtn.danger { "🔒 Close" } span.dbtn.ok { "🙋 Claim" } }
                    @if tickets.priority { span.dselect { (emoji) " " (english) } }
                }, Some(intro_color)))
            };
            if let Some(redirect) = tickets.redirects.first() {
                let topic = tickets
                    .topics
                    .iter()
                    .find(|t| t.to_lowercase().contains(&redirect.topic.to_lowercase()))
                    .unwrap_or(&redirect.topic);
                let text = if redirect.text.trim().is_empty() {
                    format!(
                        "For this topic, please use this page: {}\nIf you need a team member, click “Human assistance”.",
                        redirect.url
                    )
                } else {
                    redirect.text.replace("{url}", &redirect.url)
                };
                extra = html! {
                    (extra)
                    p.hint { "When a member picks “" (topic) "”, they first get this, visible only to them:" }
                    (discord_message_colored(bot, html! {
                        p.dtitle.small { (topic) }
                        p.dtext { (text) }
                        div.dbtns { span.dbtn { "Open the page ↗" } span.dbtn { "Human assistance" } }
                        p.dsmall { "Only you can see this" }
                    }, Some(tickets.look.color_or(0x7AA2FF))))
                };
            }
            (
                blocks,
                extra,
                "Post the panel again",
                "Deletes the ticket panel and posts it again at the bottom of its channel.",
            )
        }
        "resources" => {
            let resources = &config.resources;
            preview_look(&resources.look, 0xEDEDED);
            let blocks = html! {
                @if resources.look.banner {
                    (look_heading(&resources.look, &resources.title, base, "resources"))
                } @else {
                    @if !resources.image.is_empty() { (picture(&resources.image)) }
                    p.dtitle data-live="title" { (resources.title) }
                }
                @if !resources.text.is_empty() { p.dtext data-live="text" { (resources.text) } }
                @for (name, links) in resources.sections() {
                    div.dsep {}
                    @if !name.is_empty() { p.dtitle.small { (name) } }
                    @for link in links.iter().filter(|l| !l.description.is_empty()) {
                        div.dline {
                            div { p.dtext { strong { (link.label) } } p.dsmall { (link.description) } }
                            span.dbtn { (if link.button.is_empty() { "Open" } else { &link.button }) " ↗" }
                        }
                    }
                    @let buttons: Vec<_> = links.iter().filter(|l| l.description.is_empty()).collect();
                    @if !buttons.is_empty() {
                        div.dbtns { @for link in buttons { span.dbtn { (link.label) " ↗" } } }
                    }
                }
                @if resources.links.is_empty() {
                    p.dsmall { "Add links below: they show here, grouped by section." }
                }
                @if !resources.footer.is_empty() {
                    div.dsep {}
                    p.dsmall { (resources.footer) }
                }
            };
            (
                blocks,
                html! {},
                "Post the message again",
                "Deletes the resources message and posts it again at the bottom of its channel.",
            )
        }
        "forum" => {
            let forum = &config.forum;
            let vars = serde_json::json!({ "{user}": format!("@{me}"), "{title}": "My launcher crashes on start", "{server}": guild.name });
            let fill = |text: &str| {
                text.replace("{user}", &format!("@{me}"))
                    .replace("{title}", "My launcher crashes on start")
                    .replace("{server}", &guild.name)
            };
            PREVIEW_ACCENT.with(|a| a.set(Some(0x7AA2FF)));
            let blocks = html! {
                p.dtext data-live="text" data-live-vars=(vars.to_string()) { (fill(&forum.message)) }
                div.dbtns data-live-buttons="link_label,link_url" hidden[forum.buttons.is_empty()] {
                    @for button in &forum.buttons { span.dbtn { (button.label) " ↗" } }
                }
            };
            let post = html! {
                div.dpost {
                    p.dsmall { "New post in the forum" }
                    p.dtitle.small { "My launcher crashes on start" }
                    p.dtext { "by @" (me) " · the bot answers just below, in the post" }
                }
            };
            return html! {
                section.card.form {
                    h2 { "Preview" }
                    p.muted { "A new post, then the bot's answer inside it. The answer follows what you type." }
                    (post)
                    (discord_message_colored(bot, blocks, Some(0x7AA2FF)))
                }
            };
        }
        "links" => {
            let blocks = html! {
                p.dtitle.small { "Links are not allowed here" }
                p.dtext { span.dmention { "@" (me) } ", your message was removed because it contained a link." }
            };
            let hint = if config.lock_url.review_channel.is_some() {
                "With a review channel, the member gets a private message instead, with a button to send the link to the staff."
            } else {
                "Posted in the channel, then deleted after a few seconds. The removal is written in the log channel."
            };
            (blocks, html! {}, "", hint)
        }
        "security" => {
            let blocks = html! {
                p.dtitle.small { "Scam message removed" }
                p.dtext { strong { "Author:" } " @scammer\n" strong { "Channel:" } " #general\n" strong { "Action:" } " banned" }
                p.dtext { "> Hi, I'm new to crypto, join my insider group, text me…" }
            };
            (
                blocks,
                html! {},
                "",
                "A sample of what the staff sees in the log channel when a scam is caught. Members only see the message disappear.",
            )
        }
        "automod" => {
            let blocks = html! {
                p.dtitle.small { "Message blocked by AutoMod" }
                p.dtext { "Discord blocks the message before anyone sees it, and the author is told why. The staff gets an alert in the alert channel." }
            };
            (
                blocks,
                html! {},
                "",
                "AutoMod rules run on Discord's side: they also work while the bot restarts.",
            )
        }
        "assistant" => {
            let blocks = html! {
                p.dtext { span.dmention { "@" (me) } " How do I install the launcher?" }
                p.dtext { "Download it from the website, open the file and follow the steps; it updates itself afterwards." }
            };
            (
                blocks,
                html! {},
                "",
                "A sample: members mention the bot with a question and get a short answer (1 to 3 sentences) in their language, based on what the assistant knows.",
            )
        }
        "levels" => {
            let level = config.xp.rewards.first().map_or(5, |reward| reward.level);
            let blocks = html! {
                p.dtitle.small { "Level up!" }
                p.dtext { "@" (me) " reached " strong { "level " (level) } "." }
            };
            let extra = html! {
                p.hint { "The card shown by the /rank command (sample numbers):" }
                (image("rank.png", "Rank card", 1000, 300))
            };
            (
                blocks,
                extra,
                "Send a test",
                "Sends a sample level-up to the announcement channel.",
            )
        }
        "logs" => {
            let blocks = html! {
                p.dtitle.small { "Message deleted" }
                p.dtext { strong { "Author:" } " @" (me) "\n" strong { "Channel:" } " #general\n> hello everyone" }
            };
            (
                blocks,
                html! {},
                "Send a test",
                "Sends a sample entry to the log channel.",
            )
        }
        "style" => {
            let blocks = html! {
                p.dtitle.small { "Settings saved" }
                p.dtext { "An answer of the bot, with this style." }
            };
            let extra = html! {
                p.hint { "Errors and warnings keep their color:" }
                (discord_message_colored(bot, html! {
                    p.dtitle.small { "Something went wrong" }
                    p.dtext { "The bot is missing a permission." }
                }, Some(0xFF5C5C)))
            };
            return preview_card(session, bot, blocks, extra, base, module, "", "");
        }
        _ => return html! {},
    };
    preview_card(
        session, bot, blocks, extra, base, module, test_label, test_hint,
    )
}

/// The anti-scam tips of the welcome DM and the reminders.
fn tips(french: bool, base: &str) -> Markup {
    let (scam_title, scam_text) = dc_core::tips::scam(french);
    let (dm_title, dm_text) = dc_core::tips::dms(french);
    html! {
        p.dtext { strong { (scam_title) } "\n" (scam_text) }
        p.dtext { strong { (dm_title) } "\n" (dm_text) }
        img.dimg src={ (base) "/preview/close-dms.png" } alt="Where to turn off DMs" loading="lazy";
    }
}

/// The private message sent to new members.
fn dm_preview(
    bot: &BotView,
    config: &GuildConfig,
    me: &str,
    server: &str,
    count: u64,
    base: &str,
) -> Markup {
    let welcome = &config.welcome;
    let english = !welcome.dm_text_en.is_empty();
    let version = |french: bool| {
        let text = if french || !english {
            &welcome.dm_text
        } else {
            &welcome.dm_text_en
        };
        let banner = if french && english {
            "dm-banner-fr.png"
        } else {
            "dm-banner-en.png"
        };
        html! {
            img.dimg src={ (base) "/preview/" (banner) } alt="Banner" width="1000" height="232" loading="lazy";
            p.dtext { (fill_welcome(text, me, server, count)) }
            @if welcome.dm_safety { (tips(french || !english, base)) }
            @if !welcome.dm_links.is_empty() || english {
                div.dbtns {
                    @for link in &welcome.dm_links { span.dbtn { (link.label) " ↗" } }
                    @if english {
                        span.dbtn { @if french { "🇬🇧 English" } @else { "🇫🇷 Français" } }
                    }
                }
            }
        }
    };
    html! {
        section.card.form {
            h2 { "Private message preview" }
            p.muted {
                "Sent to each new member who accepts private messages."
                @if english { " The language button switches between the two versions." }
            }
            (discord_message(bot, version(true)))
            @if english {
                p.hint { "English version:" }
                (discord_message(bot, version(false)))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn preview_card(
    session: &Session,
    bot: &BotView,
    blocks: Markup,
    extra: Markup,
    base: &str,
    module: &str,
    test_label: &str,
    test_hint: &str,
) -> Markup {
    let config_accent = PREVIEW_ACCENT.with(|accent| accent.take());
    let plain = PREVIEW_PLAIN.with(|plain| plain.take());
    let after = PREVIEW_AFTER.with(|after| after.take()).unwrap_or_default();
    html! {
        section.card.form {
            h2 { "Preview" }
            p.muted { "What members see on Discord with these settings. Discord also renders formatting such as **bold**." }
            (discord_message_look(bot, blocks, config_accent, plain, after))
            (extra)
            @if !test_label.is_empty() {
                form.test-row method="post" action={ (base) "/" (module) "/test" } {
                    (csrf_field(session))
                    p.hint { (test_hint) " Save your changes first." }
                    button.btn type="submit" { (test_label) }
                }
            } @else if !test_hint.is_empty() {
                p.hint { (test_hint) }
            }
        }
    }
}

fn danger_zone(session: &Session, base: &str) -> Markup {
    html! {
        form.card.form.danger-zone method="post" action={ (base) "/reset" } {
            (csrf_field(session))
            h2 { "Reset every setting" }
            p.muted {
                "Puts every section of this server back to its defaults. The bot takes its "
                "panels down. This cannot be undone: export the settings first (Backup)."
            }
            label.check {
                input type="checkbox" name="xp" value="on";
                span { "Also erase the XP and levels of every member" }
            }
            label.check {
                input type="checkbox" name="confirm" value="on" required;
                span { "I understand that this cannot be undone" }
            }
            div.form-actions {
                button.btn.danger type="submit" { "Reset everything" }
            }
        }
        form.card.form.danger-zone method="post" action={ (base) "/leave" } {
            (csrf_field(session))
            h2 { "Remove the bot from this server" }
            p.muted {
                "The bot leaves the server right away: its commands, panels and logs stop "
                "there. Its settings for this server are kept, so inviting it again brings "
                "everything back."
            }
            label.check {
                input type="checkbox" name="confirm" value="on" required;
                span { "Yes, remove the bot from this server" }
            }
            div.form-actions {
                button.btn.danger type="submit" { "Remove the bot" }
            }
        }
    }
}

fn backup(session: &Session, base: &str, guild: &str) -> Markup {
    html! {
        section.card.form {
            h2 { "Export the settings" }
            p.muted {
                "Downloads every setting of " strong { (guild) } " as a JSON file: keep it as a "
                "backup, or import it on another server or another bot."
            }
            div.form-actions {
                a.btn.primary href={ (base) "/export" } download { (icon(ICON_DOWNLOAD)) "Download the settings" }
            }
        }
        form.card.form method="post" action={ (base) "/import" } enctype="multipart/form-data" {
            (csrf_field(session))
            h2 { "Import settings" }
            p.muted {
                "Only the sections in the file are replaced (a file with just "
                code { "twitch" } " only changes Twitch); the others stay as they are. "
                "Channel and role ids must exist on this server. The former Misty bot's "
                code { "data/state.json" } " works too. You will see every change before it is saved."
            }
            (field("file", "Settings file", "A file downloaded above, 512 KB at most.", html! {
                input #file type="file" name="file" accept=".json,application/json";
            }))
            (textarea("json", "Or paste the settings", "", "", 6, 500_000))
            div.form-actions {
                button.btn.primary type="submit" { "Review the import" }
            }
        }
        section.card.form {
            h2 { "Presets" }
            p.muted {
                "Ready-made settings to start quickly. A preset turns features on and fills texts; "
                "it keeps your channels and roles, and you will see every change before it is saved."
            }
            div.preset-grid {
                @for preset in crate::presets::PRESETS {
                    form.preset-card method="post" action={ (base) "/preset" } {
                        (csrf_field(session))
                        input type="hidden" name="preset" value=(preset.id);
                        div.preset-head {
                            span.preset-emoji aria-hidden="true" { (preset.emoji) }
                            strong { (preset.name) }
                        }
                        p.preset-desc { (preset.description) }
                        p.preset-then { "Then: " (preset.then) }
                        button.btn type="submit" { "Preview this preset" }
                    }
                }
            }
        }
    }
}

/// Is a section in use? `None` for sections without an on/off state.
fn section_on(config: &GuildConfig, id: &str) -> Option<bool> {
    Some(match id {
        "welcome" => {
            let w = &config.welcome;
            w.enabled || w.dm_enabled || !w.ping_channels.is_empty()
        }
        "rules" => config.rules.enabled,
        "verification" => config.rules.verifying(),
        "tickets" => config.tickets.enabled,
        "levels" => config.xp.enabled,
        "logs" => config.logs.enabled,
        "links" => config.lock_url.enabled,
        "automod" => config.automod.any(),
        "security" => {
            let a = &config.anti_scam;
            a.invites || a.insider || a.images || a.new_member_ca == Some(true)
        }
        "roles" => config.role_panel.enabled,
        "assistant" => config.assistant.enabled,
        "twitch" => config.twitch.enabled,
        "reminders" => config.reminders.enabled,
        "releases" => config.releases.enabled,
        "github" => config.github.enabled,
        "status" => config.status.enabled,
        "games" => config.games.enabled && !config.games.servers.is_empty(),
        "todo" => config.todo.enabled,
        "forum" => config.forum.enabled,
        "resources" => config.resources.enabled,
        _ => return None,
    })
}

/// Sections of the sidebar, by group.
const NAV_GROUPS: &[(&str, &[&str])] = &[
    ("Server", &["admins", "style", "logs", BACKUP]),
    (
        "Members",
        &["welcome", "rules", "verification", "roles", "levels"],
    ),
    ("Protection", &["links", "security", "automod", "reminders"]),
    (
        "Community",
        &["tickets", "resources", "forum", "todo", "assistant"],
    ),
    (
        "Integrations",
        &["twitch", "releases", "github", "status", "games"],
    ),
];

fn section_icon(id: &str) -> &'static str {
    match id {
        "admins" => r#"<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>"#,
        "style" => {
            r#"<path d="M12 3a9 9 0 1 0 0 18c1.1 0 2-.9 2-2 0-.5-.2-1-.5-1.3-.3-.4-.5-.8-.5-1.3 0-1.1.9-2 2-2h2.4A4.6 4.6 0 0 0 21 9.8C21 6 17 3 12 3z"/><circle cx="7.5" cy="11" r="1"/><circle cx="10" cy="7" r="1"/><circle cx="15" cy="7" r="1"/>"#
        }
        "logs" => r#"<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>"#,
        "welcome" => {
            r#"<circle cx="9" cy="8" r="4"/><path d="M2 21c0-4 3-7 7-7s7 3 7 7M19 8v6M16 11h6"/>"#
        }
        "rules" => r#"<path d="M6 3h9l4 4v14H6z"/><path d="M9 12h7M9 16h7M9 8h3"/>"#,
        "verification" => r#"<circle cx="12" cy="12" r="9"/><path d="M8 12.5l3 3 5-6"/>"#,
        "roles" => r#"<path d="M3 12V3h9l9 9-9 9z"/><circle cx="7.5" cy="7.5" r="1.5"/>"#,
        "levels" => r#"<path d="M5 20v-7M12 20V5M19 20v-10"/>"#,
        "links" => {
            r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#
        }
        "security" => r#"<path d="M12 3l9.5 17h-19z"/><path d="M12 10v4.5M12 17.5h.01"/>"#,
        "automod" => {
            r#"<path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/><path d="M9 12l2 2 4-4"/>"#
        }
        "reminders" => r#"<path d="M6 16v-5a6 6 0 0 1 12 0v5l2 2H4z"/><path d="M10 21h4"/>"#,
        "tickets" => r#"<path d="M4 5h16v11H9l-5 4z"/>"#,
        "assistant" => {
            r#"<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 15l.7 1.8 1.8.7-1.8.7L19 20l-.7-1.8-1.8-.7 1.8-.7z"/>"#
        }
        "twitch" => {
            r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#
        }
        "backup" => r#"<path d="M12 3v12M7 10l5 5 5-5M5 20h14"/>"#,
        "releases" => r#"<path d="M12 3l2.5 5.5L20 9l-4 4 1 6-5-3-5 3 1-6-4-4 5.5-.5z"/>"#,
        "github" => {
            r#"<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="8" r="2.5"/><path d="M6 8.5v7M18 10.5c0 4-6 3-11 6"/>"#
        }
        "status" => r#"<path d="M3 12h4l3-7 4 14 3-7h4"/>"#,
        "forum" => r#"<path d="M4 5h16v11H9l-5 4zM8 9h8M8 12h5"/>"#,
        "resources" => {
            r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#
        }
        "todo" => {
            r#"<path d="M4 6l1.5 1.5L8 5M4 12l1.5 1.5L8 11M4 18l1.5 1.5L8 17M11 6h9M11 12h9M11 18h9"/>"#
        }
        "games" => {
            r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 9h3v3H8zM13 9h3v3h-3zM10 13h4v4h-4z"/>"#
        }
        _ => r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#,
    }
}

fn section_label(id: &str) -> &'static str {
    match id {
        HOME => "Overview",
        BACKUP => "Backup",
        DANGER => "Danger zone",
        _ => MODULES
            .iter()
            .find(|(module, _)| *module == id)
            .map_or("", |(_, label)| label),
    }
}

/// The sections of a server, grouped, with a dot for the ones in use.
fn side_nav(base: &str, bot: &BotView, config: &GuildConfig, module: &str) -> Markup {
    let link = |id: &str| {
        let active = id == module;
        html! {
            a.side-link.active[active].danger[id == DANGER] href={ (base) "/" (id) }
                aria-current=[active.then_some("page")] {
                svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor"
                    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
                    (PreEscaped(section_icon(id)))
                }
                span.side-label { (section_label(id)) }
                @if let Some(on) = section_on(config, id) {
                    span.state-dot.on[on] title=(if on { "On" } else { "Off" }) {}
                }
            }
        }
    };
    let home = module == HOME;
    html! {
        nav.side-nav aria-label="Server settings" {
            a.side-link.active[home] href=(base) aria-current=[home.then_some("page")] {
                (line_icon(ICON_HOME, 16))
                span.side-label { "Overview" }
            }
            @for (group, ids) in NAV_GROUPS {
                p.side-group { (group) }
                @for id in ids.iter().filter(|id| module_shown(bot, id)) { (link(id)) }
            }
            div.side-sep {}
            (link(DANGER))
        }
    }
}

/// Is this section available for this bot (command packs)?
fn module_shown(bot: &BotView, id: &str) -> bool {
    crate::guilds::module_pack(id).is_none_or(|pack| bot.def.packs.iter().any(|p| p == pack))
}

/// Title, icon, one-line summary and state of a section, above its form.
fn module_head(config: &GuildConfig, module: &str) -> Markup {
    let icon_paths = if module == HOME {
        ICON_HOME
    } else {
        section_icon(module)
    };
    html! {
        header.module-head {
            span.module-icon.danger[module == DANGER] {
                svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor"
                    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
                    (PreEscaped(icon_paths))
                }
            }
            div.module-title {
                div.module-title-row {
                    h2.module-name { (section_label(module)) }
                    @if let Some(on) = section_on(config, module) {
                        span.chip.on[on] { (if on { "On" } else { "Off" }) }
                    }
                }
                p { (section_description(module)) }
            }
        }
    }
}

/// An "On" / "Off" chip.
fn state_chip(on: bool) -> Markup {
    html! { span.chip.on[on] { (if on { "On" } else { "Off" }) } }
}

/// What a section is for, in one line (sidebar search, overview cards).
fn section_description(id: &str) -> &'static str {
    match id {
        HOME => "Everything the bot does on this server, at a glance.",
        "admins" => "Who can use the moderation and settings commands.",
        "style" => "One color and look for every message of the bot.",
        "logs" => "Joins, leaves, edits, deletions and moderation, in one channel.",
        BACKUP => "Export, import and ready-made presets of these settings.",
        "welcome" => "A message, a card, roles and a DM for every newcomer.",
        "rules" => "Your rules in a message the bot keeps up to date.",
        "verification" => "New members prove they are human before they get access.",
        "roles" => "Buttons members click to take or drop roles.",
        "levels" => "XP for chatting, level-up messages and role rewards.",
        "links" => "Links blocked in chat, with a review queue for the staff.",
        "security" => "Scam links, fake giveaways and hacked accounts, caught.",
        "automod" => "Discord's own filters: spam, mentions, words, raids.",
        "reminders" => "Safety tips posted regularly in your channels.",
        "tickets" => "Private support channels, opened with one click.",
        "resources" => "A tidy message with all your important links.",
        "forum" => "An automatic answer under each new forum post.",
        "todo" => "A shared task list for the staff.",
        "assistant" => "An AI that answers questions about your project.",
        "twitch" => "An announcement when your streamers go live.",
        "releases" => "An announcement for each new GitHub release.",
        "github" => "Commits, issues and pull requests, posted live with their lines and a thread.",
        "status" => "Uptime of your websites and services, always fresh.",
        "games" => "Live player counts of your Minecraft and Rust servers.",
        DANGER => "Reset every setting of this server, or make the bot leave.",
        _ => "",
    }
}

/// Extra words that find a section in the search.
fn section_keywords(id: &str) -> &'static str {
    match id {
        "admins" => "staff moderators owners permissions access manage",
        "style" => "color colour embed bar side look theme appearance",
        "logs" => "audit journal history record deleted edited join leave",
        BACKUP => "export import file json preset template copy restore",
        "welcome" => {
            "join greet newcomer arrival card image thread dm private message roles mention"
        }
        "rules" => "regles reglement charter tos",
        "verification" => "captcha verify raid human bot check activity slide",
        "roles" => "self roles buttons reaction pick",
        "levels" => "xp rank leaderboard experience reward level up",
        "links" => "url invite block filter allowed domains review",
        "security" => "anti scam phishing nitro steam giveaway hacked wallet crypto",
        "automod" => "spam mention words filter raid flood caps",
        "reminders" => "safety tips scam warning messages",
        "tickets" => "support help desk staff ticket priority topic transcript",
        "resources" => "links download website docs useful",
        "forum" => "post thread auto reply bugs suggestions",
        "todo" => "tasks staff list kanban",
        "assistant" => "ai gemini chatbot faq questions answers",
        "twitch" => "stream live streamer notification",
        "releases" => "github release version update changelog download",
        "github" => {
            "commits issues pull requests repository feed lines additions deletions thread messages"
        }
        "status" => "uptime monitoring website online offline players",
        "games" => "minecraft rust server players map query",
        DANGER => "reset leave delete erase",
        _ => "",
    }
}

/// The search of a server page (Ctrl K): every section, part and page.
fn palette(base: &str, bot: &BotView, config: &GuildConfig, module: &str) -> Markup {
    let icon_tile = |paths: &'static str| {
        html! {
            span.module-icon {
                svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor"
                    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
                    (PreEscaped(paths))
                }
            }
        }
    };
    let bot_base = format!("/bots/{}", bot.def.slug);
    let pages: [(&str, String, &str, &'static str); 6] = [
        (
            "Bot overview",
            bot_base.clone(),
            "Power, invite link, resources",
            ICON_BOT,
        ),
        (
            "Servers",
            format!("{bot_base}/servers"),
            "Every server of the bot",
            ICON_SERVERS,
        ),
        (
            "Commands",
            format!("{bot_base}/commands"),
            "Turn slash commands on or off",
            ICON_SLASH,
        ),
        (
            "Logs",
            format!("{bot_base}/logs"),
            "Console of the bot and panel activity",
            ICON_TERMINAL,
        ),
        (
            "Bot settings",
            format!("{bot_base}/settings"),
            "Name, picture, status, card background",
            ICON_GEAR,
        ),
        (
            "All bots",
            "/dashboard".to_owned(),
            "Back to the dashboard",
            ICON_GRID,
        ),
    ];
    html! {
        dialog.palette aria-label="Search settings" {
            div.palette-box {
                div.palette-input {
                    (line_icon(ICON_SEARCH, 18))
                    input type="search" data-palette-input autocomplete="off" spellcheck="false"
                        placeholder="Search a setting, a section or a page…" aria-label="Search";
                    kbd { "Esc" }
                }
                div.palette-list role="listbox" aria-label="Results" {
                    p.palette-group { "This server" }
                    a.palette-item href=(base) data-swap role="option" data-keywords="home overview start summary" {
                        (icon_tile(ICON_HOME))
                        span.palette-text { strong { "Overview" } span { (section_description(HOME)) } }
                    }
                    @for (group, ids) in NAV_GROUPS {
                        p.palette-group { (group) }
                        @for id in ids.iter().filter(|id| module_shown(bot, id)) {
                            a.palette-item href={ (base) "/" (id) } data-swap role="option"
                                data-keywords=(section_keywords(id)) {
                                (icon_tile(section_icon(id)))
                                span.palette-text {
                                    strong { (section_label(id)) }
                                    span { (section_description(id)) }
                                }
                                @if let Some(on) = section_on(config, id) { (state_chip(on)) }
                            }
                            @for (part, title) in module_parts(id) {
                                // A part of this page opens in place; of another, with its page.
                                a.palette-item href={ (base) "/" (id) "#part-" (part) } role="option"
                                    data-part-link=[(*id == module).then_some(*part)] {
                                    (icon_tile(section_icon(id)))
                                    span.palette-text {
                                        strong { (title) }
                                        span { (section_label(id)) " › " (title) }
                                    }
                                }
                            }
                        }
                    }
                    p.palette-group { "Danger zone" }
                    a.palette-item href={ (base) "/" (DANGER) } data-swap role="option" data-keywords=(section_keywords(DANGER)) {
                        (icon_tile(section_icon(DANGER)))
                        span.palette-text { strong { "Danger zone" } span { (section_description(DANGER)) } }
                    }
                    p.palette-group { "Bot" }
                    @for (label, href, text, paths) in &pages {
                        a.palette-item href=(href) data-swap role="option" {
                            (icon_tile(paths))
                            span.palette-text { strong { (label) } span { (text) } }
                        }
                    }
                }
                p.palette-empty hidden { "Nothing matches. Try another word." }
                div.palette-foot {
                    span { kbd { "↑" } kbd { "↓" } " move" }
                    span { kbd { "Enter" } " open" }
                    span { kbd { "Esc" } " close" }
                }
            }
        }
    }
}

/// Short suggestions for the overview: what is worth turning on first.
fn next_steps(config: &GuildConfig) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut steps = Vec::new();
    if config.admins.users.is_empty() && config.admins.roles.is_empty() {
        steps.push((
            "admins",
            "Add your staff",
            "Choose the members or roles that may use the moderation and settings commands.",
        ));
    }
    if !config.rules.verifying() {
        steps.push((
            "verification",
            "Stop raids before they start",
            "New members prove they are human before they can talk.",
        ));
    }
    if section_on(config, "security") != Some(true) {
        steps.push((
            "security",
            "Turn on the anti-scam",
            "Phishing links, fake giveaways and hacked accounts are removed on sight.",
        ));
    }
    if !config.logs.enabled {
        steps.push((
            "logs",
            "Keep a log",
            "Joins, leaves, edits, deletions and moderation in one channel.",
        ));
    }
    if !config.welcome.enabled {
        steps.push((
            "welcome",
            "Welcome new members",
            "A friendly message with a card when someone joins.",
        ));
    }
    if !config.tickets.enabled {
        steps.push((
            "tickets",
            "Open a support desk",
            "Members open a private ticket with one click.",
        ));
    }
    steps.truncate(4);
    steps
}

/// The overview of a server: setup progress, next steps and every section.
pub fn guild_home(
    session: &Session,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
    flash: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let guild = &context.guild;
    let base = format!("/bots/{}/servers/{}", bot.def.slug, guild.id);
    let states: Vec<bool> = NAV_GROUPS
        .iter()
        .flat_map(|(_, ids)| ids.iter())
        .filter(|id| module_shown(bot, id))
        .filter_map(|id| section_on(config, id))
        .collect();
    let on = states.iter().filter(|on| **on).count();
    let steps = next_steps(config);
    let tile = |paths: &'static str| {
        html! {
            span.module-icon {
                svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor"
                    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
                    (PreEscaped(paths))
                }
            }
        }
    };
    let main = html! {
        section.card.home-hero {
            div.home-server {
                @if let Some(hash) = &guild.icon {
                    img.avatar src={ (CDN) "/icons/" (guild.id) "/" (hash) ".png?size=128" }
                        alt="" width="64" height="64";
                } @else {
                    span.avatar.placeholder aria-hidden="true" { (guild.name.chars().next().unwrap_or('?')) }
                }
                div.row-text {
                    h2 { (guild.name) }
                    p {
                        @if let Some(members) = guild.approximate_member_count {
                            (thousands(members)) " members · "
                        }
                        "managed by " (bot.def.name)
                    }
                }
            }
            div.home-score {
                strong { b { (on) } " of " (states.len()) " features on" }
                div.segments aria-hidden="true" {
                    @for state in &states { span.on[*state] {} }
                }
            }
        }
        @if steps.is_empty() {
            section.card.home-done {
                (line_icon(ICON_CHECK_CIRCLE, 20))
                span { "The essentials are set up. Explore the sections below for more." }
            }
        } @else {
            section.card.home-steps {
                h3 { "Suggested next steps" }
                @for (id, title, text) in &steps {
                    a.step href={ (base) "/" (id) } data-swap {
                        (tile(section_icon(id)))
                        span.row-text { strong { (title) } span { (text) } }
                        span.btn.small { "Set up" (icon(ICON_ARROW)) }
                    }
                }
            }
        }
        @for (group, ids) in NAV_GROUPS {
            section.feature-group {
                h3 { (group) }
                div.feature-grid {
                    @for id in ids.iter().filter(|id| module_shown(bot, id)) {
                        @let state = section_on(config, id);
                        a.feature-card.on[state == Some(true)] href={ (base) "/" (id) } data-swap {
                            (tile(section_icon(id)))
                            span.feature-text {
                                strong { (section_label(id)) }
                                span { (section_description(id)) }
                            }
                            @if let Some(state) = state { (state_chip(state)) }
                        }
                    }
                }
            }
        }
    };
    guild_shell(session, bot, context, config, HOME, flash, error, main)
}

/// One setting changed by an import.
pub struct Change {
    /// `section/field/...`: the value of the ticked box.
    pub key: String,
    pub section: String,
    pub field: String,
    pub before: String,
    pub after: String,
}

/// What an import will change, with a button to confirm it.
pub fn import_review(
    session: &Session,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
    changes: &[Change],
    raw: &str,
    unknown: usize,
) -> Markup {
    let base = format!("/bots/{}/servers/{}", bot.def.slug, context.guild.id);
    let mut sections: Vec<&str> = changes.iter().map(|c| c.section.as_str()).collect();
    sections.dedup();
    let main = html! {
        form.card.form method="post" action={ (base) "/import" } enctype="multipart/form-data" {
            (csrf_field(session))
            input type="hidden" name="confirm" value="1";
            textarea name="json" hidden { (raw) }
            h2 { "Review the import" }
            @if changes.is_empty() {
                p.muted { "This file changes nothing: every setting is already the same." }
            } @else {
                p.muted {
                    (changes.len()) " change(s) in " (sections.len()) " section(s). "
                    "Untick what you do not want; nothing is saved until you confirm."
                }
            }
            @if unknown > 0 {
                div.notice.warn role="status" {
                    (unknown) " channel or role id(s) of the file do not exist on this server: they are shown as ids below."
                }
            }
            @for section in &sections {
                div.review data-review {
                    div.review-head {
                        h3 { (section) }
                        label.check {
                            input type="checkbox" data-review-all checked;
                            span { "All" }
                        }
                    }
                    @for change in changes.iter().filter(|c| c.section == *section) {
                        label.review-row.has-check {
                            input type="checkbox" name="accept" value=(change.key) checked
                                aria-label={ "Import " (change.field) };
                            span.review-field { (change.field) }
                            span.review-values {
                                span.review-before { (change.before) }
                                span.review-arrow aria-hidden="true" { "→" }
                                span.review-after { (change.after) }
                            }
                        }
                    }
                }
            }
            div.form-actions {
                a.btn href={ (base) "/" (BACKUP) } { "Cancel" }
                @if !changes.is_empty() {
                    button.btn.primary type="submit" { "Import the ticked changes" }
                }
            }
        }
    };
    guild_shell(session, bot, context, config, BACKUP, None, None, main)
}

pub fn guild_config(
    session: &Session,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
    module: &str,
    flash: Option<&str>,
    error: Option<&str>,
) -> Markup {
    let base = format!("/bots/{}/servers/{}", bot.def.slug, context.guild.id);
    let main = html! {
        (module_head(config, module))
        @if module == DANGER {
            (danger_zone(session, &base))
        } @else if module == BACKUP {
            (backup(session, &base, &context.guild.name))
        } @else {
            @let parts = module_parts(module);
            @if !parts.is_empty() {
                nav.part-tabs aria-label="Parts of this section" {
                    @for (part, title) in parts {
                        a.part-tab href={ "#part-" (part) } data-part-link=(part) { (title) }
                    }
                }
            }
            @let preview = guild_preview(session, bot, context, config, module, &base);
            @let has_preview = !preview.0.trim().is_empty();
            div.module-body.has-preview[has_preview] {
                form.card.form.module-form method="post" action={ (base) "/" (module) } data-track {
                    (csrf_field(session))
                    (guild_fields(session.is_admin, module, bot, context, config))
                    div.form-actions {
                        button.btn.primary type="submit" { "Save" }
                    }
                }
                @if has_preview {
                    aside.preview-col aria-label="Preview" { (preview) }
                }
            }
        }
    };
    guild_shell(session, bot, context, config, module, flash, error, main)
}

/// A server page: its header, the sections on the side and `main`.
#[allow(clippy::too_many_arguments)]
fn guild_shell(
    session: &Session,
    bot: &BotView,
    context: &GuildContext,
    config: &GuildConfig,
    module: &str,
    flash: Option<&str>,
    error: Option<&str>,
    main: Markup,
) -> Markup {
    let guild = &context.guild;
    let servers = format!("/bots/{}/servers", bot.def.slug);
    let base = format!("{servers}/{}", guild.id);
    let content = html! {
        @if let Some(message) = error {
            div.notice.bad role="alert" { (message) }
        }
        // Small screens: the sections fold into a menu.
        details.side-menu {
            summary {
                span.side-group { (guild.name) }
                strong { (section_label(module)) }
            }
            (side_nav(&base, bot, config, module))
        }
        div.guild-layout {
            aside.side {
                div.side-server {
                    @if let Some(hash) = &guild.icon {
                        img.avatar.sq src={ (CDN) "/icons/" (guild.id) "/" (hash) ".png?size=64" }
                            alt="" width="36" height="36";
                    } @else {
                        span.avatar.sq.placeholder aria-hidden="true" { (guild.name.chars().next().unwrap_or('?')) }
                    }
                    div.row-text {
                        strong { (guild.name) }
                        span.muted {
                            @if let Some(members) = guild.approximate_member_count {
                                (thousands(members)) " members"
                            } @else {
                                span.mono { (guild.id) }
                            }
                        }
                    }
                    a.icon-btn.plain href=(servers) data-swap title="Other servers" aria-label="Other servers" {
                        (line_icon(ICON_SWITCH, 16))
                    }
                }
                button.side-search.js-only type="button" data-palette-open {
                    (line_icon(ICON_SEARCH, 15)) span { "Search settings" } kbd data-shortcut { "Ctrl K" }
                }
                (side_nav(&base, bot, config, module))
            }
            div.guild-main { (main) }
        }
        (palette(&base, bot, config, module))
    };
    bot_page(session, bot, Tab::Servers, flash, content)
}

// ---------------------------------------------------------------- verification

/// Verification page, inside a Discord Activity (`client_id` set) or opened
/// from a Verify link. `base` is the prefix of its own URLs, which differs
/// behind Discord's proxy. Both captcha styles are in the page; the script
/// shows the one the server uses.
pub fn verification(client_id: Option<&str>, bot_name: &str, base: &str) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="dark";
                meta name="robots" content="noindex";
                title { "Verification" @if !bot_name.is_empty() { " · " (bot_name) } }
                link rel="stylesheet" href={ (base) "app.css?v=" (VERIFY_VERSION.as_str()) };
            }
            body.public.activity data-base=(base) data-client-id=[client_id] {
                main.activity-card {
                    div.login-mark { (icon(ICON_LOGO)) }
                    p.eyebrow #bot-name { (bot_name) }
                    h1 { "Verification" }
                    section #loading {
                        p.lead #loading-text { "Checking your Discord account…" }
                    }
                    section #challenge hidden {
                        p.lead #intro {
                            "Hi " strong #who {} ". "
                            span #intro-text {}
                        }
                        div #text-captcha hidden {
                            img.captcha #captcha alt="Captcha" width="460" height="170";
                            form #form autocomplete="off" {
                                input #answer type="text" name="answer" maxlength="5"
                                    autocapitalize="characters" spellcheck="false"
                                    placeholder="ABC12" aria-label="Code shown in the image";
                                div.actions {
                                    button.btn #another type="button" { "Another image" }
                                    button.btn.primary #submit type="submit" { "Verify" }
                                }
                            }
                        }
                        div #slide-captcha hidden {
                            div.slide-frame #slide-frame {
                                img #slide-bg alt="Puzzle" draggable="false";
                                img.slide-piece #slide-piece alt="" draggable="false";
                            }
                            div.slider #slider role="slider" tabindex="0" aria-label="Slide the piece into place"
                                aria-valuemin="0" aria-valuenow="0" {
                                div.slider-fill #slider-fill {}
                                div.slider-handle #slider-handle { "→" }
                                span.slider-hint { "Slide to complete the puzzle" }
                            }
                            div.actions {
                                button.btn #another-slide type="button" { "Another puzzle" }
                            }
                        }
                        p.activity-error #challenge-text role="alert" {}
                    }
                    section #done hidden {
                        p.lead #done-text { "You are verified. Welcome!" }
                    }
                    section #failed hidden {
                        p.lead #failed-text {}
                        button.btn #retry type="button" { "Try again" }
                    }
                }
                script src={ (base) "app.js?v=" (VERIFY_VERSION.as_str()) } defer {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn started_dates() {
        assert_eq!(
            format_started("2026-11-11T10:12:33.123Z").as_deref(),
            Some("2026-11-11 10:12 UTC")
        );
        assert_eq!(format_started("0001-01-01T00:00:00Z"), None);
        assert_eq!(format_started("bad"), None);
    }

    #[test]
    fn avatars() {
        assert!(default_avatar("music").contains("/embed/avatars/"));
        assert!(avatar_url("1", Some("abc")).ends_with("/avatars/1/abc.png?size=128"));
    }
}

#[cfg(test)]
mod uptime_tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(42 * 1024 * 1024 + 110_000), "42.1 MB");
        assert_eq!(format_bytes(1_395_864_371), "1.3 GB");
        assert_eq!(format_cpu(0.31), "0.3%");
        assert_eq!(format_cpu(57.4), "57%");
    }

    #[test]
    fn uptimes() {
        // 2026-12-20T10:00:00Z
        let start = 1_797_760_800;
        assert_eq!(
            seconds_since("2026-12-20T10:00:00.123456789Z", start),
            Some(0)
        );
        assert_eq!(seconds_since("2026-12-20T10:00:00Z", start + 90), Some(90));
        assert_eq!(seconds_since("0001-01-01T00:00:00Z", start), None);
        assert_eq!(seconds_since("garbage", start), None);
        assert_eq!(format_uptime(30), "less than a minute");
        assert_eq!(format_uptime(12 * 60), "12m");
        assert_eq!(format_uptime(2 * 3600 + 15 * 60), "2h 15m");
        assert_eq!(format_uptime(3 * 86_400 + 4 * 3600 + 59), "3d 4h");
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::discord::{Channel, GuildDetail, Role};

    /// Every section of a server renders, for an admin and a bot owner.
    /// With `PREVIEW_DIR` set, the pages are written there to look at.
    #[test]
    fn every_section_renders() {
        let bot = BotView {
            def: dc_core::registry::BotDef {
                slug: "misty".into(),
                name: "Mistly Bot".into(),
                description: None,
                container: "bot-misty".into(),
                owners: vec![],
                packs: vec![],
                dir: std::env::temp_dir(),
            },
            identity: None,
            status: Status::Missing,
            usage: None,
            limits: Default::default(),
            limit_report: Default::default(),
        };
        let channel = |id: &str, name: &str, kind| Channel {
            id: id.into(),
            name: name.into(),
            kind,
            position: 0,
        };
        let context = GuildContext {
            guild: GuildDetail {
                id: "10".into(),
                name: "Mistly".into(),
                icon: None,
                approximate_member_count: Some(120),
            },
            channels: vec![
                channel("11", "general", 0),
                channel("12", "bug-reports", 15),
                channel("13", "Tickets", 4),
            ]
            .into_iter()
            .chain((0..20).map(|n| channel(&format!("3{n}"), &format!("channel-{n}"), 0)))
            .collect(),
            roles: vec![Role {
                id: "20".into(),
                name: "Player".into(),
                position: 1,
                managed: false,
                permissions: "0".into(),
            }],
        };
        let mut config = GuildConfig::default();
        config.tickets.topics = vec!["Report a bug".into(), "Other".into()];
        config.tickets.redirects = vec![dc_core::guild::TicketRedirect {
            topic: "Report a bug".into(),
            url: "https://mistly.cc/bugs".into(),
            text: String::new(),
        }];
        config.forum.buttons = vec![dc_core::guild::LinkButton {
            label: "Bug page".into(),
            url: "https://mistly.cc/bugs".into(),
        }];
        config.welcome.thread = true;
        config.releases.repo = "Mistly-MC/Mistly-Installer".into();
        config.github.repos = vec!["Mistly-MC/Mistly-Installer".into()];
        config.tickets.panel_image = "https://mistly.cc/support.png".into();
        config.style.color = "#a970ff".into();
        config.style.hide_bar = true;
        config.tickets.image = "https://mistly.cc/ticket.png".into();
        let link = |section: &str, label: &str, description: &str, button: &str| {
            dc_core::guild::resource_link(section, label, description, button, "https://mistly.cc")
                .unwrap()
        };
        config.resources.image = "https://mistly.cc/banner.png".into();
        config.resources.footer = "Need a hand? Open a ticket in the support channel.".into();
        config.resources.links = vec![
            link(
                "Play now",
                "Play in your browser",
                "No download, works on phone and desktop",
                "Open",
            ),
            link(
                "Play now",
                "Discord Activity",
                "Play together, right in a voice channel",
                "Join",
            ),
            link(
                "Beta downloads",
                "Android app (beta)",
                "APK · Google Play release coming soon",
                "Download",
            ),
            link("Community and help", "Website", "", ""),
            link("Community and help", "Discord server", "", ""),
            link("Community and help", "Docs", "", ""),
        ];
        config.games.servers.push(dc_core::guild::GameServer {
            kind: dc_core::guild::GameKind::Rust,
            address: "1.2.3.4:28018".into(),
            name: "Solo".into(),
            ..Default::default()
        });
        let dir = std::env::var("PREVIEW_DIR").ok();
        let running = BotView {
            status: Status::Running {
                since: Some("2026-12-20T10:00:00Z".into()),
                health: None,
            },
            usage: Some(crate::docker::Usage {
                cpu_percent: Some(1.4),
                memory_bytes: Some(48_000_000),
                memory_limit: Some(2_000_000_000),
                container_bytes: Some(12_000_000),
                data_bytes: Some(3_400_000),
            }),
            def: bot.def.clone(),
            identity: None,
            limits: Default::default(),
            limit_report: Default::default(),
        };
        let session = Session::for_tests(true);
        let overview = bot_overview(
            &session,
            &running,
            &dc_core::settings::BotSettings::default(),
            None,
            None,
        )
        .into_string();
        assert!(
            overview.contains("45.8 MB") && overview.contains("Limit: 200 MB"),
            "{overview}"
        );
        assert!(overview.contains("Save the limits"));
        let owner = bot_overview(
            &Session::for_tests(false),
            &running,
            &dc_core::settings::BotSettings::default(),
            None,
            None,
        )
        .into_string();
        assert!(owner.contains("Ask an administrator") && !owner.contains("Save the limits"));
        let dashboard =
            dashboard(&session, std::slice::from_ref(&running), &[], None).into_string();
        assert!(dashboard.contains("RAM"));
        if let Some(dir) = &dir {
            std::fs::write(format!("{dir}/overview.html"), overview).unwrap();
            std::fs::write(format!("{dir}/dashboard.html"), dashboard).unwrap();
        }
        let home = guild_home(&session, &bot, &context, &config, None, None).into_string();
        // Progress, suggestions, every section, the search and the
        // Appearance panel.
        assert!(home.contains("features on") && home.contains("Suggested next steps"));
        assert!(home.contains("dialog class=\"palette\"") && home.contains("data-look=\"accent\""));
        assert!(
            home.contains("/bots/misty/servers/10/welcome") && home.contains("Log out everywhere")
        );
        if let Some(dir) = &dir {
            std::fs::write(format!("{dir}/home.html"), home).unwrap();
        }
        for admin in [true, false] {
            let session = Session::for_tests(admin);
            let extra = [(BACKUP, ""), (DANGER, "")];
            for (module, _) in crate::guilds::MODULES.iter().chain(&extra) {
                let page = guild_config(&session, &bot, &context, &config, module, None, None)
                    .into_string();
                assert!(page.contains("<form"), "{module}");
                match *module {
                    // Line counts and the commit thread: settings and preview.
                    "github" => assert!(
                        page.contains("name=\"stats\"")
                            && page.contains("name=\"threads\"")
                            && page.contains("🟩🟩🟩🟩🟥")
                            && page.contains("class=\"dthread-card\""),
                        "{page}"
                    ),
                    "releases" => assert!(
                        page.contains("banner-releases.png")
                            && page.contains("Changelog")
                            && page.contains("@Mistly-MC"),
                        "{page}"
                    ),
                    _ => {}
                }
                if let Some(dir) = &dir
                    && admin
                {
                    std::fs::write(format!("{dir}/{module}.html"), page).unwrap();
                }
            }
        }
    }

    /// The other pages render; with `PREVIEW_DIR` set, they are written there.
    #[test]
    fn other_pages_render() {
        let bot = BotView {
            def: dc_core::registry::BotDef {
                slug: "misty".into(),
                name: "Mistly Bot".into(),
                description: Some("Moderation, tickets and live server stats for Mistly.".into()),
                container: "bot-misty".into(),
                owners: vec![],
                packs: vec![],
                dir: std::env::temp_dir(),
            },
            identity: None,
            status: Status::Running {
                since: Some("2026-12-20T10:00:00Z".into()),
                health: None,
            },
            usage: None,
            limits: Default::default(),
            limit_report: Default::default(),
        };
        let session = Session::for_tests(true);
        let settings = BotSettings::default();
        let guild = |id: &str, name: &str, members| Guild {
            id: id.into(),
            name: name.into(),
            icon: None,
            approximate_member_count: Some(members),
        };
        let line = |time: &str, text: &str| LogLine {
            time: Some(time.into()),
            text: text.into(),
        };
        let pages = [
            ("login", login(None, None)),
            (
                "error",
                error_page(404, "Page not found", "This page does not exist.", false),
            ),
            ("offline", offline()),
            ("notes", patch_notes()),
            ("empty", dashboard(&session, &[], &[], None)),
            (
                "servers",
                bot_servers(
                    &session,
                    &bot,
                    Ok(vec![
                        guild("10", "Mistly", 120),
                        guild("11", "Mistly Staff", 12),
                    ]),
                    None,
                ),
            ),
            (
                "logs",
                bot_logs(
                    &session,
                    &bot,
                    Ok(vec![
                        line("2026-12-27 10:00:01", "connected to the gateway"),
                        line("2026-12-27 10:00:02", "ready: 2 servers"),
                    ]),
                    &[],
                ),
            ),
            (
                "settings",
                bot_settings(&session, &bot, &settings, None, None, None),
            ),
            (
                "commands",
                bot_commands(
                    &session,
                    &bot,
                    &dc_core::commands::listing(&[]),
                    &settings,
                    None,
                ),
            ),
            (
                "verify",
                verification(None, "Mistly Bot", "/activity/misty/"),
            ),
        ];
        let dir = std::env::var("PREVIEW_DIR").ok();
        for (name, page) in pages {
            let page = page.into_string();
            assert!(page.starts_with("<!DOCTYPE html>"), "{name}");
            if let Some(dir) = &dir {
                std::fs::write(format!("{dir}/{name}.html"), page).unwrap();
            }
        }
    }
}
