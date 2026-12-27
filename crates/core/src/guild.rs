//! Per-server configuration of a bot, stored in
//! `bots/<slug>/guilds/<guild_id>.json`.
//!
//! The panel writes it from the dashboard, the bot writes it from its
//! `/settings` commands, and the bot re-reads it whenever the file changes.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::is_snowflake;

pub const DIR_NAME: &str = "guilds";

/// `captcha` is an image captcha inside Discord; `activity` shows the
/// captcha in a Discord Activity and `web` on a page of the panel, reached
/// with a signed link (see the README).
pub const VERIFY_MODES: &[&str] = &["none", "button", "colors", "captcha", "activity", "web"];
/// Where the link lock applies: every channel but the exempt ones, or only
/// the listed ones.
pub const LINK_SCOPES: &[&str] = &["all", "listed"];
pub const MAX_ROLE_BUTTONS: usize = 10;
pub const MAX_DM_LINKS: usize = 3;
pub const MAX_TWITCH_LOGINS: usize = 10;
pub const MAX_REPOS: usize = 10;
pub const MAX_STATUS_SITES: usize = 8;
/// GitHub activities a server can follow.
pub const GITHUB_EVENTS: &[&str] = &["push", "pull_request", "issues", "star", "fork", "tag"];
const MAX_CONTEXT: usize = 12_000;
/// Captcha of the Activity and of the web page: type a code, or slide a
/// puzzle piece into place.
pub const CAPTCHA_STYLES: &[&str] = &["text", "slide"];
pub const ANNOUNCE_MODES: &[&str] = &["off", "same", "channel"];

const MAX_IDS: usize = 50;
const MAX_TEXT: usize = 1800;
const MAX_TITLE: usize = 80;
pub const MAX_REWARDS: usize = 10;
pub const MAX_TOPICS: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildConfig {
    pub admins: Admins,
    pub lock_url: LockUrl,
    pub welcome: Welcome,
    pub rules: Rules,
    pub tickets: Tickets,
    pub xp: Xp,
    pub logs: Logs,
    pub anti_scam: AntiScam,
    pub role_panel: RolePanel,
    pub assistant: Assistant,
    pub twitch: Twitch,
    pub reminders: Reminders,
    pub releases: Releases,
    pub github: GitHubFeed,
    pub status: StatusPanel,
    /// Before game servers: a single Minecraft server. Read from old files
    /// and moved into `games` by `sanitize`, never written again.
    #[serde(skip_serializing)]
    pub minecraft: Minecraft,
    pub games: Games,
    pub todo: Todo,
    pub forum: ForumReply,
    pub automod: AutoMod,
    pub resources: Resources,
    pub style: MessageStyle,
}

/// The look of every message of the bot on this server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageStyle {
    /// `#rrggbb` for the cards that have no color of their own (answers,
    /// information, panels without a custom color); green, orange and red
    /// still mean success, warning and error. Empty: the default colors.
    pub color: String,
    /// No colored bar on the side of the cards.
    pub hide_bar: bool,
}

impl MessageStyle {
    pub fn color(&self) -> Option<u32> {
        color_value(&self.color)
    }
}

/// How a panel looks on Discord: the color of its side bar and an optional
/// banner (the bot's card background with a small label, the title and a
/// subtitle drawn on it, like the Misty bot).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// `#rrggbb`; empty: the default color.
    pub color: String,
    pub banner: bool,
    /// Small text above the title of the banner, e.g. "Welcome".
    pub label: String,
    pub subtitle: String,
    /// No colored bar on the side of the card.
    pub hide_bar: bool,
}

impl Look {
    /// The chosen color, or `fallback`.
    pub fn color_or(&self, fallback: u32) -> u32 {
        color_value(&self.color).unwrap_or(fallback)
    }

    fn sanitize(&mut self) {
        self.color = parse_color(&self.color).unwrap_or_default();
        self.label = self.label.trim().chars().take(40).collect();
        self.subtitle = self.subtitle.trim().chars().take(120).collect();
    }
}

/// `#ABC`, `abc123` or `#abc123` -> `#abc123`.
pub fn parse_color(input: &str) -> Option<String> {
    let hex = input.trim().trim_start_matches('#').to_lowercase();
    let hex = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex,
        _ => return None,
    };
    hex.bytes()
        .all(|b| b.is_ascii_hexdigit())
        .then(|| format!("#{hex}"))
}

/// `#rrggbb` -> its value; `None` when empty or invalid.
pub fn color_value(color: &str) -> Option<u32> {
    u32::from_str_radix(parse_color(color)?.trim_start_matches('#'), 16).ok()
}

/// Announces the new versions (GitHub releases) of a repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Releases {
    pub enabled: bool,
    pub channel: Option<String>,
    /// Role mentioned with each new version.
    pub role: Option<String>,
    /// `owner/name`, e.g. `Misty-MC/Misty`.
    pub repo: String,
    /// Pre-releases are announced too.
    pub prereleases: bool,
    /// "Download" button of the announcements and of `/download`; empty:
    /// the release page on GitHub.
    pub download_url: String,
    /// Website button of `/download` (optional).
    pub website: String,
    /// Side color of the announcements (the banner is always shown).
    pub look: Look,
    /// More repositories announced, each in its own channel with its own
    /// role. They share the switch, the website and the look above.
    pub alerts: Vec<ReleaseAlert>,
}

/// Most extra release alerts of a server.
pub const MAX_RELEASE_ALERTS: usize = 10;

/// One more repository whose new versions are announced.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseAlert {
    /// `owner/name`.
    pub repo: String,
    pub channel: Option<String>,
    /// Role mentioned with each new version.
    pub role: Option<String>,
    pub prereleases: bool,
    /// "Download" button; empty: the release page on GitHub.
    pub download_url: String,
}

impl Releases {
    /// Every release alert: the main one, then the extra ones (with the
    /// switch, website and look of the main one).
    pub fn all_alerts(&self) -> Vec<Releases> {
        let main = Releases {
            alerts: Vec::new(),
            ..self.clone()
        };
        let extra = self.alerts.iter().map(|alert| Releases {
            enabled: self.enabled,
            channel: alert.channel.clone(),
            role: alert.role.clone(),
            repo: alert.repo.clone(),
            prereleases: alert.prereleases,
            download_url: alert.download_url.clone(),
            website: self.website.clone(),
            look: self.look.clone(),
            alerts: Vec::new(),
        });
        std::iter::once(main).chain(extra).collect()
    }
}

/// Commits, pull requests, issues, stars, forks and tags of repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitHubFeed {
    pub enabled: bool,
    pub channel: Option<String>,
    /// `owner/name` of each repository followed.
    pub repos: Vec<String>,
    /// Among [`GITHUB_EVENTS`].
    pub events: Vec<String>,
    /// Side color of every card; empty: one color per kind of activity.
    pub color: String,
    /// Lines added and removed under pushes and pull requests.
    pub stats: bool,
    /// A thread under each push with every commit's full message.
    pub threads: bool,
    /// No colored bar on the side of the cards.
    pub hide_bar: bool,
}

impl Default for GitHubFeed {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            repos: Vec::new(),
            events: vec!["issues".into(), "pull_request".into(), "push".into()],
            color: String::new(),
            stats: true,
            threads: true,
            hide_bar: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSite {
    pub name: String,
    pub url: String,
}

/// `Name | https://url` (or `Name=https://url`) -> a monitored website.
pub fn parse_status_site(line: &str) -> Option<StatusSite> {
    let (name, url) = line.split_once('|').or_else(|| line.split_once('='))?;
    let (name, url) = (name.trim(), url.trim());
    let url_ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 300
        && !url.contains(char::is_whitespace);
    (!name.is_empty() && url_ok).then(|| StatusSite {
        name: name.chars().take(24).collect(),
        url: url.to_owned(),
    })
}

/// A message kept up to date: websites up or down, latest version,
/// downloads, players and GitHub stars.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusPanel {
    pub enabled: bool,
    pub channel: Option<String>,
    pub sites: Vec<StatusSite>,
    /// Repository for the version, downloads and stars; empty: the one of
    /// the release announcements.
    pub repo: String,
    /// Address answering `{"players": 123}` (optional).
    pub players_url: String,
}

