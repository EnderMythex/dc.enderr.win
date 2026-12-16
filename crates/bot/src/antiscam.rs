//! Automatic anti-scam checks on every message of a non-staff member (ported
//! from the Scanline bot):
//!
//! 1. Discord invite links, even disguised (`di\nsco\nrd。gg/x`): message
//!    deleted, author kicked (1 h timeout if the kick fails).
//! 2. Known scam texts: the "join an insider, text me" pitch (compared
//!    loosely with the known text), and the families seen since (insider
//!    calls "50x per trade, dm", "learn how to rug, reach out", fake remote
//!    moderator jobs paid by the hour, buying aged Phantom wallets):
//!    deleted, author banned.
//! 3. Pictures of "I make you rich, DM me" recruiting ads, read by Gemini:
//!    deleted, author banned; the staff gets the picture with an Unban button.
//!
//! 4. The same message posted in 3 channels or more within 15 minutes:
//!    every copy deleted, author timed out for a day.
//!
//! A ban falls back to a kick, then to the longest timeout (28 days). A
//! member banned in the last minute has their next messages deleted at once
//! (the same scam posted in several channels).

use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use dc_core::cards::Tone;
use futures_util::{StreamExt as _, stream::FuturesUnordered};
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use unicode_normalization::UnicodeNormalization as _;

use crate::{
    app::{App, iso8601, str_of},
    interactions::Ctx,
    logs,
    ui::{self, Msg},
};

pub const UNBAN_PREFIX: &str = "scam-unban:";
const BAN_PURGE_SECONDS: u64 = 3600;
const MAX_TIMEOUT_SECS: i64 = 28 * 86_400;
const SCANNED_TYPES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/heic",
    "image/heif",
];
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_SIDE: u64 = 1280;
const MAX_HASHES: usize = 10_000;
const RECENT_BAN: Duration = Duration::from_secs(60);

/// What the anti-scam remembers between messages.
#[derive(Default)]
pub struct Memory {
    recently_banned: Mutex<HashMap<(String, String), Instant>>,
    scam_images: Mutex<HashSet<[u8; 32]>>,
    safe_images: Mutex<HashSet<[u8; 32]>>,
}

impl Memory {
    /// `false` when the member was already being banned.
    fn mark_banned(&self, guild: &str, user: &str) -> bool {
        let mut banned = self.recently_banned.lock().unwrap();
        banned.retain(|_, at| at.elapsed() < RECENT_BAN);
        banned
            .insert((guild.to_owned(), user.to_owned()), Instant::now())
            .is_none()
    }

    fn recently_banned(&self, guild: &str, user: &str) -> bool {
        self.recently_banned
            .lock()
            .unwrap()
            .get(&(guild.to_owned(), user.to_owned()))
            .is_some_and(|at| at.elapsed() < RECENT_BAN)
    }
}

fn remember(set: &Mutex<HashSet<[u8; 32]>>, hash: [u8; 32]) {
    let mut set = set.lock().unwrap();
    if set.len() >= MAX_HASHES {
        set.clear();
    }
    set.insert(hash);
}

// ---------------------------------------------------------------- invites

static INVITE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:https?://)?(?:www\.)?(?:discord\.gg|discord(?:app)?\.com/invite)/[a-z0-9-]+",
    )
    .unwrap()
});

fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}'
    )
}

/// Undoes the usual disguises: invisible characters, line breaks and
/// formatting inside the word, look-alike dots and letters.
fn unmask(content: &str) -> String {
    content
        .nfkc()
        .filter(|c| !is_invisible(*c))
        .map(|c| match c {
            '。' | '．' | '｡' => '.',
            'ɛ' | 'Ɛ' => 'e',
            'ı' => 'i',
            other => other,
        })
        .filter(|c| !c.is_whitespace() && !matches!(c, '>' | '*' | '_' | '~' | '`' | '|'))
        .collect()
}

pub fn has_invite(content: &str) -> bool {
    !content.is_empty() && (INVITE.is_match(content) || INVITE.is_match(&unmask(content)))
}

// ---------------------------------------------------------------- insider pitch

const INSIDER_REFERENCE: &str = "Anyone new to crypto and don't know how to trade I will suggest you to join an insider \
were you get early coins to Ape in and profit text me Note Only if you are serious and \
wanna get good at trading meme coins and being profitable";
const INSIDER_ANCHORS: [&str; 7] = [
    "new to crypto",
    "don't know how to trade",
    "insider",
    "early coins",
    "ape in",
    "text me",
    "get good at trading",
];
const EXACT_SCAMS: [&str; 1] = [
    "perso je grind encore pas mal les airdrops sur solana, mais comme dit plus haut c'est fini la meta farm sybil avec 30% du supply lol",
];