impl StatusPanel {
    /// The repository shown, falling back to the announced one.
    pub fn repo_or<'a>(&'a self, releases: &'a Releases) -> &'a str {
        if self.repo.is_empty() {
            &releases.repo
        } else {
            &self.repo
        }
    }
}

/// Most game servers a Discord server can show.
pub const MAX_GAME_SERVERS: usize = 10;

/// The game of a server, which says how its state is asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameKind {
    /// Minecraft Java edition ("Server List Ping", SRV records).
    #[default]
    Minecraft,
    /// Rust (Steam server query, A2S_INFO, over UDP).
    Rust,
}

impl GameKind {
    pub const ALL: [GameKind; 2] = [GameKind::Minecraft, GameKind::Rust];

    pub fn id(self) -> &'static str {
        match self {
            Self::Minecraft => "minecraft",
            Self::Rust => "rust",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Minecraft => "Minecraft",
            Self::Rust => "Rust",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// Port used when the address has none.
    pub fn default_port(self) -> u16 {
        match self {
            Self::Minecraft => 25565,
            Self::Rust => 28015,
        }
    }
}

/// Game servers: `/server` and one panel per server, kept up to date.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub enabled: bool,
    pub servers: Vec<GameServer>,
}

impl Games {
    /// The servers with an address, when the section is on.
    pub fn active(&self) -> impl Iterator<Item = (usize, &GameServer)> {
        self.servers
            .iter()
            .enumerate()
            .filter(|(_, server)| self.enabled && !server.address.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameServer {
    pub kind: GameKind,
    /// `play.example.com` or `1.2.3.4:28015`. Minecraft follows SRV
    /// records; Rust needs the query port when it is not the game port.
    pub address: String,
    pub name: String,
    pub description: String,
    /// Shows the names of the connected players (Minecraft only).
    pub show_players: bool,
    /// Channel of the panel (optional: `/server` works without it).
    pub channel: Option<String>,
    /// Rust map for `/map`: empty (read from the server), `size seed`, a
    /// RustMaps link or a picture link. See [`GameServer::map_source`].
    pub map: String,
}

/// Where `/map` takes a Rust server's map from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapSource {
    /// Seed and size asked to the server.
    Auto,
    World {
        size: u32,
        seed: u32,
    },
    Picture(String),
}

impl GameServer {
    pub fn map_source(&self) -> MapSource {
        let map = self.map.trim();
        if map.is_empty() {
            return MapSource::Auto;
        }
        // https://rustmaps.com/map/4250_1337 (size_seed), or `4250 1337`.
        let numbers = map
            .split_once("rustmaps.com/map/")
            .map_or(map, |(_, rest)| rest);
        let mut parts = numbers
            .split(['_', ' ', '/', '?', ','])
            .filter(|part| !part.is_empty());
        if let (Some(Ok(size)), Some(Ok(seed))) = (
            parts.next().map(str::parse::<u32>),
            parts.next().map(str::parse::<u32>),
        ) && (1000..=6000).contains(&size)
        {
            return MapSource::World { size, seed };
        }
        if map.starts_with("https://") && !map.contains(char::is_whitespace) {
            return MapSource::Picture(map.to_owned());
        }
        MapSource::Auto
    }
}

impl Default for GameServer {
    fn default() -> Self {
        Self {
            kind: GameKind::Minecraft,
            address: String::new(),
            name: String::new(),
            description: String::new(),
            show_players: true,
            channel: None,
            map: String::new(),
        }
    }
}

impl GameServer {
    /// "Minecraft server" when no name was given.
    pub fn default_name(kind: GameKind) -> String {
        format!("{} server", kind.label())
    }
}

/// Former single Minecraft server (see `GuildConfig::minecraft`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Minecraft {
    pub enabled: bool,
    /// `play.example.com` or `1.2.3.4:25565` (SRV records are followed).
    pub address: String,
    pub name: String,
    pub description: String,
    /// Shows the names of the connected players.
    pub show_players: bool,
    /// Channel of the panel (optional: `/smp` works without it).
    pub channel: Option<String>,
}

impl Default for Minecraft {
    fn default() -> Self {
        Self {
            enabled: false,
            address: String::new(),
            name: "Minecraft server".into(),
            description: String::new(),
            show_players: true,
            channel: None,
        }
    }
}

/// Tasks of the staff: a panel listing them, each with a Claim then a
/// Finish button, and `/todo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Todo {
    pub enabled: bool,
    /// Channel of the panel.
    pub channel: Option<String>,
    /// Besides the bot admins, these roles can add, claim and finish tasks.
    pub staff_roles: Vec<String>,
    pub title: String,
    pub text: String,
    /// Lists the last finished tasks under the open ones.
    pub show_done: bool,
    pub look: Look,
}

impl Default for Todo {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            staff_roles: Vec::new(),
            title: "Staff tasks".into(),
            text: String::new(),
            show_done: true,
            look: Look {
                banner: true,
                label: "To do".into(),
                ..Look::default()
            },
        }
    }
}

/// `https://github.com/Owner/Name` or `Owner/Name` -> `Owner/Name`.
pub fn normalize_repo(input: &str) -> Option<String> {
    let s = input.trim();
    let s = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .unwrap_or(s);
    let s = s.trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s);
    let (owner, name) = s.split_once('/')?;
    let ok = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    (ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

/// Who may use the moderation and settings commands, in addition to the
/// server owner, Discord administrators and the bot's panel owners.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Admins {
    pub users: Vec<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockUrl {
    pub enabled: bool,
    pub exempt_roles: Vec<String>,
    pub exempt_channels: Vec<String>,
    /// Domains that stay allowed, e.g. `youtube.com`.
    pub allowed_domains: Vec<String>,
    /// One of [`LINK_SCOPES`].
    pub scope: String,
    /// The channels watched when `scope` is `listed`.
    pub channels: Vec<String>,
    /// Channels where x.com / twitter.com links are blocked too, even if
    /// allowed elsewhere.
    pub x_blocked_channels: Vec<String>,
    /// Members whose link is removed can send it to the staff, who accept
    /// (the bot posts it) or refuse it in this channel.
    pub review_channel: Option<String>,
    /// Seconds a member is timed out for posting a blocked link (0: none).
    pub timeout_secs: u32,
}

/// Automatic protection against scams. Sanctions never touch bot admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AntiScam {
    /// Discord invite links (even disguised): message deleted, author kicked.
    pub invites: bool,
    /// The recurring "join an insider, text me" pitch: deleted, author banned.
    pub insider: bool,
    /// Pictures checked by AI for "I make you rich, DM me" recruiting ads:
    /// deleted, author banned. Needs the bot's Gemini key.
    pub images: bool,
    /// Where the staff is told about scam images and failed sanctions, with
    /// an Unban button.
    pub staff_channel: Option<String>,
    /// Token contract addresses (Solana memecoin CAs, not wallets) posted by
    /// members who joined recently: message deleted, short timeout, DM.
    /// `None`: on for bots with the `scanline` pack, off for the others.
    pub new_member_ca: Option<bool>,
    /// "Recently": fewer days on the server than this.
    pub ca_min_days: u32,
    /// Timeout of the author, in seconds (0: none).
    pub ca_timeout_secs: u32,
}

impl Default for AntiScam {
    fn default() -> Self {
        Self {
            invites: false,
            insider: false,
            images: false,
            staff_channel: None,
            new_member_ca: None,
            ca_min_days: 7,
            ca_timeout_secs: 60,
        }
    }
}

impl AntiScam {
    /// Is the contract address rule on, for a bot with these packs?
    pub fn blocks_new_member_ca(&self, packs: &[String]) -> bool {
        self.new_member_ca
            .unwrap_or_else(|| packs.iter().any(|pack| pack == crate::commands::SCANLINE))
    }
}

/// Discord's AutoMod word lists ready to use.
pub const WORD_PRESETS: &[(&str, u8)] = &[("profanity", 1), ("sexual", 2), ("slurs", 3)];
/// Discord limits of a keyword rule.
pub const MAX_KEYWORDS: usize = 1000;
pub const MAX_KEYWORD_LEN: usize = 60;
pub const MAX_REGEX: usize = 10;
pub const MAX_REGEX_LEN: usize = 260;
pub const MAX_ALLOWED_WORDS: usize = 100;
/// Exempt roles and channels of an AutoMod rule.
pub const MAX_AUTOMOD_ROLES: usize = 20;
pub const MAX_AUTOMOD_CHANNELS: usize = 50;
/// Longest timeout Discord allows (28 days).
pub const MAX_TIMEOUT_SECS: u32 = 28 * 86_400;

/// Anti-spam, anti-mention spam, blocked words and anti-raid. The spam,
/// mention and word rules are Discord's own AutoMod rules, created and kept
/// up to date by the bot (it needs Manage Server): Discord blocks the
/// message before anyone sees it. Flood and raid detection run in the bot.
/// Bot admins, and members who can manage the server, are never affected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoMod {
    /// Where Discord and the bot report what they blocked. Keep it private.
    pub alert_channel: Option<String>,
    /// Roles and channels the AutoMod rules leave alone.
    pub exempt_roles: Vec<String>,
    pub exempt_channels: Vec<String>,
    /// Shown by Discord to the member whose message was blocked.
    pub block_message: String,

    /// Discord's "suspected spam content" detection.
    pub spam: bool,
    /// Flood: `flood_messages` messages in `flood_secs` seconds, or the same
    /// text `flood_duplicates` times in a minute (0: not checked). The
    /// messages are deleted and the member timed out.
    pub flood: bool,
    pub flood_messages: u32,
    pub flood_secs: u32,
    pub flood_duplicates: u32,
    pub flood_timeout_secs: u32,

    /// More than `mention_limit` mentions (users and roles) in a message.
    pub mentions: bool,
    pub mention_limit: u32,
    /// Discord also watches for mention raids across messages.
    pub mention_raid: bool,
    pub mention_timeout_secs: u32,

    /// Blocked words: Discord's syntax (`word` exact, `word*` starts with,
    /// `*word` ends with, `*word*` anywhere), regular expressions, words
    /// always allowed, and Discord's ready-made lists ([`WORD_PRESETS`]).
    pub words: bool,
    pub keywords: Vec<String>,
    pub regex: Vec<String>,
    pub allowed_words: Vec<String>,
    pub presets: Vec<String>,
    pub word_timeout_secs: u32,

    /// Raid: `raid_joins` members joining within `raid_secs` seconds. The
    /// bot pauses invites (and DMs between members) for `raid_pause_minutes`
    /// and can kick the members who joined during the raid.
    pub raid: bool,
    pub raid_joins: u32,
    pub raid_secs: u32,
    pub raid_pause_minutes: u32,
    pub raid_pause_dms: bool,
    pub raid_kick: bool,
}

impl Default for AutoMod {
    fn default() -> Self {
        Self {
            alert_channel: None,
            exempt_roles: Vec::new(),
            exempt_channels: Vec::new(),
            block_message: String::new(),
            spam: false,
            flood: false,
            flood_messages: 6,
            flood_secs: 5,
            flood_duplicates: 3,
            flood_timeout_secs: 300,
            mentions: false,
            mention_limit: 5,
            mention_raid: true,
            mention_timeout_secs: 600,
            words: false,
            keywords: Vec::new(),
            regex: Vec::new(),
            allowed_words: Vec::new(),
            presets: Vec::new(),
            word_timeout_secs: 0,
            raid: false,
            raid_joins: 10,
            raid_secs: 10,
            raid_pause_minutes: 60,
            raid_pause_dms: true,
            raid_kick: false,
        }
    }
}

impl AutoMod {
    /// Is any protection of the section on?
    pub fn any(&self) -> bool {
        self.spam || self.flood || self.mentions || self.words || self.raid
    }

    /// Discord's numbers of the chosen word lists.
    pub fn preset_ids(&self) -> Vec<u8> {
        WORD_PRESETS
            .iter()
            .filter(|(name, _)| self.presets.iter().any(|p| p == name))
            .map(|(_, id)| *id)
            .collect()
    }

    fn sanitize(&mut self) {
        clean_id(&mut self.alert_channel);
        clean_ids(&mut self.exempt_roles);
        self.exempt_roles.truncate(MAX_AUTOMOD_ROLES);
        clean_ids(&mut self.exempt_channels);
        self.block_message = self
            .block_message
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(150)
            .collect();
        self.flood_messages = self.flood_messages.clamp(3, 30);
        self.flood_secs = self.flood_secs.clamp(2, 60);
        self.flood_duplicates = if self.flood_duplicates == 0 {
            0
        } else {
            self.flood_duplicates.clamp(2, 20)
        };
        self.flood_timeout_secs = self.flood_timeout_secs.min(MAX_TIMEOUT_SECS);
        self.mention_limit = self.mention_limit.clamp(1, 50);
        self.mention_timeout_secs = self.mention_timeout_secs.min(MAX_TIMEOUT_SECS);
        self.word_timeout_secs = self.word_timeout_secs.min(MAX_TIMEOUT_SECS);
        clean_words(&mut self.keywords, MAX_KEYWORDS, MAX_KEYWORD_LEN);
        clean_words(&mut self.regex, MAX_REGEX, MAX_REGEX_LEN);
        clean_words(&mut self.allowed_words, MAX_ALLOWED_WORDS, MAX_KEYWORD_LEN);
        self.presets
            .retain(|p| WORD_PRESETS.iter().any(|(name, _)| name == p));
        self.presets.sort();
        self.presets.dedup();
        self.raid_joins = self.raid_joins.clamp(3, 100);
        self.raid_secs = self.raid_secs.clamp(5, 300);
        // Discord pauses invites for 24 hours at most.
        self.raid_pause_minutes = self.raid_pause_minutes.clamp(5, 24 * 60);
    }
}

fn clean_words(words: &mut Vec<String>, max: usize, max_len: usize) {
    let mut kept: Vec<String> = Vec::new();
    for word in words.iter().map(|w| w.trim()) {
        if !word.is_empty() && word.chars().count() <= max_len && !kept.iter().any(|k| k == word) {
            kept.push(word.to_owned());
        }
    }
    kept.truncate(max);
    *words = kept;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleButton {
    pub role: String,
    pub label: String,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub description: String,
}

/// A panel of buttons members click to take or drop roles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RolePanel {
    pub enabled: bool,
    pub channel: Option<String>,
    pub title: String,
    pub buttons: Vec<RoleButton>,
    pub look: Look,
}

impl Default for RolePanel {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            title: "Pick your roles".into(),
            buttons: Vec::new(),
            look: Look::default(),
        }
    }
}

/// AI answers to members who mention the bot (Gemini).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Assistant {
    pub enabled: bool,
    /// Knowledge and tone given to the AI; empty: the bot's default context.
    pub context: String,
    /// Channels where it answers; empty: everywhere.
    pub channels: Vec<String>,
    /// Longer questions are refused, to protect the API quota.
    pub max_length: u32,
    /// Seconds between two questions of one member.
    pub cooldown_secs: u32,
}

impl Default for Assistant {
    fn default() -> Self {
        Self {
            enabled: false,
            context: String::new(),
            channels: Vec::new(),
            max_length: 600,
            cooldown_secs: 8,
        }
    }
}

/// Announces when Twitch streamers go live.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Twitch {
    pub enabled: bool,
    pub channel: Option<String>,
    /// Role mentioned with each alert.
    pub role: Option<String>,
    /// Twitch user names, e.g. `dh_trenches`.
    pub logins: Vec<String>,
}