fn normalize(text: &str) -> String {
    let mapped: String = text
        .nfkd()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .flat_map(char::to_lowercase)
        .filter(|c| !is_invisible(*c))
        .map(|c| match c {
            '\'' | '’' | '‘' | '`' | '´' => '\'',
            c if c.is_ascii_lowercase() || c.is_ascii_digit() => c,
            _ => ' ',
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn words(normalized: &str) -> HashSet<String> {
    normalized
        .split(' ')
        .filter(|w| w.chars().count() > 2)
        .map(str::to_owned)
        .collect()
}

struct Reference {
    words: HashSet<String>,
    anchors: Vec<String>,
    exact: Vec<String>,
}

static REFERENCE: LazyLock<Reference> = LazyLock::new(|| Reference {
    words: words(&normalize(INSIDER_REFERENCE)),
    anchors: INSIDER_ANCHORS.iter().map(|p| normalize(p)).collect(),
    exact: EXACT_SCAMS.iter().map(|p| normalize(p)).collect(),
});

/// "DM me", "reach out", "send me a friend request", "contacte-moi"...
const CONTACT: &str = r"\b(?:dm|pm|mp|text|message|inbox|contact|hit|add)\s+me\b|\bdm\s*$|\bdm\s+(?:for|if|now|rn)\b|\breach\s+out\b|\bfriend\s+request\b|\bdemande\s+d\W?ami\b|\bcontacte[rz]?\s+moi\b|\bme\s+contacter\b|\b(?:ecris|envoie)\s+moi\b|\bsend\s+me\s+an?\s+(?:dm|pm|message|text)\b|\bdms?\s+(?:are\s+|is\s+)?(?:wide\s+)?open\b|\bask\s+me\s+how\b|\b(?:viens|passe|ecris|parle)\s+(?:moi\s+)?en\s+(?:dm|mp|prive)\b";

/// Scam families: a message is one when every pattern of a family matches
/// (on the normalized text). Each pattern alone is a normal sentence; all of
/// them together are the pitch.
const FAMILIES: [&[&str]; 7] = [
    // Insider / calls / "learn how to rug" recruiting.
    &[
        CONTACT,
        r"\binsiders?\s+(?:info|infos|calls?|group|groups|community|channel|access)\b|\b(?:join|joining)\s+(?:(?:a|an|my|our|the)\s+)?(?:(?:good|private|vip|best)\s+)?insiders?\b|\b(?:private|vip|premium|paid)\s+(?:calls?|signals?|group)\b|\blearn\s+(?:how\s+)?to\s+rug\b|\bnot\s+asking\s+for\s+(?:sol|money|anything)\b",
        r"\b(?:new|beginners?|newbies?)\b.{0,30}\b(?:meme\s*coins?|crypto|trading|trade)\b|\b(?:meme\s*coins?|crypto)\s+(?:beginners?|newbies?)\b|\bmake\s+(?:a\s+)?(?:profits?|money|gains)\b|\b\d{2,4}\s*x\b|\bper\s+trade\b|\bif\s+you\s+want\b|\bwant\s+to\s+(?:learn|make|earn)\b",
    ],
    // Fake remote job ("moderator of the discord game server, $15-20 per hour").
    &[
        CONTACT,
        r"\b(?:remote\s+(?:work|job)|work\s+from\s+home|travail\s+a\s+distance|teletravail|job\s+offer|offre\s+d\W?emploi)\b",
        r"\b(?:per|an|a)\s+(?:hour|day|week)\b|\bhourly\b|\bde\s+l\W?heure\b|\bpar\s+(?:heure|jour|semaine)\b|\b(?:payments?|paid)\s+(?:every|each|daily)\b|\bpaiements?\s+tous\b",
    ],
    // "Join the discord in my bio" to pump coins together.
    &[
        r"\b(?:link|discord|telegram|tg|server|group|channel)\s+(?:is\s+)?in\s+(?:my\s+)?bio\b|\b(?:check|see)\s+(?:out\s+)?my\s+bio\b",
        r"\b(?:pump|launch|snip\w*)\s+(?:and\s+\w+\s+)?(?:meme\s*)?coins?\b|\bcommunity\s+pools?\b|\binsiders?\b|\b(?:calls|signals)\b|\bmeme\s*coins?\b|\b\d{2,4}\s*x\b",
    ],
    // "I'll help the first 20 people earn $40k within 72 hours, reimburse me 10%".
    &[
        CONTACT,
        r"\b(?:earn|earning|make|making|get|getting)\s+(?:\w+\s+){0,3}?\d+\s*k?\b(?:\s+\w+){0,4}?\s+(?:within|in)\s+(?:\d+\s*(?:hours?|hrs?|h|days?)|a\s+(?:day|week))",
        r"\breimburse\w*\b|\b(?:of|from)\s+(?:your|the)\s+profits?\b|\bfirst\s+\d+\s+(?:people|persons|members)\b|\bask\s+me\s+how\b",
    ],
    // Buying aged wallets ("Phantom wallet with a history, 3-4 SOL", "I will
    // pay 3 solana for an old empty Phantom wallet with dead coins").
    &[
        r"\b(?:purchas\w*|buy\w*|acheter|achete|rachete|get\s+me|sell\s+me|cherche)\s+(?:\w+\s+){0,4}?(?:wallets?|accounts?|portefeuilles?|comptes?)\b",
        r"\b(?:base\s+price|offering|valuation|negotiat\w*|je\s+(?:paie|propose))\b|\b\d+(?:\s+\d+)?\s+(?:sol|solana)\s+for\b|\b(?:pay|paying|give|giving)\s+(?:you\s+|u\s+)?\d+(?:\s+\d+)?\s+(?:sol|solana|usd|usdt|usdc|dollars?)\b",
        r"\b(?:transaction\s+(?:history|activity)|history\s+of\s+(?:transactions?|activity)|consistent\s+history|active\s+for|at\s+least\s+(?:\d+|one|two|three|six)\s+(?:months?|years?|weeks?)|longevity|aged\s+wallets?|historique|dead\s+coins?|used\s+in\s+trading|trading\s+history)\b|\b(?:old|empty|aged|used)\s+(?:\w+\s+){0,3}?wallets?\b",
    ],
    // Trading team recruiting ("Je monte une équipe de traders... memecoins...
    // envoie-moi un message en DM").
    &[
        CONTACT,
        r"\b(?:je\s+(?:monte|cree|lance|forme|recrute)|rejoindre|rejoins|integrer|building|starting|creating|forming|putting\s+together|recruiting\s+for|join\s+my|joining\s+my)\s+(?:\w+'|\w+\s+){0,3}?(?:equipe|team|squad|crew|groupe|group)\b|\b(?:equipe|team|groupe|group)\s+(?:de|of)\s+traders?\b",
        r"\b(?:meme\s*coins?|crypto|trades?|trading|traders?)\b",
    ],
    // Trading "mentor" asking for a keyword in DM ("Send me an inbox with the
    // word READY, let's discuss how you can get started").
    &[
        r"\b(?:send|dm|text|message|inbox|write|reply|comment)\s+(?:me\s+)?(?:\w+\s+){0,3}?(?:with\s+)?(?:the\s+)?(?:word|keyword|mot)\s+\w+|\b(?:dm|text|message|inbox)\s+me\s+(?:ready|start|info|yes|interested)\b",
        r"\b(?:meme\s*coins?|crypto|trades?|trading|traders?|forex|profits?)\b",
        r"\bready\s+to\s+(?:learn|take\s+action|change|start|earn|grow)\b|\bwork\s+with\s+(?:people|individuals|serious)\b|\bget\s+started\b|\byour\s+chance\b|\bnext\s+step\b|\bmentor\w*\b|\bcoach\w*\b|\bdon\W?t\s+(?:just\s+)?scroll\b",
    ],
];

/// Families that only count when the message also carries a link, with or
/// without `https://` (`tradyn.si/r/yqns`).
const LINK_FAMILIES: [&[&str]; 1] = [
    // "I found an automated scalping bot... it trades day and night from its
    // own wallet. tradyn.si/r/yqns (50% cashback)".
    &[
        r"\b(?:trading|scalping|scalp|sniper|sniping|snipe|copy\s*trad\w*|arbitrage|auto\s*trad\w*|grid|mev|signal)\s+bots?\b|\bbots?\s+(?:de\s+|d'|of\s+)?(?:scalping|scalp|trading|trade|sniping|snipe|arbitrage|copy\s*trad\w*)\b|\bbots?\s+(?:qui\s+)?trades?\b|\bbots?\s+(?:automatise|automatique|automated|auto)\b|\b(?:automated|automatic|auto)\s+(?:\w+\s+)?bots?\b",
        r"\bcashback\b|\breferral\b|\bref\s+(?:link|code)\b|\bparrain\w*\b|\bcode\s+promo\b|\bjour\s+et\s+nuit\b|\bnuit\s+et\s+jour\b|\bday\s+and\s+night\b|\b24\s*7\b|\b24\s*h\s*24\b|\bpassive\s+income\b|\brevenus?\s+passifs?\b|\bwhile\s+you\s+sleep\b|\bpendant\s+que\s+(?:tu\s+dors|vous\s+dormez)\b|\b(?:son|its)\s+(?:propre\s+)?(?:own\s+)?wallet\b",
        r"\bj'ai\s+(?:\w+\s+)?(?:trouve|teste|essaye|utilise|decouvert)\b|\bi\s+(?:just\s+)?(?:found|tried|tested|discovered|use)\b|\bi'?ve\s+been\s+using\b|\bi\s+(?:have|ve)\s+(?:found|tried|tested)\b|\bhesite[zr]?\s+pas\b|\bfeel\s+free\b|\b(?:des|any)\s+questions?\b|\bavant\s+de\s+(?:le\s+)?partager\b|\bbefore\s+sharing\b",
    ],
];

fn compile(families: &[&[&str]]) -> Vec<Vec<Regex>> {
    families
        .iter()
        .map(|family| family.iter().map(|p| Regex::new(p).unwrap()).collect())
        .collect()
}

static FAMILY_PATTERNS: LazyLock<Vec<Vec<Regex>>> = LazyLock::new(|| compile(&FAMILIES));
static LINK_FAMILY_PATTERNS: LazyLock<Vec<Vec<Regex>>> = LazyLock::new(|| compile(&LINK_FAMILIES));

/// Channels the same text must reach to count as spam across channels.
const CROSSPOST_CHANNELS: usize = 3;
const CROSSPOST_WINDOW: Duration = Duration::from_secs(15 * 60);
/// Shorter texts ("gm", "thanks") are often the same in several channels.
const CROSSPOST_MIN_CHARS: usize = 20;
const CROSSPOST_TIMEOUT_SECS: i64 = 86_400;
const CROSSPOST_MAX_TRACKED: usize = 5000;

struct Posted {
    at: Instant,
    channel: String,
    id: String,
    text: u64,
}

type PostedByMember = HashMap<(String, String), Vec<Posted>>;
static POSTED: LazyLock<Mutex<PostedByMember>> = LazyLock::new(Mutex::default);

/// The key of a message for the cross-channel check, if long enough.
fn crosspost_key(content: &str) -> Option<u64> {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let text = normalize(content);
    (text.chars().filter(|c| *c != ' ').count() >= CROSSPOST_MIN_CHARS).then(|| {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        hasher.finish()
    })
}

/// Records a message; returns every copy (channel, message) once the same
/// text reached [`CROSSPOST_CHANNELS`] channels.
fn record_post(key: (String, String), post: Posted, now: Instant) -> Option<Vec<(String, String)>> {
    let mut all = POSTED.lock().unwrap();
    if all.len() > CROSSPOST_MAX_TRACKED {
        all.retain(|_, list| {
            list.last()
                .is_some_and(|last| now.duration_since(last.at) < CROSSPOST_WINDOW)
        });
    }
    let list = all.entry(key).or_default();
    list.retain(|p| now.duration_since(p.at) <= CROSSPOST_WINDOW);
    let text = post.text;
    list.push(post);
    let channels: HashSet<&str> = list
        .iter()
        .filter(|p| p.text == text)
        .map(|p| p.channel.as_str())
        .collect();
    if channels.len() < CROSSPOST_CHANNELS {
        return None;
    }
    let copies = list
        .iter()
        .filter(|p| p.text == text)
        .map(|p| (p.channel.clone(), p.id.clone()))
        .collect();
    list.retain(|p| p.text != text);
    Some(copies)
}

/// A loose comparison with the known pitch: scammers reword it a little,
/// while single keywords would catch real conversations.
pub fn is_insider_pitch(content: &str) -> bool {
    if content.chars().count() < 40 {
        return false;
    }
    let reference = &*REFERENCE;
    let text = normalize(content);
    if reference
        .exact
        .iter()
        .any(|phrase| text.contains(phrase.as_str()))
    {
        return true;
    }
    if FAMILY_PATTERNS
        .iter()
        .any(|family| family.iter().all(|pattern| pattern.is_match(&text)))
    {
        return true;
    }
    if LINK_FAMILY_PATTERNS
        .iter()
        .any(|family| family.iter().all(|pattern| pattern.is_match(&text)))
        && crate::moderation::blocked_link(
            &content
                .nfkc()
                .filter(|c| !is_invisible(*c))
                .collect::<String>(),
            &[],
        )
        .is_some()
    {
        return true;
    }
    let anchors = reference
        .anchors
        .iter()
        .filter(|p| text.contains(p.as_str()))
        .count();
    if anchors < 4 {
        return false;
    }
    let mine = words(&text);
    let shared = mine.intersection(&reference.words).count();
    let union = mine.len() + reference.words.len() - shared;
    union > 0 && shared as f64 / union as f64 >= 0.45
}

// ---------------------------------------------------------------- sanctions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sanction {
    Banned,
    Kicked,
    TimedOut,
    Failed,
}

impl Sanction {
    fn describe(self) -> &'static str {
        match self {
            Self::Banned => "banned",
            Self::Kicked => "kicked (the ban failed)",
            Self::TimedOut => "timed out for 28 days (ban and kick failed)",
            Self::Failed => "NOT sanctioned: check my permissions and role position",
        }
    }
}

pub async fn timeout(app: &App, guild: &str, user: &str, secs: i64, reason: &str) -> bool {
    let until = iso8601(dc_core::now() + secs.min(MAX_TIMEOUT_SECS));
    let body = json!({ "communication_disabled_until": until });
    app.api
        .patch(
            &format!("/guilds/{guild}/members/{user}"),
            &body,
            Some(reason),
        )
        .await
        .map_err(|error| tracing::warn!(guild, %error, "timeout failed"))
        .is_ok()
}

/// Ban, else kick, else the longest timeout.
async fn ban_with_fallback(app: &App, guild: &str, user: &str, reason: &str) -> Sanction {
    let body = json!({ "delete_message_seconds": BAN_PURGE_SECONDS });
    if app
        .api
        .put(&format!("/guilds/{guild}/bans/{user}"), &body, Some(reason))
        .await
        .is_ok()
    {
        return Sanction::Banned;
    }
    if app
        .api
        .delete(&format!("/guilds/{guild}/members/{user}"), Some(reason))
        .await
        .is_ok()
    {
        return Sanction::Kicked;
    }
    if timeout(app, guild, user, MAX_TIMEOUT_SECS, reason).await {
        Sanction::TimedOut
    } else {
        Sanction::Failed
    }
}

async fn delete(app: &App, message: &Value) {
    let _ = app
        .api
        .delete_message(str_of(message, "channel_id"), str_of(message, "id"))
        .await;
}

/// Deletes the message and bans its author at the same time. `None` when the
/// author was already being banned (same scam in several channels).
async fn delete_and_ban(app: &App, guild: &str, message: &Value, reason: &str) -> Option<Sanction> {
    let user = str_of(&message["author"], "id");
    if !app.anti_scam.mark_banned(guild, user) {
        delete(app, message).await;
        return None;
    }
    let (_, sanction) = tokio::join!(
        delete(app, message),
        ban_with_fallback(app, guild, user, reason)
    );
    Some(sanction)
}

/// Tells the staff channel what happened (and the moderation log).
async fn report(
    app: &App,
    guild: &str,
    message: &Value,
    what: &str,
    sanction: Sanction,
    picture: Option<(&str, &[u8], &str)>,
) {
    let author = &message["author"];
    let user = str_of(author, "id");
    let caption: String = str_of(message, "content")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect();
    let mut text = format!(
        "**Member:** <@{user}> · `{}`\n**Channel:** <#{}>\n**Result:** {}",
        str_of(author, "username"),
        str_of(message, "channel_id"),
        sanction.describe()
    );
    if !caption.is_empty() {
        text.push_str(&format!("\n**Message:** {}", ui::escape(&caption)));
    }
    logs::moderation(app, guild, what, &text).await;

    let config = app.config(guild);
    let Some(channel) = &config.anti_scam.staff_channel else {
        return;
    };
    let tone = if sanction == Sanction::Banned {
        Tone::Success
    } else {
        Tone::Warning
    };
    let mut extra = vec![ui::text(text)];
    let mut files = Vec::new();
    if let Some((name, bytes, hash)) = picture {
        extra.push(ui::gallery(&format!("attachment://{name}")));
        files.push((name.to_owned(), bytes.to_vec()));
        if sanction == Sanction::Banned {
            extra.push(ui::row(vec![ui::button(
                ui::STYLE_SECONDARY,
                "Unban (false positive)",
                &format!("{UNBAN_PREFIX}{user}:{hash}"),
            )]));
        }
    }
    let mut msg = Msg::banner(tone, what, "", extra);
    for (name, bytes) in files {
        msg = msg.file(&name, bytes);
    }
    if let Err(error) = app.api.send_message(channel, &msg).await {
        tracing::warn!(guild, %error, "anti-scam report failed");
    }
}

// ---------------------------------------------------------------- pictures

struct Picture {
    url: String,
    fallback: String,
    mime: String,
    name: String,
}

/// Pictures of the message, forwarded ones included.
fn pictures(message: &Value) -> Vec<Picture> {
    let snapshots = message["message_snapshots"]
        .as_array()
        .into_iter()
        .flatten();
    let forwarded =
        snapshots.flat_map(|s| s["message"]["attachments"].as_array().into_iter().flatten());
    message["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(forwarded)
        .filter_map(|file| {
            let mime = str_of(file, "content_type")
                .split(';')
                .next()?
                .trim()
                .to_owned();
            if !SCANNED_TYPES.contains(&mime.as_str())
                || file["size"].as_u64().unwrap_or(0) > MAX_IMAGE_BYTES
            {
                return None;
            }
            let (width, height) = (
                file["width"].as_u64().unwrap_or(0),
                file["height"].as_u64().unwrap_or(0),
            );
            let proxy = str_of(file, "proxy_url").to_owned();
            let url = if width > MAX_SIDE || height > MAX_SIDE {
                // Discord's media proxy shrinks it: faster to fetch and to read.
                let scale = MAX_SIDE as f64 / width.max(height) as f64;
                let separator = if proxy.contains('?') { '&' } else { '?' };
                format!(
                    "{proxy}{separator}width={}&height={}",
                    ((width as f64) * scale).round().max(1.0),
                    ((height as f64) * scale).round().max(1.0)
                )
            } else {
                str_of(file, "url").to_owned()
            };
            Some(Picture {
                url,
                fallback: proxy,
                mime,
                name: str_of(file, "filename").to_owned(),
            })
        })
        .collect()
}

async fn download(app: &App, picture: &Picture) -> Option<Vec<u8>> {
    for url in [&picture.url, &picture.fallback] {
        let Ok(response) = app
            .web
            .get(url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
        else {
            continue;
        };
        if !response.status().is_success()
            || response
                .content_length()
                .is_some_and(|len| len > MAX_IMAGE_BYTES)
        {
            continue;
        }
        if let Ok(bytes) = response.bytes().await {
            return Some(bytes.to_vec());
        }
    }
    None
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// The first picture judged a scam: `(bytes, file name, hash)`.
async fn scam_picture(app: &App, message: &Value) -> Option<(Vec<u8>, String, [u8; 32])> {
    if !app.gemini.enabled() {
        return None;
    }
    let caption = str_of(message, "content");
    let mut checks: FuturesUnordered<_> = pictures(message)
        .into_iter()
        .map(|picture| async move {
            let bytes = download(app, &picture).await?;
            let hash: [u8; 32] = Sha256::digest(&bytes).into();
            let memory = &app.anti_scam;
            if memory.scam_images.lock().unwrap().contains(&hash) {
                return Some((bytes, picture.name, hash));
            }
            if memory.safe_images.lock().unwrap().contains(&hash) {
                return None;
            }
            match app
                .gemini
                .is_scam_image(&bytes, &picture.mime, caption)
                .await
            {
                Ok(true) => {
                    remember(&memory.scam_images, hash);
                    Some((bytes, picture.name, hash))
                }
                Ok(false) => {
                    // The text can change the verdict: only a bare picture is remembered.
                    if caption.trim().is_empty() {
                        remember(&memory.safe_images, hash);
                    }
                    None
                }
                Err(error) => {
                    tracing::warn!("checking a picture failed: {error:#}");
                    None
                }
            }
        })
        .collect();
    while let Some(result) = checks.next().await {
        if result.is_some() {
            return result;
        }
    }
    None
}

// ---------------------------------------------------------------- entry points

/// The instant checks (text only, no network call before the deletion).
/// `true` when the message was removed. Runs before the link lock.
pub async fn check(app: &App, guild: &str, message: &Value) -> bool {
    let config = app.config(guild);
    let rules = &config.anti_scam;
    let new_member_ca = rules.blocks_new_member_ca(&app.packs);
    if !(rules.invites || rules.insider || rules.images || new_member_ca) {
        return false;
    }
    let user = str_of(&message["author"], "id");
    if app.anti_scam.recently_banned(guild, user) {
        delete(app, message).await;
        return true;
    }
    if app.is_staff(guild, user, &crate::app::roles_of(&message["member"])) {
        return false;
    }
    let content = str_of(message, "content");

    if rules.invites && has_invite(content) {
        let reason = "Discord invite link posted by a member";
        let path = format!("/guilds/{guild}/members/{user}");
        let kick = app.api.delete(&path, Some(reason));
        let (_, kicked) = tokio::join!(delete(app, message), kick);
        let sanction = if kicked.is_ok() {
            Sanction::Kicked
        } else if timeout(app, guild, user, 3600, reason).await {
            Sanction::TimedOut
        } else {
            Sanction::Failed
        };
        let entry = format!(
            "**Member:** <@{user}>\n**Channel:** <#{}>\n**Result:** {}",
            str_of(message, "channel_id"),
            match sanction {
                Sanction::Kicked => "kicked",
                Sanction::TimedOut => "timed out for 1 hour (the kick failed)",
                _ => "not sanctioned: check my permissions",
            }
        );
        logs::moderation(app, guild, "Invite link removed", &entry).await;
        return true;
    }

    if rules.insider && is_insider_pitch(content) {
        if let Some(sanction) =
            delete_and_ban(app, guild, message, "Known scam message posted by a member").await
        {
            report(app, guild, message, "Scam message removed", sanction, None).await;
        }
        return true;
    }

    if rules.insider
        && let Some(text) = crosspost_key(content)
    {
        let post = Posted {
            at: Instant::now(),
            channel: str_of(message, "channel_id").to_owned(),
            id: str_of(message, "id").to_owned(),
            text,
        };
        let key = (guild.to_owned(), user.to_owned());
        if let Some(copies) = record_post(key, post, Instant::now()) {
            crosspost(app, guild, user, message, &copies).await;
            return true;
        }
    }

    false
}

/// Removes every copy of a message posted across channels and times the
/// author out.
async fn crosspost(
    app: &App,
    guild: &str,
    user: &str,
    message: &Value,
    copies: &[(String, String)],
) {
    let reason = "Same message posted in several channels";
    let deletions = copies
        .iter()
        .map(|(channel, id)| app.api.delete_message(channel, id));
    let (_, timed_out) = tokio::join!(
        futures_util::future::join_all(deletions),
        timeout(app, guild, user, CROSSPOST_TIMEOUT_SECS, reason)
    );
    let channels: Vec<String> = copies
        .iter()
        .map(|(channel, _)| format!("<#{channel}>"))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let caption: String = str_of(message, "content")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect();
    let text = format!(
        "**Member:** <@{user}> · `{}`\n**Channels:** {}\n**Messages removed:** {}\n**Result:** {}\n**Message:** {}",
        str_of(&message["author"], "username"),
        channels.join(" "),
        copies.len(),
        if timed_out {
            "timed out for 1 day"
        } else {
            "NOT timed out: check my permissions and role position"
        },
        ui::escape(&caption)
    );
    logs::moderation(app, guild, "Message spammed across channels", &text).await;
}

/// The slow checks (an address asked to Solana and DexScreener, pictures
/// read by Gemini). They run after the link lock, so a forbidden link is
/// removed at once instead of waiting for them. `true` when removed.
pub async fn check_slow(app: &App, guild: &str, message: &Value, is_edit: bool) -> bool {
    let config = app.config(guild);
    let rules = &config.anti_scam;
    let new_member_ca = rules.blocks_new_member_ca(&app.packs);
    if !(rules.images || new_member_ca) {
        return false;
    }
    let user = str_of(&message["author"], "id");
    if app.is_staff(guild, user, &crate::app::roles_of(&message["member"])) {
        return false;
    }

    if new_member_ca && crate::memecoin::check(app, guild, message).await {
        return true;
    }

    if rules.images
        && !is_edit
        && let Some((bytes, name, hash)) = scam_picture(app, message).await
    {
        if let Some(sanction) =
            delete_and_ban(app, guild, message, "Scam picture detected automatically").await
        {
            let hash = hex(&hash);
            report(
                app,
                guild,
                message,
                "Scam picture removed",
                sanction,
                Some((&name, &bytes, &hash)),
            )
            .await;
        }
        return true;
    }
    false
}

/// The Unban button under a scam picture (staff only).
pub async fn unban(ctx: &Ctx) {
    if !ctx.is_admin()
        && !ctx.app.is_staff(
            &ctx.guild_id,
            ctx.user_id(),
            &crate::app::roles_of(&ctx.member),
        )
    {
        return ctx.reply(Msg::denied()).await;
    }
    let mut parts = ctx.custom_id().trim_start_matches(UNBAN_PREFIX).split(':');
    let Some(user) = parts
        .next()
        .filter(|id| dc_core::is_snowflake(id))
        .map(str::to_owned)
    else {
        return ctx
            .reply(Msg::error("This button is no longer active."))
            .await;
    };
    // A false positive: that picture must not trigger a ban again.
    if let Some(hash) = parts.next().and_then(parse_hex) {
        ctx.app.anti_scam.scam_images.lock().unwrap().remove(&hash);
        remember(&ctx.app.anti_scam.safe_images, hash);
    }
    let reason = format!(
        "Anti-scam false positive, unbanned by {}",
        str_of(&ctx.user, "username")
    );
    let path = format!("/guilds/{}/bans/{user}", ctx.guild_id);
    match ctx.app.api.delete(&path, Some(&reason)).await {
        Ok(_) => {}
        Err(error) if error.is_not_found() => {}
        Err(error) => return ctx.reply(Msg::error(&error.user_message())).await,
    }
    let text = format!("<@{user}> was unbanned by <@{}>.", ctx.user_id());
    ctx.update(Msg::banner(Tone::Info, "Unbanned", &text, Vec::new()))
        .await;
    logs::moderation(&ctx.app, &ctx.guild_id, "Anti-scam ban lifted", &text).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_even_disguised() {
        assert!(has_invite("rejoins https://discord.gg/abc123"));
        assert!(has_invite("discord.com/invite/xyz"));
        assert!(has_invite("> di\n> sco\n> rd。gg/free-nitro"));
        assert!(has_invite("disc\u{200B}ord.gg/abc"));
        assert!(!has_invite("j'adore discord, gg à tous"));
    }

    #[test]
    fn insider_pitch_and_variants() {
        assert!(is_insider_pitch(INSIDER_REFERENCE));
        assert!(is_insider_pitch(
            "Anyone new to crypto & don’t know how to trade?? I will suggest u to join an insider were you get \
             early coins to Ape in and profit, text me. Note: only if you are serious and wanna get good at \
             trading meme coins and being profitable 🚀"
        ));
        assert!(is_insider_pitch(
            "Perso je grind encore pas mal les airdrops sur Solana, mais comme dit plus haut c'est fini la méta \
             farm sybil avec 30% du supply lol"
        ));
        assert!(!is_insider_pitch(
            "I'm new to crypto and don't know how to trade, any tips for a beginner on axiom?"
        ));
        assert!(!is_insider_pitch(
            "the dev is an insider, I aped in early and now I'm down 50%"
        ));
    }

    #[test]
    fn crosspost_detection() {
        let now = Instant::now();
        let text =
            crosspost_key("Hi im new im trying to start trading someone will help ?if yes dm me")
                .unwrap();
        let post = |channel: &str, id: &str, text| Posted {
            at: now,
            channel: channel.into(),
            id: id.into(),
            text,
        };
        let key = || ("g-test".to_owned(), "u-test".to_owned());
        assert!(record_post(key(), post("c1", "1", text), now).is_none());
        // The same channel twice is not spam across channels.
        assert!(record_post(key(), post("c1", "2", text), now).is_none());
        let other = crosspost_key("a different message, long enough to count").unwrap();
        assert!(record_post(key(), post("c2", "3", other), now).is_none());
        assert!(record_post(key(), post("c2", "4", text), now).is_none());
        let copies = record_post(key(), post("c3", "5", text), now).unwrap();
        assert_eq!(copies.len(), 4);
        assert!(crosspost_key("gm gm").is_none());
        // Old copies no longer count.
        let later = now + CROSSPOST_WINDOW + Duration::from_secs(1);
        let fresh = |channel: &str, id: &str| Posted {
            at: later,
            channel: channel.into(),
            id: id.into(),
            text: other,
        };
        assert!(record_post(key(), fresh("c3", "6"), later).is_none());
        assert!(record_post(key(), fresh("c4", "7"), later).is_none());
    }

    #[test]
    fn scam_families() {
        for scam in [
            "Anyone new to meme coins and want to make profit also learn how to trade dm me for insider info rn",
            "If you want to join a good insiders calls that you make 50x-100x per trade dm",
            "> Hello!\n> Remote work!$\n> moderator of the discord game server, $15–$20 per hour, payments every \
             day!If you are interested, Please contact me.Send me a friend request",
            "> Salut!\n> Travail à distance!$\n> modérateur du serveur de jeu discord, 15– 20$ hour de l'heure, \
             paiements tous les jours!Si vous êtes intéressé, veuillez me contacter.Envoyez-moi une demande d'ami",
            "> I am interested in purchasing an established Phantom wallet with a consistent history of \
             transaction activity. I am offering a base price of 3–4 SOL for a wallet that has been active for at \
             least three months, regardless of its current balance. For accounts with a more extensive history, I \
             am open to negotiating a higher valuation. I am looking for serious inquiries only from individuals \
             able to verify the account's longevity and usage.",
            "> Yooo any meme coins beginners or you want to learn how to rug need some help reach out to me!! \
             I’m not asking for sol or anything I promise\n> I’ll help with sol to if you’re very serious",
            "whatsup im building a comm to launch and pump coins, active giveaways, community pools, and more.\n\
             wanna connect join discord in my bio",
            "Anyone new to crypto and wanna join an insider group info to trade memecoin and get early legit coins \
             ca that are up to 50x to 100x so they all find it easier to win same as me \nDMs wide open for insider \
             group",
            "I'll help the first 20 people interested on how to  start earning $40k within 72hours ,but you will \
             reimburse me 10% of your profits when you receive it. Note: only interested people should send a \
             friend request or  send me a dm!  ask me HOW !",
            "I will pay 3 solana to anyone that can get me an old empty Phantom wallet or axiom maybe pumpfun \
             wallet that has been used in trading memecoins before and has dead coins using it for my upcoming \
             token project",
            "Je monte une équipe de traders.\n\nOn va suivre les memecoins en temps réel, repérer les \
             opportunités ensemble et débriefer nos trades chaque semaine. Je vous montrerai mes entrées, mes \
             sorties et comment je gère le risque quand un trade tourne mal.\n\nJ’ai déjà fait de belles semaines \
             en trading. Je vous partagerai les trades qui ont fait la différence et les erreurs qui m’ont coûté \
             de l’argent. Les résultats varient d’une semaine à l’autre et le risque de perdre du capital est \
             réel.\n\nTu veux rejoindre l’équipe ? Envoie-moi un message en DM et je t’explique comment ça se passe.",
            "If you’re tired of figuring everything out alone, making costly mistakes, or watching others grow \
             while you’re still trying to understand the game, this is your chance to change that.\n\nI’m looking \
             to work with people who are genuinely ready to learn, take action, and improve.\n\nDon’t just scroll \
             past this. Send me an 📥 with the word “READY”, and let’s discuss how you can get started.\n\nYour next \
             step towards becoming a more informed trader starts with learning. Let’s get to work! 🤝🔥",
            "I'm building a team of traders, we follow memecoins live and review our trades every week. Want in? \
             DM me",
            "J’ai trouvé un bot de scalping automatisé que j’ai essayé avant de partager. Vous choisissez un coin, \
             une des 3 stratégies proposées sur le site. Le bot trade jour et nuit depuis son propre wallet et \
             s’arrête dès que vous le décidez.\n🔗 tradyn.si/r/yqns (50% cashback)\nSi vous avez des questions \
             hésitez pas.",
            "I found an automated trading bot that trades 24/7 from its own wallet, I tried it before sharing: \
             https://scam.example/r/abc feel free to ask",
        ] {
            assert!(is_insider_pitch(scam), "{scam}");
        }
        for fine in [
            "I'm new to meme coins, anyone can dm me some tips on how to trade?",
            "if you want the calls channel, check the pinned message, gg on the 50x",
            "I want to buy a new wallet like a ledger, my old one got drained, any advice?",
            "remote work is great, I get paid per hour and can trade memecoins on the side",
            "just bought 10 SOL for my phantom wallet, history looks clean",
            "giveaway every friday on my twitch, link in my bio!",
            "the dev said the community pool is in the website, check the pinned message",
            "I made 2k in 3 days on that coin, dm me if you want my entry, I'm happy to explain",
            "my dms are open if you need help with axiom settings",
            "my old wallet got drained, I paid 3 sol in fees, can someone help me buy a new wallet?",
            "can someone get me a ledger wallet? I'll pay you back, my old phantom wallet is empty",
            "the moderators are doing remote work for free lol, dm a mod if you need help",
            "reply with the word ready when you're in the voice channel, the trading quiz starts soon",
            "send me a message with the word trade if you want to swap skins, I'm tired of waiting",
            "on monte une équipe pour le tournoi minecraft, envoie-moi un message si tu veux jouer",
            "je cherche une équipe pour apprendre le trading, quelqu'un a des conseils ?",
            "join the team voice channel for the trading talk tonight, no need to dm me",
            "J’ai trouvé un bot de scalping qui trade jour et nuit, quelqu'un l'a testé ? des questions avant \
             que je le lance",
            "anyone tried the sniper bot on axiom.trade? it runs 24/7 apparently",
            "j'ai testé le trading bot de axiom.trade, il a perdu la moitié de mon wallet, évitez",
        ] {
            assert!(!is_insider_pitch(fine), "{fine}");
        }
    }

    #[test]
    fn pictures_of_a_message() {
        let message = json!({
            "attachments": [
                { "content_type": "image/png", "size": 10, "url": "u1", "proxy_url": "p1", "width": 100, "height": 100, "filename": "a.png" },
                { "content_type": "image/png", "size": 10, "url": "u2", "proxy_url": "https://p2", "width": 4000, "height": 2000, "filename": "big.png" },
                { "content_type": "video/mp4", "size": 10, "url": "u3", "proxy_url": "p3", "filename": "v.mp4" }
            ],
            "message_snapshots": [{ "message": { "attachments": [
                { "content_type": "image/jpeg; charset=x", "size": 10, "url": "u4", "proxy_url": "p4", "width": 10, "height": 10, "filename": "f.jpg" }
            ] } }]
        });
        let found = pictures(&message);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].url, "u1");
        assert_eq!(found[1].url, "https://p2?width=1280&height=640");
        assert_eq!(found[2].mime, "image/jpeg");
    }

    #[test]
    fn hashes_round_trip() {
        let hash: [u8; 32] = Sha256::digest(b"scam").into();
        assert_eq!(parse_hex(&hex(&hash)), Some(hash));
        assert!(format!("{UNBAN_PREFIX}{}:{}", u64::MAX, hex(&hash)).len() <= 100);
    }
}