/// A safety reminder about scams, posted regularly in French and English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub enabled: bool,
    pub channel_fr: Option<String>,
    pub channel_en: Option<String>,
    pub interval_hours: u32,
}

impl Default for Reminders {
    fn default() -> Self {
        Self {
            enabled: false,
            channel_fr: None,
            channel_en: None,
            interval_hours: 48,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkButton {
    pub label: String,
    pub url: String,
}

/// `Label | https://url` -> a link button; `None` when malformed.
pub fn parse_link_button(line: &str) -> Option<LinkButton> {
    let (label, url) = line.split_once('|')?;
    link_button(label, url)
}

/// A link button from its two fields; `None` when one is empty or the link
/// is not `https://`.
pub fn link_button(label: &str, url: &str) -> Option<LinkButton> {
    let (label, url) = (label.trim(), url.trim());
    (!label.is_empty() && valid_link(url)).then(|| LinkButton {
        label: label.chars().take(80).collect(),
        url: url.to_owned(),
    })
}

/// A link Discord accepts on a button: `https://`, no spaces, 512 at most.
pub fn valid_link(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() > "https://".len()
        && url.len() <= 512
        && !url.contains(char::is_whitespace)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Welcome {
    pub enabled: bool,
    pub channel: Option<String>,
    /// Placeholders: `{user}`, `{name}`, `{server}`, `{count}`.
    pub message: String,
    pub image: bool,
    pub auto_roles: Vec<String>,
    /// Private message sent to each new member (with safety tips).
    pub dm_enabled: bool,
    pub dm_text: String,
    /// Optional English version: the DM then has a language button.
    pub dm_text_en: String,
    /// Adds the anti-scam tips and the "turn off your DMs" picture.
    pub dm_safety: bool,
    pub dm_links: Vec<LinkButton>,
    /// Channels where a new member is mentioned, the mention being deleted
    /// after [`Welcome::ping_seconds`]: it draws their attention to those
    /// channels. Empty: off. Works even when the welcome message is off.
    pub ping_channels: Vec<String>,
    pub ping_seconds: u32,
    /// Opens a thread on each welcome message, for members to greet the
    /// newcomer there.
    pub thread: bool,
    /// Name of that thread. Placeholders: `{name}`, `{server}`.
    pub thread_name: String,
}

/// Most channels a new member can be mentioned in.
pub const MAX_PING_CHANNELS: usize = 10;

impl Default for Welcome {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            message: "Welcome {user} to **{server}**! You are member #{count}.".into(),
            image: true,
            auto_roles: Vec::new(),
            ping_channels: Vec::new(),
            ping_seconds: 3,
            dm_enabled: false,
            dm_text: "Welcome to **{server}**! Glad to have you with us.".into(),
            dm_text_en: String::new(),
            dm_safety: true,
            dm_links: Vec::new(),
            thread: false,
            thread_name: "Welcome {name}!".into(),
        }
    }
}

/// The rules message and the verification. The Verify button goes under the
/// rules when both share a channel (or no verification channel is chosen),
/// and in its own message in the verification channel otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// The rules message is posted.
    pub enabled: bool,
    pub channel: Option<String>,
    pub title: String,
    pub text: String,
    /// Verification is on. `None` only in files written before rules and
    /// verification were split; `sanitize` then derives it.
    #[serde(default)]
    pub verify_enabled: Option<bool>,
    /// Channel of the verification message; `None`: under the rules.
    pub verify_channel: Option<String>,
    pub verify_title: String,
    pub verify_text: String,
    /// One of [`VERIFY_MODES`] (`none` is stored as verification off).
    pub verification: String,
    pub verified_role: Option<String>,
    /// Role taken away once verified, e.g. an "Unverified" role.
    pub remove_role: Option<String>,
    /// Look of the rules message.
    pub look: Look,
    /// Look of the verification message, when it has its own channel.
    pub verify_look: Look,
    /// One of [`CAPTCHA_STYLES`], for the `activity` and `web` modes.
    pub captcha_style: String,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            title: "Server rules".into(),
            text: "1. Be respectful to everyone.\n2. No spam or self-promotion.\n\
                   3. Follow Discord's Terms of Service."
                .into(),
            verify_enabled: Some(false),
            verify_channel: None,
            verify_title: "Verification".into(),
            verify_text: "Click the button below to get access to the server.".into(),
            verification: "button".into(),
            verified_role: None,
            remove_role: None,
            look: Look::default(),
            verify_look: Look::default(),
            captcha_style: "text".into(),
        }
    }
}

impl Rules {
    /// Is the verification on?
    pub fn verifying(&self) -> bool {
        self.verify_enabled == Some(true)
    }

    /// Does the Verify button go under the rules message?
    pub fn verify_under_rules(&self) -> bool {
        self.verifying()
            && self.enabled
            && self.channel.is_some()
            && (self.verify_channel.is_none() || self.verify_channel == self.channel)
    }

    /// Channel of a separate verification message, if there is one.
    pub fn verify_message_channel(&self) -> Option<&str> {
        self.verify_channel
            .as_deref()
            .filter(|_| self.verifying() && !self.verify_under_rules())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tickets {
    pub enabled: bool,
    pub panel_channel: Option<String>,
    /// Category the ticket channels are created in.
    pub category: Option<String>,
    pub staff_roles: Vec<String>,
    /// Where transcripts of closed tickets are sent.
    pub log_channel: Option<String>,
    pub title: String,
    pub text: String,
    /// Optional topics offered in a menu when opening a ticket.
    pub topics: Vec<String>,
    pub max_open: u32,
    pub look: Look,
    /// A form before the ticket opens, with questions chosen from the
    /// topic: a bug (steps, what happened, expected, every time, crash
    /// code), an idea (the idea, why, how) or a single question.
    pub questions: bool,
    /// Topics answered with a link instead of a ticket (a bug report sent
    /// to a bug tracker), with a button to open the ticket anyway.
    pub redirects: Vec<TicketRedirect>,
    /// Members pick how important their ticket is (low to urgent) from a
    /// menu in the ticket; the color of the ticket follows it.
    pub priority: bool,
    /// A banner drawn by the bot at the top of every ticket's first
    /// message: the ticket number, its topic and its priority.
    pub intro_banner: bool,
    /// Picture (`https://`) at the top of every ticket's first message.
    pub image: String,
    /// Picture (`https://`) shown above the panel, in its own block.
    pub panel_image: String,
    /// First words in a new ticket; `{user}` mentions the member. Empty:
    /// a default sentence.
    pub greeting: String,
}

/// How important a ticket is, as the member picked it.
pub const TICKET_PRIORITIES: [(&str, &str, &str, u32); 4] = [
    // (emoji, English, French, color)
    ("🟢", "Low", "Faible", 0x3ECF8E),
    ("🟡", "Normal", "Normale", 0xF5C542),
    ("🟠", "High", "Haute", 0xF5A524),
    ("🔴", "Urgent", "Urgente", 0xFF5C5C),
];

/// The priority of new tickets (Normal).
pub const DEFAULT_PRIORITY: usize = 1;

/// Most topics answered with a link.
pub const MAX_TICKET_REDIRECTS: usize = 5;

/// A topic answered with a link: when the topic chosen contains `topic`
/// (any case), the member gets `text` and a button to `url`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TicketRedirect {
    pub topic: String,
    pub url: String,
    /// Empty: a default sentence with the link.
    pub text: String,
}

impl Tickets {
    /// The redirect for a topic, if one matches.
    pub fn redirect_for(&self, topic: &str) -> Option<&TicketRedirect> {
        let topic = topic.to_lowercase();
        if topic.is_empty() {
            return None;
        }
        self.redirects
            .iter()
            .find(|r| topic.contains(&r.topic.to_lowercase()))
    }
}

/// `bug | https://example.com/bugs | Message` (the message is optional).
pub fn parse_ticket_redirect(line: &str) -> Option<TicketRedirect> {
    let mut parts = line.splitn(3, '|');
    let topic = parts.next()?;
    let url = parts.next()?;
    ticket_redirect(topic, url, parts.next().unwrap_or_default())
}

/// A topic answered with a link, from its fields; `None` when the topic is
/// empty or the link is not `https://`.
pub fn ticket_redirect(topic: &str, url: &str, text: &str) -> Option<TicketRedirect> {
    let (topic, url, text) = (topic.trim(), url.trim(), text.trim());
    (!topic.is_empty() && valid_link(url)).then(|| TicketRedirect {
        topic: topic.chars().take(80).collect(),
        url: url.to_owned(),
        text: text.chars().take(1000).collect(),
    })
}

/// A message gathering every useful link (website, downloads, socials),
/// grouped in sections, kept up to date in a channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resources {
    pub enabled: bool,
    pub channel: Option<String>,
    pub title: String,
    pub text: String,
    /// Picture (`https://`) at the top of the message.
    pub image: String,
    /// Small text at the bottom.
    pub footer: String,
    pub links: Vec<ResourceLink>,
    pub look: Look,
}

impl Default for Resources {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            title: "Resources".into(),
            text: "Every official link in one place.".into(),
            image: String::new(),
            footer: String::new(),
            links: Vec::new(),
            look: Look::default(),
        }
    }
}

/// One link of the resources message. With a description it gets its own
/// line and a button on the right; without one, it is a button among the
/// others at the end of its section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceLink {
    /// Section title ("Play now"); links of a section are shown together.
    pub section: String,
    pub label: String,
    pub description: String,
    /// Text of the button; empty: "Open".
    pub button: String,
    pub url: String,
}

/// Most links of the resources message.
pub const MAX_RESOURCE_LINKS: usize = 20;
/// Discord shows at most 40 components in a message.
pub const MAX_MESSAGE_COMPONENTS: usize = 40;

impl Resources {
    /// The links grouped by section, in the order of their first link.
    pub fn sections(&self) -> Vec<(&str, Vec<&ResourceLink>)> {
        let mut sections: Vec<(&str, Vec<&ResourceLink>)> = Vec::new();
        for link in &self.links {
            match sections.iter_mut().find(|(name, _)| *name == link.section) {
                Some((_, links)) => links.push(link),
                None => sections.push((&link.section, vec![link])),
            }
        }
        sections
    }

    /// Components Discord counts for this message (see the bot's layout).
    pub fn components(&self) -> usize {
        // Container, title and text (the banner's picture), footer
        // (separator and text).
        let mut count = 2 + usize::from(!self.image.is_empty() || self.look.banner);
        if !self.footer.is_empty() {
            count += 2;
        }
        for (name, links) in self.sections() {
            count += 1 + usize::from(!name.is_empty());
            let lines = links.iter().filter(|l| !l.description.is_empty()).count();
            let buttons = links.len() - lines;
            count += lines * 3 + buttons + buttons.div_ceil(5);
        }
        count
    }
}

/// A resource link from its fields; `None` without a name or a valid link.
pub fn resource_link(
    section: &str,
    label: &str,
    description: &str,
    button: &str,
    url: &str,
) -> Option<ResourceLink> {
    let (label, url) = (label.trim(), url.trim());
    (!label.is_empty() && valid_link(url)).then(|| ResourceLink {
        section: section.trim().chars().take(80).collect(),
        label: label.chars().take(80).collect(),
        description: description.trim().chars().take(200).collect(),
        button: button.trim().chars().take(40).collect(),
        url: url.to_owned(),
    })
}

/// An automatic answer under every new post of the chosen forum channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForumReply {
    pub enabled: bool,
    /// Forum channels; empty: every forum of the server.
    pub channels: Vec<String>,
    /// Placeholders: `{user}` mentions the author, `{title}`, `{server}`.
    pub message: String,
    /// Link buttons under the answer.
    pub buttons: Vec<LinkButton>,
}

impl Default for ForumReply {
    fn default() -> Self {
        Self {
            enabled: false,
            channels: Vec::new(),
            message: "Thanks {user} for your post! The team will look at it soon.".into(),
            buttons: Vec::new(),
        }
    }
}

/// Most forum channels picked for the automatic answer.
pub const MAX_FORUM_CHANNELS: usize = 25;
/// Most link buttons under the forum answer (one Discord row).
pub const MAX_FORUM_BUTTONS: usize = 5;

impl Default for Tickets {
    fn default() -> Self {
        Self {
            enabled: false,
            panel_channel: None,
            category: None,
            staff_roles: Vec::new(),
            log_channel: None,
            title: "Support".into(),
            text: "Need help? Open a ticket and the staff will answer you in a private channel."
                .into(),
            topics: Vec::new(),
            max_open: 1,
            look: Look::default(),
            questions: false,
            redirects: Vec::new(),
            priority: true,
            intro_banner: false,
            image: String::new(),
            panel_image: String::new(),
            greeting: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reward {
    pub level: u32,
    pub role: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Xp {
    pub enabled: bool,
    pub min_xp: u32,
    pub max_xp: u32,
    pub cooldown_secs: u32,
    /// One of [`ANNOUNCE_MODES`]: where level-ups are announced.
    pub announce: String,
    pub announce_channel: Option<String>,
    pub ignored_channels: Vec<String>,
    pub rewards: Vec<Reward>,
}

impl Default for Xp {
    fn default() -> Self {
        Self {
            enabled: false,
            min_xp: 15,
            max_xp: 25,
            cooldown_secs: 60,
            announce: "same".into(),
            announce_channel: None,
            ignored_channels: Vec::new(),
            rewards: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Logs {
    pub enabled: bool,
    pub channel: Option<String>,
    pub message_delete: bool,
    pub message_edit: bool,
    pub channels: bool,
    pub members: bool,
    pub moderation: bool,
}

impl Default for Logs {
    fn default() -> Self {
        Self {
            enabled: false,
            channel: None,
            message_delete: true,
            message_edit: true,
            channels: true,
            members: true,
            moderation: true,
        }
    }
}

fn clean_ids(ids: &mut Vec<String>) {
    ids.iter_mut().for_each(|id| *id = id.trim().to_owned());
    ids.retain(|id| is_snowflake(id));
    ids.sort();
    ids.dedup();
    ids.truncate(MAX_IDS);
}

fn clean_id(id: &mut Option<String>) {
    *id = id
        .take()
        .map(|v| v.trim().to_owned())
        .filter(|v| is_snowflake(v));
}

fn clean_text(text: &mut String, max: usize, fallback: &str) {
    let trimmed: String = text.trim().chars().take(max).collect();
    *text = if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    };
}

/// Keeps an https link, empties anything else.
fn clean_url(url: &mut String) {
    let trimmed = url.trim();
    let ok = trimmed.starts_with("https://")
        && trimmed.len() <= 300
        && !trimmed.contains(char::is_whitespace);
    *url = if ok {
        trimmed.to_owned()
    } else {
        String::new()
    };
}

fn clean_repo(repo: &mut String) {
    *repo = normalize_repo(repo).unwrap_or_default();
}

fn clean_choice(value: &mut String, allowed: &[&str], fallback: &str) {
    if !allowed.contains(&value.as_str()) {
        *value = fallback.to_owned();
    }
}

impl GuildConfig {
    /// Brings any input (dashboard form, hand-edited file) back into valid
    /// bounds: bad ids are dropped, texts truncated, numbers clamped.
    pub fn sanitize(&mut self) {
        clean_ids(&mut self.admins.users);
        clean_ids(&mut self.admins.roles);

        clean_ids(&mut self.lock_url.exempt_roles);
        clean_ids(&mut self.lock_url.exempt_channels);
        let domains = &mut self.lock_url.allowed_domains;
        domains.iter_mut().for_each(|d| *d = normalize_domain(d));
        domains.retain(|d| is_domain(d));
        domains.sort();
        domains.dedup();
        domains.truncate(MAX_IDS);

        let defaults = Self::default();
        clean_id(&mut self.welcome.channel);
        clean_text(
            &mut self.welcome.message,
            MAX_TEXT,
            &defaults.welcome.message,
        );
        clean_ids(&mut self.welcome.auto_roles);
        clean_ids(&mut self.welcome.ping_channels);
        self.welcome.ping_channels.truncate(MAX_PING_CHANNELS);
        self.welcome.ping_seconds = self.welcome.ping_seconds.clamp(1, 60);
        let defaults_welcome = Welcome::default();
        clean_text(
            &mut self.welcome.thread_name,
            100,
            &defaults_welcome.thread_name,
        );
        clean_ids(&mut self.forum.channels);
        self.forum.channels.truncate(MAX_FORUM_CHANNELS);
        clean_text(
            &mut self.forum.message,
            MAX_TEXT,
            &ForumReply::default().message,
        );
        self.forum.buttons = std::mem::take(&mut self.forum.buttons)
            .iter()
            .filter_map(|button| link_button(&button.label, &button.url))
            .take(MAX_FORUM_BUTTONS)
            .collect();

        clean_id(&mut self.rules.channel);
        clean_id(&mut self.rules.verified_role);
        clean_id(&mut self.rules.remove_role);
        // Giving and removing the same role would undo the verification.
        if self.rules.remove_role == self.rules.verified_role {
            self.rules.remove_role = None;
        }
        clean_text(&mut self.rules.title, MAX_TITLE, &defaults.rules.title);
        clean_text(&mut self.rules.text, MAX_TEXT, &defaults.rules.text);
        clean_choice(&mut self.rules.verification, VERIFY_MODES, "button");
        let rules = &mut self.rules;
        // Older files: the verification was on with the rules panel.
        let on = rules
            .verify_enabled
            .unwrap_or(rules.enabled && rules.verification != "none");
        rules.verify_enabled = Some(on && rules.verification != "none");
        if rules.verification == "none" {
            rules.verification = "button".into();
        }
        clean_id(&mut rules.verify_channel);
        clean_text(
            &mut rules.verify_title,
            MAX_TITLE,
            &defaults.rules.verify_title,
        );
        clean_text(
            &mut rules.verify_text,
            MAX_TEXT,
            &defaults.rules.verify_text,
        );
        clean_choice(&mut self.rules.captcha_style, CAPTCHA_STYLES, "text");

        clean_id(&mut self.tickets.panel_channel);
        clean_id(&mut self.tickets.category);
        clean_id(&mut self.tickets.log_channel);
        clean_ids(&mut self.tickets.staff_roles);
        self.tickets.redirects = std::mem::take(&mut self.tickets.redirects)
            .into_iter()
            .filter_map(|r| ticket_redirect(&r.topic, &r.url, &r.text))
            .take(MAX_TICKET_REDIRECTS)
            .collect();
        clean_text(&mut self.tickets.title, MAX_TITLE, &defaults.tickets.title);
        clean_text(&mut self.tickets.text, MAX_TEXT, &defaults.tickets.text);
        let topics = &mut self.tickets.topics;
        topics
            .iter_mut()
            .for_each(|t| *t = t.trim().chars().take(MAX_TITLE).collect());
        topics.retain(|t| !t.is_empty());
        topics.dedup();
        topics.truncate(MAX_TOPICS);
        self.tickets.max_open = self.tickets.max_open.clamp(1, 5);
        clean_url(&mut self.tickets.image);
        clean_url(&mut self.tickets.panel_image);
        self.tickets.greeting = self
            .tickets
            .greeting
            .trim()
            .chars()
            .take(MAX_TEXT)
            .collect();

        let resources = &mut self.resources;
        clean_id(&mut resources.channel);
        clean_text(&mut resources.title, MAX_TITLE, &Resources::default().title);
        resources.text = resources.text.trim().chars().take(MAX_TEXT).collect();
        resources.footer = resources.footer.trim().chars().take(300).collect();
        clean_url(&mut resources.image);
        resources.look.sanitize();
        resources.links = std::mem::take(&mut resources.links)
            .iter()
            .filter_map(|l| resource_link(&l.section, &l.label, &l.description, &l.button, &l.url))
            .take(MAX_RESOURCE_LINKS)
            .collect();
        while resources.components() > MAX_MESSAGE_COMPONENTS {
            resources.links.pop();
        }

        self.xp.min_xp = self.xp.min_xp.clamp(1, 500);
        self.xp.max_xp = self.xp.max_xp.clamp(self.xp.min_xp, 500);
        self.xp.cooldown_secs = self.xp.cooldown_secs.min(3600);
        clean_choice(&mut self.xp.announce, ANNOUNCE_MODES, "same");
        clean_id(&mut self.xp.announce_channel);
        clean_ids(&mut self.xp.ignored_channels);
        let rewards = &mut self.xp.rewards;
        rewards.retain(|r| (1..=500).contains(&r.level) && is_snowflake(&r.role));
        rewards.sort_by_key(|r| r.level);
        rewards.dedup_by_key(|r| r.level);
        rewards.truncate(MAX_REWARDS);

        clean_id(&mut self.logs.channel);

        let welcome = &mut self.welcome;
        clean_text(&mut welcome.dm_text, MAX_TEXT, &defaults.welcome.dm_text);
        welcome.dm_text_en = welcome.dm_text_en.trim().chars().take(MAX_TEXT).collect();
        welcome
            .dm_links
            .retain(|link| parse_link_button(&format!("{}|{}", link.label, link.url)).is_some());
        welcome.dm_links.truncate(MAX_DM_LINKS);

        let links = &mut self.lock_url;
        clean_choice(&mut links.scope, LINK_SCOPES, "all");
        clean_ids(&mut links.channels);
        clean_ids(&mut links.x_blocked_channels);
        clean_id(&mut links.review_channel);
        links.timeout_secs = links.timeout_secs.min(3600);

        clean_id(&mut self.anti_scam.staff_channel);

        let panel = &mut self.role_panel;
        clean_id(&mut panel.channel);
        clean_text(&mut panel.title, MAX_TITLE, &defaults.role_panel.title);
        panel
            .buttons
            .retain(|b| is_snowflake(&b.role) && !b.label.trim().is_empty());
        for button in &mut panel.buttons {
            button.label = button.label.trim().chars().take(80).collect();
            button.emoji = button.emoji.trim().chars().take(8).collect();
            button.description = button.description.trim().chars().take(200).collect();
        }
        panel.buttons.dedup_by(|a, b| a.role == b.role);
        panel.buttons.truncate(MAX_ROLE_BUTTONS);

        let assistant = &mut self.assistant;
        assistant.context = assistant.context.trim().chars().take(MAX_CONTEXT).collect();
        clean_ids(&mut assistant.channels);
        assistant.max_length = assistant.max_length.clamp(50, 2000);
        assistant.cooldown_secs = assistant.cooldown_secs.clamp(1, 600);

        let twitch = &mut self.twitch;
        clean_id(&mut twitch.channel);
        clean_id(&mut twitch.role);
        for login in &mut twitch.logins {
            *login = login
                .trim()
                .trim_start_matches("https://twitch.tv/")
                .trim_start_matches("https://www.twitch.tv/")
                .to_lowercase();
        }
        twitch.logins.retain(|login| {
            (3..=25).contains(&login.len())
                && login
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
        twitch.logins.sort();
        twitch.logins.dedup();
        twitch.logins.truncate(MAX_TWITCH_LOGINS);

        let reminders = &mut self.reminders;
        clean_id(&mut reminders.channel_fr);
        clean_id(&mut reminders.channel_en);
        reminders.interval_hours = reminders.interval_hours.clamp(6, 24 * 14);

        self.automod.sanitize();
        self.anti_scam.ca_min_days = self.anti_scam.ca_min_days.clamp(1, 90);
        self.anti_scam.ca_timeout_secs = self.anti_scam.ca_timeout_secs.min(86_400);
        self.rules.look.sanitize();
        self.rules.verify_look.sanitize();
        self.tickets.look.sanitize();
        self.style.color = parse_color(&self.style.color).unwrap_or_default();
        self.role_panel.look.sanitize();
        self.releases.look.sanitize();
        self.todo.look.sanitize();
        clean_id(&mut self.todo.channel);
        clean_ids(&mut self.todo.staff_roles);
        clean_text(&mut self.todo.title, MAX_TITLE, &defaults.todo.title);
        self.todo.text = self.todo.text.trim().chars().take(MAX_TEXT).collect();
        self.github.color = parse_color(&self.github.color).unwrap_or_default();

        let releases = &mut self.releases;
        clean_id(&mut releases.channel);
        clean_id(&mut releases.role);
        clean_repo(&mut releases.repo);
        clean_url(&mut releases.download_url);
        clean_url(&mut releases.website);
        for alert in &mut releases.alerts {
            clean_id(&mut alert.channel);
            clean_id(&mut alert.role);
            clean_repo(&mut alert.repo);
            clean_url(&mut alert.download_url);
        }
        releases.alerts.retain(|alert| !alert.repo.is_empty());
        releases.alerts.truncate(MAX_RELEASE_ALERTS);

        let github = &mut self.github;
        clean_id(&mut github.channel);
        let mut repos: Vec<String> = Vec::new();
        for repo in github.repos.iter().filter_map(|repo| normalize_repo(repo)) {
            if !repos.contains(&repo) {
                repos.push(repo);
            }
        }
        repos.truncate(MAX_REPOS);
        github.repos = repos;
        github
            .events
            .retain(|event| GITHUB_EVENTS.contains(&event.as_str()));
        github.events.sort();
        github.events.dedup();

        let status = &mut self.status;
        clean_id(&mut status.channel);
        status
            .sites
            .retain(|site| parse_status_site(&format!("{}|{}", site.name, site.url)).is_some());
        status.sites.truncate(MAX_STATUS_SITES);
        clean_repo(&mut status.repo);
        let players = status.players_url.trim();
        status.players_url = if (players.starts_with("https://") || players.starts_with("http://"))
            && players.len() <= 300
            && !players.contains(char::is_whitespace)
        {
            players.to_owned()
        } else {
            String::new()
        };

        // Settings from before game servers: the Minecraft server becomes
        // the first one.
        let legacy = std::mem::take(&mut self.minecraft);
        if self.games.servers.is_empty() && !legacy.address.trim().is_empty() {
            self.games.enabled = legacy.enabled;
            self.games.servers.push(GameServer {
                kind: GameKind::Minecraft,
                address: legacy.address,
                name: legacy.name,
                description: legacy.description,
                show_players: legacy.show_players,
                channel: legacy.channel,
                map: String::new(),
            });
        }
        self.games.servers.truncate(MAX_GAME_SERVERS);
        for server in &mut self.games.servers {
            clean_id(&mut server.channel);
            server.address = server
                .address
                .trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'))
                .take(120)
                .collect();
            clean_text(
                &mut server.name,
                MAX_TITLE,
                &GameServer::default_name(server.kind),
            );
            server.description = server.description.trim().chars().take(MAX_TEXT).collect();
            server.map = server.map.trim().chars().take(512).collect();
        }
        self.games
            .servers
            .retain(|server| !server.address.is_empty());
    }

    pub fn path(bot_dir: &Path, guild_id: &str) -> PathBuf {
        bot_dir.join(DIR_NAME).join(format!("{guild_id}.json"))
    }

    /// Loads a server's configuration; defaults when it has none yet.
    pub fn load(bot_dir: &Path, guild_id: &str) -> io::Result<Self> {
        if !is_snowflake(guild_id) {
            return Err(io::Error::other("invalid guild id"));
        }
        match fs::read_to_string(Self::path(bot_dir, guild_id)) {
            Ok(raw) => {
                let mut config: Self = serde_json::from_str(&raw).map_err(io::Error::other)?;
                config.sanitize();
                Ok(config)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// Sanitizes then writes atomically (temp file + rename).
    pub fn save(&mut self, bot_dir: &Path, guild_id: &str) -> io::Result<()> {
        if !is_snowflake(guild_id) {
            return Err(io::Error::other("invalid guild id"));
        }
        self.sanitize();
        let dir = bot_dir.join(DIR_NAME);
        fs::create_dir_all(&dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{guild_id}.json.tmp"));
        fs::write(&tmp, json + "\n")?;
        fs::rename(&tmp, Self::path(bot_dir, guild_id))
    }
}

/// `https://www.YouTube.com/watch` -> `youtube.com`.
pub fn normalize_domain(input: &str) -> String {
    let s = input.trim().to_lowercase();
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(&s);
    let s = s.split(['/', '?', '#', ':']).next().unwrap_or("");
    s.strip_prefix("www.").unwrap_or(s).to_owned()
}

fn is_domain(s: &str) -> bool {
    s.len() <= 100
        && s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_partial_files_get_defaults() {
        let config: GuildConfig = serde_json::from_str(r#"{"xp":{"enabled":true}}"#).unwrap();
        assert!(config.xp.enabled);
        assert_eq!(config.xp.max_xp, 25);
        assert_eq!(config.rules.verification, "button");
        assert!(config.welcome.image);
    }

    #[test]
    fn sanitize_drops_bad_input() {
        let mut c = GuildConfig::default();
        c.admins.users = vec![
            " 175928847299117063 ".into(),
            "abc".into(),
            "175928847299117063".into(),
        ];
        c.welcome.channel = Some("../etc".into());
        c.rules.verification = "magic".into();
        c.rules.title = "   ".into();
        c.lock_url.allowed_domains =
            vec!["https://www.YouTube.com/watch?v=1".into(), "nope".into()];
        c.xp.min_xp = 300;
        c.xp.max_xp = 5;
        c.xp.rewards = vec![
            Reward {
                level: 10,
                role: "175928847299117063".into(),
            },
            Reward {
                level: 0,
                role: "175928847299117063".into(),
            },
            Reward {
                level: 5,
                role: "x".into(),
            },
        ];
        c.tickets.max_open = 99;
        c.welcome.ping_seconds = 0;
        c.welcome.ping_channels = (0..20).map(|i| format!("1759288472991170{i:02}")).collect();
        c.rules.verified_role = Some("175928847299117063".into());
        c.rules.remove_role = Some("175928847299117063".into());
        c.sanitize();

        assert_eq!(c.admins.users, vec!["175928847299117063"]);
        assert_eq!(c.welcome.channel, None);
        assert_eq!(c.rules.verification, "button");
        assert!(!c.rules.verifying());
        assert_eq!(c.rules.title, "Server rules");
        assert_eq!(c.lock_url.allowed_domains, vec!["youtube.com"]);
        assert_eq!((c.xp.min_xp, c.xp.max_xp), (300, 300));
        assert_eq!(c.xp.rewards.len(), 1);
        assert_eq!(c.tickets.max_open, 5);
        assert_eq!(c.welcome.ping_seconds, 1);
        assert_eq!(c.welcome.ping_channels.len(), MAX_PING_CHANNELS);
        assert!(c.rules.verified_role.is_some());
        assert_eq!(c.rules.remove_role, None);
    }

    #[test]
    fn rules_and_verification_split() {
        let channel = |n: u8| Some(format!("17592884729911706{n}"));
        // Before the split: verification followed the rules panel.
        let old =
            r#"{"rules":{"enabled":true,"channel":"175928847299117061","verification":"captcha"}}"#;
        let mut c: GuildConfig = serde_json::from_str(old).unwrap();
        c.sanitize();
        assert!(c.rules.verifying() && c.rules.verify_under_rules());
        assert_eq!(c.rules.verify_message_channel(), None);
        let old = r#"{"rules":{"enabled":true,"verification":"none"}}"#;
        let mut c: GuildConfig = serde_json::from_str(old).unwrap();
        c.sanitize();
        assert!(!c.rules.verifying());
        assert_eq!(c.rules.verification, "button");

        let mut r = Rules {
            channel: channel(1),
            verify_enabled: Some(true),
            verify_channel: channel(2),
            enabled: true,
            ..Rules::default()
        };
        assert!(!r.verify_under_rules());
        assert_eq!(r.verify_message_channel(), channel(2).as_deref());
        // Rules off: verification alone.
        r.enabled = false;
        assert_eq!(r.verify_message_channel(), channel(2).as_deref());
        // Same channel: one message.
        r.enabled = true;
        r.verify_channel = channel(1);
        assert!(r.verify_under_rules());
        assert_eq!(r.verify_message_channel(), None);
        r.verify_enabled = Some(false);
        assert!(!r.verify_under_rules());
    }

    #[test]
    fn new_sections_are_bounded() {
        let mut c = GuildConfig::default();
        c.twitch.logins = vec![
            " https://twitch.tv/DH_Trenches ".into(),
            "a".into(),
            "bad name".into(),
        ];
        c.role_panel.buttons = vec![
            RoleButton {
                role: "175928847299117063".into(),
                label: " FR ".into(),
                emoji: "🇫🇷".into(),
                description: String::new(),
            },
            RoleButton {
                role: "nope".into(),
                label: "x".into(),
                emoji: String::new(),
                description: String::new(),
            },
        ];
        c.lock_url.scope = "weird".into();
        c.assistant.max_length = 1;
        c.reminders.interval_hours = 1;
        c.sanitize();
        assert_eq!(c.twitch.logins, vec!["dh_trenches"]);
        assert_eq!(c.role_panel.buttons.len(), 1);
        assert_eq!(c.role_panel.buttons[0].label, "FR");
        assert_eq!(c.lock_url.scope, "all");
        assert_eq!(c.assistant.max_length, 50);
        assert_eq!(c.reminders.interval_hours, 6);
        assert!(parse_link_button("Axiom | https://axiom.trade/@x").is_some());
        assert!(parse_link_button("Bad | http://x.com").is_none());
        assert!(parse_link_button("no url").is_none());
    }

    #[test]
    fn integrations_are_bounded() {
        assert_eq!(
            normalize_repo("https://github.com/Misty-MC/Misty.git").as_deref(),
            Some("Misty-MC/Misty")
        );
        assert_eq!(
            normalize_repo("Misty-MC/Misty-Web").as_deref(),
            Some("Misty-MC/Misty-Web")
        );
        assert!(normalize_repo("nope").is_none() && normalize_repo("a/b/c").is_none());
        let site = parse_status_site("Site = https://misty-launcher.online/").unwrap();
        assert_eq!(site.name, "Site");
        assert!(parse_status_site("Bad | ftp://x").is_none());

        let mut c = GuildConfig::default();
        c.github.repos = vec![
            "Misty-MC/Misty".into(),
            "bad".into(),
            "Misty-MC/Misty".into(),
        ];
        c.github.events = vec!["push".into(), "magic".into()];
        c.releases.repo = "https://github.com/Misty-MC/Misty".into();
        c.releases.download_url = "javascript:alert(1)".into();
        c.minecraft.address = " play.misty.fr:25565 <b> ".into();
        c.minecraft.enabled = true;
        c.sanitize();
        assert_eq!(c.github.repos, vec!["Misty-MC/Misty"]);
        assert_eq!(c.github.events, vec!["push"]);
        // Settings saved before line counts and threads existed get both.
        let old: GitHubFeed =
            serde_json::from_str(r#"{"enabled":true,"repos":["a/b"],"events":["push"]}"#).unwrap();
        assert!(old.stats && old.threads);
        assert_eq!(c.releases.repo, "Misty-MC/Misty");
        assert_eq!(c.releases.download_url, "");
        c.tickets.redirects = vec![
            TicketRedirect {
                topic: "Bug".into(),
                url: "https://mistly.cc/bugs".into(),
                text: String::new(),
            },
            TicketRedirect {
                topic: "x".into(),
                url: "javascript:1".into(),
                text: String::new(),
            },
        ];
        c.welcome.thread_name = "  ".into();
        c.sanitize();
        assert_eq!(c.tickets.redirects.len(), 1);
        assert_eq!(
            c.tickets.redirect_for("Bug report").unwrap().url,
            "https://mistly.cc/bugs"
        );
        assert!(c.tickets.redirect_for("Question").is_none());
        assert!(c.tickets.redirect_for("").is_none());
        assert_eq!(c.welcome.thread_name, "Welcome {name}!");
        assert_eq!(
            parse_ticket_redirect("bug | https://mistly.cc/bugs | Use the bug page")
                .unwrap()
                .text,
            "Use the bug page"
        );
        assert_eq!(c.games.servers.len(), 1);
        assert!(c.games.enabled);
        assert_eq!(c.games.servers[0].address, "play.misty.fr:25565b");
        assert_eq!(c.games.servers[0].name, "Minecraft server");
        // Moved once: the old field is empty and not written any more.
        assert!(c.minecraft.address.is_empty());
        assert!(serde_json::to_value(&c).unwrap().get("minecraft").is_none());
        c.games.servers.push(GameServer {
            kind: GameKind::Rust,
            address: "rust.example.com:28017".into(),
            ..GameServer::default()
        });
        c.games.servers.push(GameServer::default());
        c.sanitize();
        assert_eq!(c.games.servers.len(), 2);
        assert_eq!(c.games.servers[1].name, "Rust server");
        let map = |text: &str| {
            GameServer {
                map: text.into(),
                ..GameServer::default()
            }
            .map_source()
        };
        assert_eq!(map(""), MapSource::Auto);
        assert_eq!(
            map("4250 1337"),
            MapSource::World {
                size: 4250,
                seed: 1337
            }
        );
        assert_eq!(
            map("https://rustmaps.com/map/3500_99?embed=1"),
            MapSource::World {
                size: 3500,
                seed: 99
            }
        );
        assert_eq!(
            map("https://example.com/map.png"),
            MapSource::Picture("https://example.com/map.png".into())
        );
        assert_eq!(map("12 34"), MapSource::Auto);
        assert_eq!(c.status.repo_or(&c.releases), "Misty-MC/Misty");

        c.releases.alerts = vec![
            ReleaseAlert {
                repo: "https://github.com/Misty-MC/Misty-Web".into(),
                channel: Some("175928847299117063".into()),
                ..Default::default()
            },
            ReleaseAlert::default(),
        ];
        c.sanitize();
        assert_eq!(c.releases.alerts.len(), 1);
        let all = c.releases.all_alerts();
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].repo, "Misty-MC/Misty-Web");
        assert_eq!(all[1].look, c.releases.look);
        assert!(all.iter().all(|alert| alert.alerts.is_empty()));
    }

    #[test]
    fn looks() {
        assert_eq!(parse_color("#6F9CFF").as_deref(), Some("#6f9cff"));
        assert_eq!(parse_color("abc").as_deref(), Some("#aabbcc"));
        assert_eq!(parse_color("#12345g"), None);
        assert_eq!(color_value("#6f9cff"), Some(0x6F9CFF));
        let mut c = GuildConfig::default();
        c.rules.look.color = "red".into();
        c.tickets.look.color = "#F5B14C".into();
        c.rules.look.subtitle = "x".repeat(500);
        c.sanitize();
        assert_eq!(c.rules.look.color, "");
        assert_eq!(c.tickets.look.color_or(0), 0xF5B14C);
        assert_eq!(c.rules.look.color_or(7), 7);
        assert_eq!(c.rules.look.subtitle.chars().count(), 120);
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("dc-core-guild-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let id = "175928847299117063";

        assert_eq!(GuildConfig::load(&dir, id).unwrap(), GuildConfig::default());
        let mut c = GuildConfig::default();
        c.logs.enabled = true;
        c.logs.channel = Some(id.into());
        c.save(&dir, id).unwrap();
        assert_eq!(GuildConfig::load(&dir, id).unwrap(), c);
        assert!(GuildConfig::load(&dir, "../x").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
