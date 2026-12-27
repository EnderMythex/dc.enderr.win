//! Per-server configuration of a bot: admins, welcome, rules, tickets,
//! levels, logs and link lock. Saved to `bots/<slug>/guilds/<id>.json`, which
//! the bot picks up within a few seconds.

use axum::{
    extract::{Multipart, Path, Query, State},
    http::header,
    response::{IntoResponse, Redirect},
};
use axum_extra::extract::Form;
use std::sync::Arc;

use dc_core::{
    cards::{self, Tone},
    guild::{GuildConfig, Reward, Xp},
    render,
    requests::{Answer, Request},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState, audit,
    auth::{CsrfForm, Session},
    bridge,
    discord::{DiscordError, GuildContext},
    error::AppError,
    routes::{BotView, Flash, Page, owned_bot},
    views,
};

/// Sections of a server's configuration: `(path segment, label)`.
pub const MODULES: &[(&str, &str)] = &[
    ("admins", "Admins"),
    ("style", "Message style"),
    ("welcome", "Welcome"),
    ("rules", "Rules"),
    ("verification", "Verification"),
    ("tickets", "Tickets"),
    ("levels", "Levels"),
    ("logs", "Logs"),
    ("links", "Link lock"),
    ("security", "Anti-scam"),
    ("automod", "AutoMod"),
    ("roles", "Role panel"),
    ("assistant", "AI assistant"),
    ("twitch", "Twitch"),
    ("reminders", "Safety reminders"),
    ("releases", "Releases"),
    ("github", "GitHub activity"),
    ("status", "Status panel"),
    ("games", "Game servers"),
    ("todo", "Staff tasks"),
    ("forum", "Forum replies"),
    ("resources", "Resources"),
];

/// Sections only bots with a given command pack have. None today: every
/// bot has every section.
pub fn module_pack(_module: &str) -> Option<&'static str> {
    None
}

fn module_label(module: &str) -> &str {
    MODULES
        .iter()
        .find(|(id, _)| *id == module)
        .map_or(module, |(_, label)| label)
}

/// Extra page next to the sections: reset of the whole server.
pub const DANGER: &str = "danger";
/// Extra page: export and import of the settings as a file.
pub const BACKUP: &str = "backup";
/// The overview of a server (its address without a section).
pub const HOME: &str = "";

/// Sections whose output can be sent to Discord as a test.
const TESTABLE: &[&str] = &[
    "welcome",
    "rules",
    "verification",
    "tickets",
    "levels",
    "logs",
    "roles",
    "reminders",
    "twitch",
    "releases",
    "github",
    "status",
    "games",
    "todo",
];

/// Checks access and loads everything a server page needs. 404 when the bot
/// is not on that server, so ids cannot be probed.
async fn page_data(
    state: &AppState,
    session: &Session,
    slug: &str,
    guild_id: &str,
    module: &str,
) -> Result<(BotView, Arc<GuildContext>, GuildConfig), AppError> {
    let known = module == DANGER || module == BACKUP || MODULES.iter().any(|(id, _)| *id == module);
    if !dc_core::is_snowflake(guild_id) || !known {
        return Err(AppError::NotFound);
    }
    let def = owned_bot(state, session, slug).await?;
    if module_pack(module).is_some_and(|pack| !def.packs.iter().any(|p| p == pack)) {
        return Err(AppError::NotFound);
    }
    let token = def.token().ok_or(AppError::NotFound)?;
    let context = state
        .discord
        .guild_context(&token, guild_id)
        .await
        .map_err(|error| match error {
            DiscordError::Unauthorized => AppError::NotFound,
            DiscordError::Status(status) if status.is_client_error() => AppError::NotFound,
            other => AppError::Discord(other),
        })?;
    let config = GuildConfig::load(&def.dir, guild_id)?;
    let bot = BotView::load(state, def).await;
    Ok((bot, context, config))
}

/// The overview of a server.
pub async fn home(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
    Query(flash): Query<Flash>,
) -> Page {
    // Any known section checks the access; the overview shows them all.
    let (bot, context, config) =
        page_data(&state, &session, &slug, &guild_id, MODULES[0].0).await?;
    let answer = state.notices.take(session.key());
    let (flash, error) = notice(answer.as_ref(), &flash);
    let page = views::guild_home(&session, &bot, &context, &config, flash, error);
    Ok(page.into_response())
}

pub async fn module(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id, module)): Path<(String, String, String)>,
    Query(flash): Query<Flash>,
) -> Page {
    let (bot, context, config) = page_data(&state, &session, &slug, &guild_id, &module).await?;
    let answer = state.notices.take(session.key());
    let (flash, error) = notice(answer.as_ref(), &flash);
    let page = views::guild_config(&session, &bot, &context, &config, &module, flash, error);
    Ok(page.into_response())
}

/// The answer of the bot to a test or a reset, shown once, else the
/// notice named in the address: `(success, error)`.
fn notice<'a>(
    answer: Option<&'a dc_core::requests::Answer>,
    flash: &'a Flash,
) -> (Option<&'a str>, Option<&'a str>) {
    match answer {
        Some(answer) if answer.ok => (Some(answer.message.as_str()), None),
        Some(answer) => (None, Some(answer.message.as_str())),
        None => (flash.text(), None),
    }
}

/// One form type for every section: each section reads the fields it uses.
/// Checkboxes are present when ticked and absent otherwise.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct GuildForm {
    csrf: String,
    repo: String,
    prereleases: Option<String>,
    download_url: String,
    website: String,
    repos: String,
    events: Vec<String>,
    /// GitHub activity: lines added and removed, commit threads.
    stats: Option<String>,
    threads: Option<String>,
    sites: String,
    players_url: String,
    address: String,
    name: String,
    description: String,
    show_players: Option<String>,
    show_done: Option<String>,
    questions: Option<String>,
    custom_color: Option<String>,
    color: String,
    banner: Option<String>,
    look_label: String,
    look_subtitle: String,
    enabled: Option<String>,
    users: String,
    roles: Vec<String>,
    channels: Vec<String>,
    channel: String,
    log_channel: String,
    category: String,
    role: String,
    remove_role: String,
    captcha_style: String,
    ping_seconds: String,
    dm_enabled: Option<String>,
    dm_text: String,
    dm_text_en: String,
    dm_safety: Option<String>,
    scope: String,
    listed_channels: Vec<String>,
    x_channels: Vec<String>,
    review_channel: String,
    timeout: String,
    invites: Option<String>,
    insider: Option<String>,
    images: Option<String>,
    new_member_ca: Option<String>,
    ca_days: String,
    ca_timeout: String,
    block_message: String,
    spam: Option<String>,
    flood: Option<String>,
    flood_messages: String,
    flood_secs: String,
    flood_duplicates: String,
    flood_timeout: String,
    mentions: Option<String>,
    mention_limit: String,
    mention_raid: Option<String>,
    mention_timeout: String,
    words: Option<String>,
    keywords: String,
    regex: String,
    allowed_words: String,
    presets: Vec<String>,
    word_timeout: String,
    raid: Option<String>,
    raid_joins: String,
    raid_secs: String,
    raid_pause: String,
    raid_dms: Option<String>,
    raid_kick: Option<String>,
    button_role: Vec<String>,
    button_label: Vec<String>,
    button_emoji: Vec<String>,
    button_description: Vec<String>,
    context: String,
    max_length: String,
    logins: String,
    channel_fr: String,
    channel_en: String,
    interval: String,
    title: String,
    text: String,
    image: Option<String>,
    verification: String,
    topics: String,
    max_open: String,
    min_xp: String,
    max_xp: String,
    cooldown: String,
    announce: String,
    reward_level: Vec<String>,
    reward_role: Vec<String>,
    alert_repo: Vec<String>,
    alert_channel: Vec<String>,
    alert_role: Vec<String>,
    alert_pre: Vec<String>,
    alert_download: Vec<String>,
    thread: Option<String>,
    thread_name: String,
    redirect_topic: Vec<String>,
    redirect_url: Vec<String>,
    redirect_text: Vec<String>,
    link_label: Vec<String>,
    link_url: Vec<String>,
    game_kind: Vec<String>,
    game_address: Vec<String>,
    game_name: Vec<String>,
    game_channel: Vec<String>,
    game_description: Vec<String>,
    game_players: Vec<String>,
    game_map: Vec<String>,
    domains: String,
    log_message_delete: Option<String>,
    log_message_edit: Option<String>,
    log_channels: Option<String>,
    log_members: Option<String>,
    log_moderation: Option<String>,
    hide_bar: Option<String>,
    intro_banner: Option<String>,
    priority: Option<String>,
    image_url: String,
    panel_image: String,
    greeting: String,
    footer: String,
    res_section: Vec<String>,
    res_label: Vec<String>,
    res_description: Vec<String>,
    res_button: Vec<String>,
    res_url: Vec<String>,
}

fn optional(value: String) -> Option<String> {
    Some(value).filter(|v| !v.trim().is_empty())
}

/// Splits a free-text list on spaces, commas and new lines.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The link button rows of a form (`link_label`, `link_url`); empty and
/// invalid rows are dropped.
fn links(labels: &[String], urls: &[String]) -> Vec<dc_core::guild::LinkButton> {
    labels
        .iter()
        .zip(urls)
        .filter_map(|(label, url)| dc_core::guild::link_button(label, url))
        .collect()
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn number(text: &str, fallback: u32) -> u32 {
    text.trim().parse().unwrap_or(fallback)
}

/// The look fields of a panel section.
fn look_of(form: &GuildForm) -> dc_core::guild::Look {
    dc_core::guild::Look {
        color: if form.custom_color.is_some() {
            form.color.clone()
        } else {
            String::new()
        },
        banner: form.banner.is_some(),
        label: form.look_label.clone(),
        subtitle: form.look_subtitle.clone(),
        hide_bar: form.hide_bar.is_some(),
    }
}

/// Copies the submitted fields of one section into the configuration.
/// Out-of-range or malformed values are fixed by `GuildConfig::sanitize`.
fn apply_form(config: &mut GuildConfig, module: &str, form: GuildForm) {
    let enabled = form.enabled.is_some();
    let look = look_of(&form);
    match module {
        "rules" => config.rules.look = look,
        "verification" => config.rules.verify_look = look,
        "tickets" => config.tickets.look = look,
        "resources" => config.resources.look = look,
        "style" => {
            config.style = dc_core::guild::MessageStyle {
                color: look.color,
                hide_bar: look.hide_bar,
            }
        }
        "roles" => config.role_panel.look = look,
        "todo" => config.todo.look = look,
        "releases" => {
            config.releases.look.color = look.color;
            config.releases.look.hide_bar = look.hide_bar;
        }
        "github" => {
            config.github.color = look.color;
            config.github.hide_bar = look.hide_bar;
        }
        _ => {}
    }
    match module {
        "admins" => {
            config.admins.users = words(&form.users);
            config.admins.roles = form.roles;
        }
        "welcome" => {
            config.welcome.enabled = enabled;
            config.welcome.channel = optional(form.channel);
            config.welcome.message = form.text;
            config.welcome.image = form.image.is_some();
            config.welcome.auto_roles = form.roles;
            config.welcome.ping_channels = form.channels;
            config.welcome.ping_seconds = number(&form.ping_seconds, 3);
            config.welcome.dm_enabled = form.dm_enabled.is_some();
            config.welcome.dm_text = form.dm_text;
            config.welcome.dm_text_en = form.dm_text_en;
            config.welcome.dm_safety = form.dm_safety.is_some();
            config.welcome.thread = form.thread.is_some();
            config.welcome.thread_name = form.thread_name;
            config.welcome.dm_links = links(&form.link_label, &form.link_url);
        }
        "rules" => {
            config.rules.enabled = enabled;
            config.rules.channel = optional(form.channel);
            config.rules.title = form.title;
            config.rules.text = form.text;
        }
        "verification" => {
            config.rules.verify_enabled = Some(enabled);
            config.rules.verify_channel = optional(form.channel);
            config.rules.verify_title = form.title;
            config.rules.verify_text = form.text;
            config.rules.verification = form.verification;
            config.rules.verified_role = optional(form.role);
            config.rules.remove_role = optional(form.remove_role);
            config.rules.captcha_style = form.captcha_style;
        }
        "tickets" => {
            config.tickets.enabled = enabled;
            config.tickets.panel_channel = optional(form.channel);
            config.tickets.category = optional(form.category);
            config.tickets.log_channel = optional(form.log_channel);
            config.tickets.staff_roles = form.roles;
            config.tickets.title = form.title;
            config.tickets.text = form.text;
            config.tickets.topics = lines(&form.topics);
            config.tickets.max_open = number(&form.max_open, 1);
            config.tickets.questions = form.questions.is_some();
            config.tickets.priority = form.priority.is_some();
            config.tickets.intro_banner = form.intro_banner.is_some();
            config.tickets.image = form.image_url.clone();
            config.tickets.panel_image = form.panel_image.clone();
            config.tickets.greeting = form.greeting.clone();
            config.tickets.redirects = form
                .redirect_topic
                .iter()
                .enumerate()
                .filter_map(|(index, topic)| {
                    let cell = |list: &[String]| list.get(index).cloned().unwrap_or_default();
                    dc_core::guild::ticket_redirect(
                        topic,
                        &cell(&form.redirect_url),
                        &cell(&form.redirect_text),
                    )
                })
                .collect();
        }
        "resources" => {
            config.resources.enabled = enabled;
            config.resources.channel = optional(form.channel);
            config.resources.title = form.title;
            config.resources.text = form.text;
            config.resources.image = form.image_url;
            config.resources.footer = form.footer;
            config.resources.links = form
                .res_label
                .iter()
                .enumerate()
                .filter_map(|(index, label)| {
                    let cell = |list: &[String]| list.get(index).cloned().unwrap_or_default();
                    dc_core::guild::resource_link(
                        &cell(&form.res_section),
                        label,
                        &cell(&form.res_description),
                        &cell(&form.res_button),
                        &cell(&form.res_url),
                    )
                })
                .collect();
        }
        "forum" => {
            config.forum.enabled = enabled;
            config.forum.channels = form.channels;
            config.forum.message = form.text;
            config.forum.buttons = links(&form.link_label, &form.link_url);
        }
        "levels" => {
            let defaults = Xp::default();
            config.xp.enabled = enabled;
            config.xp.min_xp = number(&form.min_xp, defaults.min_xp);
            config.xp.max_xp = number(&form.max_xp, defaults.max_xp);
            config.xp.cooldown_secs = number(&form.cooldown, defaults.cooldown_secs);
            config.xp.announce = form.announce;
            config.xp.announce_channel = optional(form.channel);
            config.xp.ignored_channels = form.channels;
            config.xp.rewards = form
                .reward_level
                .iter()
                .zip(&form.reward_role)
                .filter_map(|(level, role)| {
                    Some(Reward {
                        level: level.trim().parse().ok()?,
                        role: role.clone(),
                    })
                })
                .collect();
        }
        "logs" => {
            config.logs.enabled = enabled;
            config.logs.channel = optional(form.channel);
            config.logs.message_delete = form.log_message_delete.is_some();
            config.logs.message_edit = form.log_message_edit.is_some();
            config.logs.channels = form.log_channels.is_some();
            config.logs.members = form.log_members.is_some();
            config.logs.moderation = form.log_moderation.is_some();
        }
        "links" => {
            config.lock_url.enabled = enabled;
            config.lock_url.exempt_roles = form.roles;
            config.lock_url.exempt_channels = form.channels;
            config.lock_url.allowed_domains = lines(&form.domains);
            config.lock_url.scope = form.scope;
            config.lock_url.channels = form.listed_channels;
            config.lock_url.x_blocked_channels = form.x_channels;
            config.lock_url.review_channel = optional(form.review_channel);
            config.lock_url.timeout_secs = number(&form.timeout, 0);
        }
        "security" => {
            config.anti_scam.invites = form.invites.is_some();
            config.anti_scam.insider = form.insider.is_some();
            config.anti_scam.images = form.images.is_some();
            config.anti_scam.staff_channel = optional(form.channel);
            config.anti_scam.new_member_ca = Some(form.new_member_ca.is_some());
            config.anti_scam.ca_min_days = number(&form.ca_days, 7);
            config.anti_scam.ca_timeout_secs = number(&form.ca_timeout, 60);
        }
        "automod" => {
            let defaults = dc_core::guild::AutoMod::default();
            let list = |text: &str| -> Vec<String> {
                text.split(['\n', ','])
                    .map(str::trim)
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned)
                    .collect()
            };
            let automod = &mut config.automod;
            automod.alert_channel = optional(form.channel);
            automod.exempt_roles = form.roles;
            automod.exempt_channels = form.channels;
            automod.block_message = form.block_message;
            automod.spam = form.spam.is_some();
            automod.flood = form.flood.is_some();
            automod.flood_messages = number(&form.flood_messages, defaults.flood_messages);
            automod.flood_secs = number(&form.flood_secs, defaults.flood_secs);
            automod.flood_duplicates = number(&form.flood_duplicates, defaults.flood_duplicates);
            automod.flood_timeout_secs = number(&form.flood_timeout, defaults.flood_timeout_secs);
            automod.mentions = form.mentions.is_some();
            automod.mention_limit = number(&form.mention_limit, defaults.mention_limit);
            automod.mention_raid = form.mention_raid.is_some();
            automod.mention_timeout_secs =
                number(&form.mention_timeout, defaults.mention_timeout_secs);
            automod.words = form.words.is_some();
            automod.keywords = list(&form.keywords);
            automod.regex = lines(&form.regex);
            automod.allowed_words = list(&form.allowed_words);
            automod.presets = form.presets;
            automod.word_timeout_secs = number(&form.word_timeout, 0);
            automod.raid = form.raid.is_some();
            automod.raid_joins = number(&form.raid_joins, defaults.raid_joins);
            automod.raid_secs = number(&form.raid_secs, defaults.raid_secs);
            automod.raid_pause_minutes = number(&form.raid_pause, defaults.raid_pause_minutes);
            automod.raid_pause_dms = form.raid_dms.is_some();
            automod.raid_kick = form.raid_kick.is_some();
        }
        "roles" => {
            config.role_panel.enabled = enabled;
            config.role_panel.channel = optional(form.channel);
            config.role_panel.title = form.title;
            let field =
                |list: &[String], index: usize| list.get(index).cloned().unwrap_or_default();
            config.role_panel.buttons = (0..form.button_role.len())
                .filter_map(|index| {
                    let role = field(&form.button_role, index);
                    let label = field(&form.button_label, index);
                    (!role.is_empty()).then(|| dc_core::guild::RoleButton {
                        label: if label.trim().is_empty() {
                            "Role".into()
                        } else {
                            label
                        },
                        role,
                        emoji: field(&form.button_emoji, index),
                        description: field(&form.button_description, index),
                    })
                })
                .collect();
        }
        "assistant" => {
            config.assistant.enabled = enabled;
            config.assistant.context = form.context;
            config.assistant.channels = form.channels;
            config.assistant.max_length = number(&form.max_length, 600);
            config.assistant.cooldown_secs = number(&form.cooldown, 8);
        }
        "twitch" => {
            config.twitch.enabled = enabled;
            config.twitch.channel = optional(form.channel);
            config.twitch.role = optional(form.role);
            config.twitch.logins = lines(&form.logins);
        }
        "reminders" => {
            config.reminders.enabled = enabled;
            config.reminders.channel_fr = optional(form.channel_fr);
            config.reminders.channel_en = optional(form.channel_en);
            config.reminders.interval_hours = number(&form.interval, 48);
        }
        "releases" => {
            let releases = &mut config.releases;
            releases.enabled = enabled;
            releases.channel = optional(form.channel);
            releases.role = optional(form.role);
            releases.repo = form.repo;
            releases.prereleases = form.prereleases.is_some();
            releases.download_url = form.download_url;
            releases.website = form.website;
            // One row per extra repository; rows without a repository are
            // dropped by `sanitize`.
            let cell = |list: &[String], index: usize| list.get(index).cloned().unwrap_or_default();
            releases.alerts = (0..form
                .alert_repo
                .len()
                .min(dc_core::guild::MAX_RELEASE_ALERTS))
                .map(|index| dc_core::guild::ReleaseAlert {
                    repo: cell(&form.alert_repo, index),
                    channel: optional(cell(&form.alert_channel, index)),
                    role: optional(cell(&form.alert_role, index)),
                    prereleases: cell(&form.alert_pre, index) == "yes",
                    download_url: cell(&form.alert_download, index),
                })
                .collect();
        }
        "github" => {
            config.github.enabled = enabled;
            config.github.channel = optional(form.channel);
            config.github.repos = words(&form.repos);
            config.github.events = form.events;
            config.github.stats = form.stats.is_some();
            config.github.threads = form.threads.is_some();
        }
        "status" => {
            config.status.enabled = enabled;
            config.status.channel = optional(form.channel);
            config.status.sites = lines(&form.sites)
                .iter()
                .filter_map(|line| dc_core::guild::parse_status_site(line))
                .collect();
            config.status.repo = form.repo;
            config.status.players_url = form.players_url;
        }
        "games" => {
            // One row per server; rows without an address are dropped by
            // `sanitize`.
            let cell = |list: &[String], index: usize| list.get(index).cloned().unwrap_or_default();
            config.games.enabled = enabled;
            config.games.servers = (0..form
                .game_address
                .len()
                .min(dc_core::guild::MAX_GAME_SERVERS))
                .map(|index| dc_core::guild::GameServer {
                    kind: dc_core::guild::GameKind::from_id(&cell(&form.game_kind, index))
                        .unwrap_or_default(),
                    address: cell(&form.game_address, index),
                    name: cell(&form.game_name, index),
                    description: cell(&form.game_description, index),
                    show_players: cell(&form.game_players, index) != "no",
                    channel: optional(cell(&form.game_channel, index)),
                    map: cell(&form.game_map, index),
                })
                .collect();
        }
        "todo" => {
            let todo = &mut config.todo;
            todo.enabled = enabled;
            todo.channel = optional(form.channel);
            todo.staff_roles = form.roles;
            todo.title = form.title;
            todo.text = form.text;
            todo.show_done = form.show_done.is_some();
        }
        _ => {}
    }
}

pub async fn save(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id, module)): Path<(String, String, String)>,
    Form(form): Form<GuildForm>,
) -> Page {
    session.check_csrf(&form.csrf)?;
    if module == DANGER || module == BACKUP {
        return Err(AppError::NotFound);
    }
    let (bot, context, mut config) = page_data(&state, &session, &slug, &guild_id, &module).await?;
    let before = serde_json::to_value(&config).unwrap_or_default();
    apply_form(&mut config, &module, form);
    config.save(&bot.def.dir, &guild_id)?;
    tracing::info!(
        user = %session.user.id, bot = %bot.def.slug, guild = %guild_id, module,
        "server settings saved"
    );
    // What the bot will use: the saved file, once sanitized.
    let saved = GuildConfig::load(&bot.def.dir, &guild_id).unwrap_or(config);
    let after = serde_json::to_value(&saved).unwrap_or_default();
    let changed = audit::changes(&before, &after, &context);
    if !changed.is_empty() {
        let label = module_label(&module);
        let action = format!(
            "{label} saved on {}: {}",
            context.guild.name,
            changed.join("; ")
        );
        audit::record(&state, &session, &bot.def.slug, action).await;
    }
    let to = format!("/bots/{}/servers/{guild_id}/{module}?m=guild", bot.def.slug);
    Ok(Redirect::to(&to).into_response())
}

/// POST .../{module}/test — asks the bot to post a sample of a section.
pub async fn test(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id, module)): Path<(String, String, String)>,
    Form(form): Form<CsrfForm>,
) -> Page {
    session.check_csrf(&form.csrf)?;
    if !TESTABLE.contains(&module.as_str()) {
        return Err(AppError::NotFound);
    }
    let (bot, context, _) = page_data(&state, &session, &slug, &guild_id, &module).await?;
    let request = Request::Test {
        guild_id: guild_id.clone(),
        module: module.clone(),
        user_id: session.user.id.clone(),
    };
    let answer = bridge::ask_bot(&bot.def.dir, &request).await;
    tracing::info!(
        user = %session.user.id, bot = %bot.def.slug, guild = %guild_id, module,
        ok = answer.ok, "test requested"
    );
    let outcome = if answer.ok { "sent" } else { "failed" };
    let action = format!(
        "{} test {outcome} on {}",
        module_label(&module),
        context.guild.name
    );
    audit::record(&state, &session, &bot.def.slug, action).await;
    state.notices.put(session.key(), answer);
    let to = format!("/bots/{}/servers/{guild_id}/{module}", bot.def.slug);
    Ok(Redirect::to(&to).into_response())
}

/// Marks an exported file, so a wrong file is recognized on import.
const EXPORT_FORMAT: &str = "dc.enderr.win/server-settings";
/// Largest settings file accepted.
const MAX_IMPORT: usize = 512 * 1024;

/// GET .../export — every setting of the server as a JSON file.
pub async fn export(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
) -> Page {
    let (bot, context, config) = page_data(&state, &session, &slug, &guild_id, BACKUP).await?;
    let file = json!({
        "format": EXPORT_FORMAT,
        "version": 1,
        "bot": bot.def.slug,
        "server": { "id": guild_id, "name": context.guild.name },
        "exported_at": dc_core::now(),
        "settings": config,
    });
    let body = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    let name = format!("{}-{guild_id}-settings.json", bot.def.slug);
    tracing::info!(user = %session.user.id, bot = %bot.def.slug, guild = %guild_id, "settings exported");
    let action = format!("Settings of {} exported", context.guild.name);
    audit::record(&state, &session, &bot.def.slug, action).await;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/json; charset=utf-8".to_owned(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        body + "\n",
    )
        .into_response())
}

/// The settings inside an imported file: an exported file, or the bare
/// settings object. Only the sections present replace the current ones.
fn merge_import(
    current: &GuildConfig,
    raw: &str,
    guild_id: &str,
) -> Result<(GuildConfig, Vec<String>), String> {
    let parsed: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("This is not a valid JSON file ({error})."))?;
    // The data/state.json of the former Misty bot.
    if dc_core::misty::is_state(&parsed) {
        let (sections, _) = dc_core::misty::sections(&parsed, guild_id)?;
        return merge_import(current, &Value::Object(sections).to_string(), guild_id);
    }
    let settings = match parsed.get("format") {
        Some(format) if format != EXPORT_FORMAT => {
            return Err("This file is not a server settings file of this panel.".into());
        }
        Some(_) => parsed.get("settings").cloned().unwrap_or(Value::Null),
        None => parsed,
    };
    let Value::Object(sections) = settings else {
        return Err("The file has no settings in it.".into());
    };
    let mut merged = serde_json::to_value(current).map_err(|error| error.to_string())?;
    let mut imported = Vec::new();
    for (key, value) in sections {
        // Files from before game servers: their Minecraft server.
        if key == "minecraft" && value.is_object() {
            let mut legacy = GuildConfig {
                minecraft: serde_json::from_value(value).map_err(|error| {
                    format!("The file has a value of the wrong type ({error}).")
                })?,
                ..GuildConfig::default()
            };
            legacy.sanitize();
            merged["games"] = serde_json::to_value(&legacy.games).unwrap_or_default();
            imported.push("games".to_owned());
            continue;
        }
        // Unknown keys are ignored rather than refused: newer files still load.
        if merged.get(&key).is_some() && value.is_object() {
            merged[&key] = value;
            imported.push(key);
        }
    }
    if imported.is_empty() {
        return Err("The file has no known section (welcome, rules, tickets…).".into());
    }
    let mut config: GuildConfig = serde_json::from_value(merged)
        .map_err(|error| format!("The file has a value of the wrong type ({error})."))?;
    config.sanitize();
    imported.sort();
    Ok((config, imported))
}

/// Name of a section of the settings file, as on the dashboard.
fn section_name(key: &str) -> String {
    let name = match key {
        "lock_url" => "Link lock",
        "anti_scam" => "Anti-scam",
        "automod" => "AutoMod",
        "role_panel" => "Role panel",
        "xp" => "Levels",
        "rules" => "Rules and verification",
        "github" => "GitHub activity",
        "status" => "Status panel",
        "games" => "Game servers",
        "todo" => "Staff tasks",
        "forum" => "Forum replies",
        "assistant" => "AI assistant",
        "reminders" => "Safety reminders",
        other => return capitalized(other),
    };
    name.to_owned()
}

fn capitalized(text: &str) -> String {
    let text = text.replace('_', " ");
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A setting as shown in the review: ids as channel and role names.
fn shown(value: &Value, context: &GuildContext) -> String {
    let name = |id: &str| {
        if let Some(channel) = context.channels.iter().find(|c| c.id == id) {
            format!("#{}", channel.name)
        } else if let Some(role) = context.roles.iter().find(|r| r.id == id) {
            format!("@{}", role.name)
        } else {
            id.to_owned()
        }
    };
    let text = match value {
        Value::Null => "—".to_owned(),
        Value::Bool(on) => if *on { "On" } else { "Off" }.to_owned(),
        Value::String(s) if s.is_empty() => "—".to_owned(),
        Value::String(s) if dc_core::is_snowflake(s) => name(s),
        Value::String(s) => s.replace('\n', " ⏎ "),
        Value::Array(items) if items.is_empty() => "—".to_owned(),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                // Buttons, links, websites: their label or name.
                Value::Object(map) => ["label", "name", "role", "url"]
                    .iter()
                    .find_map(|key| map.get(*key).map(|v| shown(v, context)))
                    .unwrap_or_else(|| item.to_string()),
                other => shown(other, context),
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    };
    if text.chars().count() > 160 {
        format!("{}…", text.chars().take(159).collect::<String>())
    } else {
        text
    }
}

/// Every leaf setting of a section: `(path, value)`.
fn leaves(prefix: &str, value: &Value, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}/{key}")
                };
                leaves(&path, inner, out);
            }
        }
        other => out.push((prefix.to_owned(), other.clone())),
    }
}

/// The settings an import changes, section by section.
fn changes(
    before: &GuildConfig,
    after: &GuildConfig,
    sections: &[String],
    context: &GuildContext,
) -> Vec<views::Change> {
    let (before, after) = (
        serde_json::to_value(before).unwrap_or_default(),
        serde_json::to_value(after).unwrap_or_default(),
    );
    let mut out = Vec::new();
    for section in sections {
        let (mut old, mut new) = (Vec::new(), Vec::new());
        leaves("", &before[section], &mut old);
        leaves("", &after[section], &mut new);
        for (path, value) in new {
            let previous = old
                .iter()
                .find(|(p, _)| *p == path)
                .map_or(Value::Null, |(_, v)| v.clone());
            if previous != value {
                out.push(views::Change {
                    key: format!("{section}/{path}"),
                    section: section_name(section),
                    field: capitalized(&path.replace('/', " · ")),
                    before: shown(&previous, context),
                    after: shown(&value, context),
                });
            }
        }
    }
    out
}

/// The current settings with only the accepted changes of the import
/// (`section/field/...` keys of the review).
fn apply_accepted(
    current: &GuildConfig,
    imported: &GuildConfig,
    accepted: &[String],
) -> Result<GuildConfig, String> {
    let mut result = serde_json::to_value(current).map_err(|e| e.to_string())?;
    let imported = serde_json::to_value(imported).map_err(|e| e.to_string())?;
    for key in accepted {
        let pointer = format!("/{key}");
        if let (Some(value), Some(slot)) =
            (imported.pointer(&pointer), result.pointer_mut(&pointer))
        {
            *slot = value.clone();
        }
    }
    let mut config: GuildConfig = serde_json::from_value(result).map_err(|e| e.to_string())?;
    config.sanitize();
    Ok(config)
}

/// Channel and role ids of the settings that do not exist on the server
/// (member ids are not checked).
fn unknown_ids(config: &GuildConfig, context: &GuildContext) -> usize {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) if dc_core::is_snowflake(text) => out.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(map) => map.values().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(config).unwrap_or_default();
    value["admins"]["users"] = Value::Null;
    let mut ids = Vec::new();
    walk(&value, &mut ids);
    ids.sort();
    ids.dedup();
    ids.iter()
        .filter(|id| {
            **id != context.guild.id
                && !context.channels.iter().any(|c| &c.id == *id)
                && !context.roles.iter().any(|r| &r.id == *id)
        })
        .count()
}

/// POST .../import — a settings file, uploaded or pasted.
pub async fn import(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
    mut form: Multipart,
) -> Page {
    let unreadable =
        || AppError::BadRequest("The file could not be read. It must be 512 KB at most.");
    let (mut csrf, mut file, mut pasted) = (String::new(), String::new(), String::new());
    let mut confirmed = false;
    let mut accepted: Vec<String> = Vec::new();
    while let Some(field) = form.next_field().await.map_err(|_| unreadable())? {
        let name = field.name().unwrap_or("").to_owned();
        if name == "confirm" {
            confirmed = true;
            continue;
        }
        // A change ticked in the review.
        if name == "accept" {
            let key = field.text().await.map_err(|_| unreadable())?;
            if accepted.len() < 5000 && key.len() < 200 {
                accepted.push(key);
            }
            continue;
        }
        if !matches!(name.as_str(), "csrf" | "file" | "json") {
            continue;
        }
        let bytes = field.bytes().await.map_err(|_| unreadable())?;
        if bytes.len() > MAX_IMPORT {
            return Err(unreadable());
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match name.as_str() {
            "csrf" => csrf = text,
            "file" => file = text,
            _ => pasted = text,
        }
    }
    session.check_csrf(&csrf)?;
    let (bot, context, current) = page_data(&state, &session, &slug, &guild_id, BACKUP).await?;
    let raw = if file.trim().is_empty() { pasted } else { file };
    let answer = if raw.trim().is_empty() {
        Answer {
            ok: false,
            message: "Choose a file or paste the settings first.".into(),
        }
    } else {
        match merge_import(&current, &raw, &guild_id) {
            // First step: what will change, to be confirmed.
            Ok((config, sections)) if !confirmed => {
                let changes = changes(&current, &config, &sections, &context);
                let unknown = unknown_ids(&config, &context);
                let page = views::import_review(
                    &session, &bot, &context, &current, &changes, &raw, unknown,
                );
                return Ok(page.into_response());
            }
            Ok((imported, sections)) => {
                let all = changes(&current, &imported, &sections, &context);
                let picked: Vec<&views::Change> =
                    all.iter().filter(|c| accepted.contains(&c.key)).collect();
                if picked.is_empty() {
                    state.notices.put(
                        session.key(),
                        Answer {
                            ok: false,
                            message: "No change was ticked: nothing was imported.".into(),
                        },
                    );
                    let to = format!("/bots/{}/servers/{guild_id}/{BACKUP}", bot.def.slug);
                    return Ok(Redirect::to(&to).into_response());
                }
                let keys: Vec<String> = picked.iter().map(|c| c.key.clone()).collect();
                let mut config = apply_accepted(&current, &imported, &keys)
                    .map_err(|_| AppError::BadRequest("The import could not be applied."))?;
                let mut sections: Vec<String> = keys
                    .iter()
                    .filter_map(|k| k.split('/').next())
                    .map(str::to_owned)
                    .collect();
                sections.dedup();
                let skipped = all.len() - picked.len();
                config.save(&bot.def.dir, &guild_id)?;
                tracing::warn!(
                    user = %session.user.id, bot = %bot.def.slug, guild = %guild_id,
                    sections = %sections.join(","), "settings imported"
                );
                let action = format!(
                    "Settings imported on {} ({})",
                    context.guild.name,
                    sections.join(", ")
                );
                audit::record(&state, &session, &bot.def.slug, action).await;
                let unknown = unknown_ids(&config, &context);
                let mut message = format!(
                    "{} change(s) imported ({}).",
                    picked.len(),
                    sections.join(", ")
                );
                if skipped > 0 {
                    message.push_str(&format!(" {skipped} change(s) left out."));
                }
                if unknown > 0 {
                    message.push_str(&format!(
                        " {unknown} channel or role id(s) do not exist on this server: check the sections."
                    ));
                }
                Answer { ok: true, message }
            }
            Err(message) => Answer { ok: false, message },
        }
    };
    state.notices.put(session.key(), answer);
    let to = format!("/bots/{}/servers/{guild_id}/{BACKUP}", bot.def.slug);
    Ok(Redirect::to(&to).into_response())
}

#[derive(Deserialize)]
pub struct PresetForm {
    csrf: String,
    preset: String,
}

/// POST .../preset — ready-made settings, shown in the import review
/// before anything is saved.
pub async fn preset(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
    Form(form): Form<PresetForm>,
) -> Page {
    session.check_csrf(&form.csrf)?;
    let preset = crate::presets::find(&form.preset)
        .ok_or(AppError::BadRequest("This preset does not exist."))?;
    let (bot, context, current) = page_data(&state, &session, &slug, &guild_id, BACKUP).await?;
    let raw = crate::presets::overlay(preset, &current);
    let (config, sections) = merge_import(&current, &raw, &guild_id)
        .map_err(|_| AppError::BadRequest("The preset could not be applied."))?;
    let changes = changes(&current, &config, &sections, &context);
    if changes.is_empty() {
        state.notices.put(
            session.key(),
            Answer {
                ok: true,
                message: format!(
                    "{}: everything is already set, nothing to change.",
                    preset.name
                ),
            },
        );
        let to = format!("/bots/{}/servers/{guild_id}/{BACKUP}", bot.def.slug);
        return Ok(Redirect::to(&to).into_response());
    }
    let unknown = unknown_ids(&config, &context);
    let page = views::import_review(&session, &bot, &context, &current, &changes, &raw, unknown);
    Ok(page.into_response())
}

#[derive(Deserialize)]
pub struct ResetForm {
    csrf: String,
    confirm: Option<String>,
    xp: Option<String>,
}

/// POST .../reset — the danger zone: every section back to its defaults,
/// and optionally the XP of every member erased.
pub async fn reset(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
    Form(form): Form<ResetForm>,
) -> Page {
    session.check_csrf(&form.csrf)?;
    if form.confirm.is_none() {
        return Err(AppError::BadRequest("Tick the confirmation box to reset."));
    }
    let (bot, context, _) = page_data(&state, &session, &slug, &guild_id, DANGER).await?;
    // Saved as defaults rather than deleted, so the bot notices the change
    // and takes its panels down.
    GuildConfig::default().save(&bot.def.dir, &guild_id)?;
    tracing::warn!(
        user = %session.user.id, bot = %bot.def.slug, guild = %guild_id,
        xp = form.xp.is_some(), "server settings reset"
    );
    let what = if form.xp.is_some() {
        "settings and XP"
    } else {
        "settings"
    };
    let action = format!("Every {what} of {} reset", context.guild.name);
    audit::record(&state, &session, &bot.def.slug, action).await;
    let mut answer = Answer {
        ok: true,
        message: "All settings of this server were reset.".into(),
    };
    if form.xp.is_some() {
        let request = Request::ResetXp {
            guild_id: guild_id.clone(),
        };
        let erased = bridge::ask_bot(&bot.def.dir, &request).await;
        answer = if erased.ok {
            Answer {
                ok: true,
                message: format!("{} {}", answer.message, erased.message),
            }
        } else {
            Answer {
                ok: false,
                message: format!(
                    "The settings were reset, but the XP was not erased: {}",
                    erased.message
                ),
            }
        };
    }
    state.notices.put(session.key(), answer);
    let to = format!("/bots/{}/servers/{guild_id}/{DANGER}", bot.def.slug);
    Ok(Redirect::to(&to).into_response())
}

/// POST .../leave — the danger zone: the bot leaves the server. Its
/// settings for the server are kept, in case it is invited again.
pub async fn leave(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id)): Path<(String, String)>,
    Form(form): Form<ResetForm>,
) -> Page {
    session.check_csrf(&form.csrf)?;
    if form.confirm.is_none() {
        return Err(AppError::BadRequest(
            "Tick the confirmation box to remove the bot.",
        ));
    }
    let (bot, context, _) = page_data(&state, &session, &slug, &guild_id, DANGER).await?;
    let token = bot.def.token().ok_or(AppError::NotFound)?;
    state.discord.leave_guild(&token, &guild_id).await?;
    tracing::warn!(
        user = %session.user.id, bot = %bot.def.slug, guild = %guild_id,
        "bot removed from a server"
    );
    let action = format!("Bot removed from {}", context.guild.name);
    audit::record(&state, &session, &bot.def.slug, action).await;
    let message = format!("{} has left {}.", bot.def.name, context.guild.name);
    state
        .notices
        .put(session.key(), Answer { ok: true, message });
    Ok(Redirect::to(&format!("/bots/{}/servers", bot.def.slug)).into_response())
}

/// GET .../preview/{image} — the images of the bot, drawn with the logged-in
/// user's own name and avatar.
pub async fn preview(
    State(state): State<AppState>,
    session: Session,
    Path((slug, guild_id, image)): Path<(String, String, String)>,
) -> Page {
    if !dc_core::is_snowflake(&guild_id) {
        return Err(AppError::NotFound);
    }
    let def = owned_bot(&state, &session, &slug).await?;
    let user = &session.user;
    let name = user.display_name().to_owned();
    let avatar = || state.discord.avatar_png(&user.id, user.avatar.as_deref());

    // The server, from the cache shared with the settings pages.
    let context = || async {
        let token = def.token().ok_or(AppError::NotFound)?;
        state
            .discord
            .guild_context(&token, &guild_id)
            .await
            .map_err(|_| AppError::NotFound)
    };
    let svg = match image.as_str() {
        // Banner of a panel, drawn from the saved settings.
        "banner-releases.png" => {
            // A sample version of the repository, with its owner's picture.
            let config = GuildConfig::load(&def.dir, &guild_id)?;
            let releases = &config.releases;
            let (owner, project) = releases
                .repo
                .split_once('/')
                .filter(|(owner, name)| !owner.is_empty() && !name.is_empty())
                .unwrap_or(("", "Project"));
            let logo = if owner.is_empty() {
                None
            } else {
                state.discord.github_picture(owner).await
            };
            let subtitle = if owner.is_empty() {
                "Winter update · Nov 11, 2026".to_owned()
            } else {
                format!("Winter update · Nov 11, 2026 · by {owner}")
            };
            let chips = [
                cards::Chip::Text("12 commits since v1.1.0".into()),
                cards::Chip::Lines(1204, 310),
                cards::Chip::Text("18 files changed".into()),
            ];
            cards::release(&cards::ReleaseCard {
                label: "New version",
                project,
                version: "v1.2.0",
                subtitle: &subtitle,
                chips: &chips,
                logo: logo.as_deref(),
                accent: releases.look.color_or(0x6F9CFF),
            })
        }
        "ticket-intro.png" => {
            let config = GuildConfig::load(&def.dir, &guild_id)?;
            let tickets = &config.tickets;
            let (_, english, _, priority_color) =
                dc_core::guild::TICKET_PRIORITIES[dc_core::guild::DEFAULT_PRIORITY];
            let color = if tickets.priority {
                priority_color
            } else {
                tickets.look.color_or(0xEDEDED)
            };
            let subtitle = if tickets.priority {
                format!("Priority: {english}")
            } else {
                String::new()
            };
            let topic = tickets.topics.first().map_or("New ticket", String::as_str);
            cards::hero("Ticket #0001", topic, &subtitle, color)
        }
        "banner-rules.png"
        | "banner-verification.png"
        | "banner-tickets.png"
        | "banner-resources.png"
        | "banner-roles.png"
        | "banner-todo.png" => {
            let config = GuildConfig::load(&def.dir, &guild_id)?;
            let (look, title) = match image.as_str() {
                "banner-rules.png" => (&config.rules.look, &config.rules.title),
                "banner-verification.png" => {
                    (&config.rules.verify_look, &config.rules.verify_title)
                }
                "banner-tickets.png" => (&config.tickets.look, &config.tickets.title),
                "banner-todo.png" => (&config.todo.look, &config.todo.title),
                "banner-resources.png" => (&config.resources.look, &config.resources.title),
                _ => (&config.role_panel.look, &config.role_panel.title),
            };
            let label = if look.label.is_empty() {
                def.name.as_str()
            } else {
                look.label.as_str()
            };
            cards::hero(label, title, &look.subtitle, look.color_or(0xEDEDED))
        }
        "close-dms.png" => {
            let png = dc_core::tips::CLOSE_DMS_PNG;
            return Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response());
        }
        // Banners of the welcome DM and of the safety reminder.
        "dm-banner-en.png" | "dm-banner-fr.png" => {
            let server = context().await?.guild.name.clone();
            let title = if image == "dm-banner-fr.png" {
                format!("Bienvenue sur {server}")
            } else {
                format!("Welcome to {server}")
            };
            cards::banner(Tone::Info, &def.name, &title, "")
        }
        "reminder-en.png" | "reminder-fr.png" => {
            let title = dc_core::tips::reminder_title(image == "reminder-fr.png");
            cards::banner(Tone::Warning, &def.name, title, "")
        }
        "captcha.png" => render::captcha(&render::captcha_code()),
        "rank.png" => {
            let picture = avatar().await;
            render::rank(&render::RankCard {
                name: &name,
                rank: 3,
                level: 12,
                xp_in_level: 340,
                xp_for_level: 1420,
                total_xp: 15_730,
                picture: picture.as_deref(),
            })
        }
        "welcome.png" => {
            let context = context().await?;
            let guild = &context.guild;
            let picture = avatar().await;
            let subtitle = format!(
                "Member #{} · {}",
                dc_core::thousands(guild.approximate_member_count.unwrap_or(1)),
                guild.name
            );
            render::welcome(&name, &subtitle, picture.as_deref())
        }
        _ => return Err(AppError::NotFound),
    };
    // Drawn with the bot's card background, as the bot sends it.
    let background = crate::routes::background(&def);
    let png = tokio::task::spawn_blocking(move || render::png_with(&svg, background.as_ref()))
        .await
        .map_err(std::io::Error::other)?
        .map_err(std::io::Error::other)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLE: &str = "175928847299117063";
    const CHANNEL: &str = "175928847299117064";

    fn saved(module: &str, form: GuildForm) -> GuildConfig {
        let mut config = GuildConfig::default();
        apply_form(&mut config, module, form);
        config.sanitize();
        config
    }

    #[test]
    fn admins_form() {
        let config = saved(
            "admins",
            GuildForm {
                users: format!("{ROLE}, abc\n{CHANNEL} {ROLE}"),
                roles: vec![ROLE.into(), "<script>".into()],
                ..Default::default()
            },
        );
        assert_eq!(config.admins.users, vec![ROLE, CHANNEL]);
        assert_eq!(config.admins.roles, vec![ROLE]);
    }

    fn merge_import_test(
        current: &GuildConfig,
        raw: &str,
    ) -> Result<(GuildConfig, Vec<String>), String> {
        merge_import(current, raw, "175928847299117063")
    }

    #[test]
    fn import_review_lists_changes() {
        let context = GuildContext {
            guild: crate::discord::GuildDetail {
                id: "1".into(),
                name: "S".into(),
                icon: None,
                approximate_member_count: None,
            },
            channels: vec![],
            roles: vec![],
        };
        let mut current = GuildConfig::default();
        current.sanitize();
        let (after, sections) = merge_import_test(
            &current,
            r#"{"twitch":{"enabled":true,"logins":["junkocry"]},"logs":{}}"#,
        )
        .unwrap();
        let list = changes(&current, &after, &sections, &context);
        let twitch: Vec<_> = list.iter().filter(|c| c.section == "Twitch").collect();
        assert!(
            twitch
                .iter()
                .any(|c| c.field == "Enabled" && c.before == "Off" && c.after == "On")
        );
        assert!(
            twitch
                .iter()
                .any(|c| c.field == "Logins" && c.before == "—" && c.after == "junkocry")
        );
        // An empty section changes nothing.
        assert!(!list.iter().any(|c| c.section == "Logs"));

        // Only the ticked changes are applied.
        let keys = vec!["twitch/logins".to_owned()];
        let applied = apply_accepted(&current, &after, &keys).unwrap();
        assert_eq!(applied.twitch.logins, vec!["junkocry"]);
        assert!(!applied.twitch.enabled);
    }

    #[test]
    fn forum_thread_and_redirect_forms() {
        let config = saved(
            "forum",
            GuildForm {
                enabled: Some("on".into()),
                channels: vec![CHANNEL.into()],
                text: "Thanks {user}!".into(),
                ..Default::default()
            },
        );
        assert!(config.forum.enabled);
        assert_eq!(config.forum.channels, vec![CHANNEL]);
        assert_eq!(config.forum.message, "Thanks {user}!");
        let config = saved(
            "forum",
            GuildForm {
                link_label: vec!["Bugs".into(), "".into(), "Guide".into()],
                link_url: vec![
                    "https://mistly.cc/bugs".into(),
                    "https://x.y".into(),
                    "notalink".into(),
                ],
                ..Default::default()
            },
        );
        assert_eq!(config.forum.buttons.len(), 1);

        let config = saved(
            "welcome",
            GuildForm {
                thread: Some("on".into()),
                thread_name: "Hi {name}".into(),
                ..Default::default()
            },
        );
        assert!(config.welcome.thread);
        assert_eq!(config.welcome.thread_name, "Hi {name}");

        let config = saved(
            "tickets",
            GuildForm {
                title: "Support".into(),
                redirect_topic: vec!["Report a bug".into(), "".into(), "idea".into()],
                redirect_url: vec![
                    "https://mistly.cc/bugs".into(),
                    "".into(),
                    "http://x".into(),
                ],
                redirect_text: vec!["".into(), "".into(), "".into()],
                ..Default::default()
            },
        );
        assert_eq!(config.tickets.redirects.len(), 1);
        assert_eq!(config.tickets.redirects[0].url, "https://mistly.cc/bugs");
    }

    #[test]
    fn misty_state_imports() {
        let state = serde_json::json!({
            "guilds": { "1474887049726267434": {
                "releases": { "enabled": true, "channel": 1474887049726267001_u64 },
                "smp": { "enabled": true, "address": "play.misty.fr" }
            } },
            "cursors": {}
        });
        let (config, sections) =
            merge_import_test(&GuildConfig::default(), &state.to_string()).unwrap();
        assert!(
            sections.contains(&"releases".to_owned()) && sections.contains(&"games".to_owned())
        );
        assert_eq!(
            config.releases.channel.as_deref(),
            Some("1474887049726267001")
        );
        assert_eq!(config.releases.repo, "Misty-MC/Misty");
        assert_eq!(config.games.servers[0].address, "play.misty.fr");
    }

    #[test]
    fn integration_forms() {
        let config = saved(
            "github",
            GuildForm {
                enabled: Some("on".into()),
                channel: CHANNEL.into(),
                repos: "Misty-MC/Misty, https://github.com/Misty-MC/Misty-Web\nbad".into(),
                events: vec!["push".into(), "star".into(), "nope".into()],
                threads: Some("on".into()),
                hide_bar: Some("on".into()),
                ..Default::default()
            },
        );
        assert_eq!(
            config.github.repos,
            vec!["Misty-MC/Misty", "Misty-MC/Misty-Web"]
        );
        assert_eq!(config.github.events, vec!["push", "star"]);
        // A switch left off is saved off; the side bar can be hidden.
        assert!(!config.github.stats && config.github.threads && config.github.hide_bar);
        let config = saved(
            "releases",
            GuildForm {
                repo: "Misty-MC/Misty".into(),
                hide_bar: Some("on".into()),
                ..Default::default()
            },
        );
        assert!(config.releases.look.hide_bar);
        let config = saved(
            "status",
            GuildForm {
                sites: "Site | https://misty-launcher.online/\nAPI = https://misty-launcher.online/api/latest\nbroken".into(),
                ..Default::default()
            },
        );
        assert_eq!(config.status.sites.len(), 2);
        let config = saved(
            "games",
            GuildForm {
                enabled: Some("on".into()),
                game_kind: vec!["minecraft".into(), "rust".into(), "minecraft".into()],
                game_address: vec![
                    "play.misty.fr".into(),
                    "rust.example.com:28017".into(),
                    "".into(),
                ],
                game_name: vec!["".into(), "Rust Main".into(), "".into()],
                game_channel: vec![CHANNEL.into(), "".into(), "".into()],
                game_description: vec!["".into(), "Wipe on Thursdays".into(), "".into()],
                game_players: vec!["no".into(), "yes".into(), "yes".into()],
                ..Default::default()
            },
        );
        let servers = &config.games.servers;
        assert!(config.games.enabled);
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].name, "Minecraft server");
        assert!(!servers[0].show_players);
        assert_eq!(servers[0].channel.as_deref(), Some(CHANNEL));
        assert_eq!(servers[1].kind, dc_core::guild::GameKind::Rust);
        assert_eq!(servers[1].name, "Rust Main");

        // A file exported before game servers.
        let old =
            serde_json::json!({ "minecraft": { "enabled": true, "address": "play.misty.fr" } });
        let (config, sections) =
            merge_import_test(&GuildConfig::default(), &old.to_string()).unwrap();
        assert_eq!(sections, vec!["games"]);
        assert_eq!(config.games.servers[0].address, "play.misty.fr");
    }

    #[test]
    fn import_merges_sections() {
        let mut current = GuildConfig::default();
        current.logs.enabled = true;
        let exported = json!({
            "format": EXPORT_FORMAT,
            "settings": { "twitch": { "enabled": true, "logins": ["JunkoCry"] }, "nonsense": { "x": 1 } }
        })
        .to_string();
        let (config, sections) = merge_import_test(&current, &exported).unwrap();
        assert_eq!(sections, vec!["twitch"]);
        assert!(config.twitch.enabled && config.logs.enabled);
        assert_eq!(config.twitch.logins, vec!["junkocry"]);

        let bare = r#"{"anti_scam":{"invites":true}}"#;
        assert!(
            merge_import_test(&current, bare)
                .unwrap()
                .0
                .anti_scam
                .invites
        );
        assert!(merge_import_test(&current, "nope").is_err());
        assert!(merge_import_test(&current, r#"{"format":"other","settings":{}}"#).is_err());
        assert!(merge_import_test(&current, r#"{"twitch":{"enabled":"yes"}}"#).is_err());
        assert!(merge_import_test(&current, r#"{"x":{}}"#).is_err());

        let shipped = include_str!("../../../bots/scanline/import/scanline-settings.json");
        let (config, sections) = merge_import_test(&GuildConfig::default(), shipped).unwrap();
        assert!(sections.len() >= 8);
        assert!(config.anti_scam.insider && config.role_panel.buttons.len() == 5);
        assert!(config.rules.verifying() && config.rules.verify_channel.is_none());
    }

    #[test]
    fn rules_form() {
        let other = "175928847299117065";
        let config = saved(
            "verification",
            GuildForm {
                enabled: Some("on".into()),
                verification: "activity".into(),
                role: ROLE.into(),
                remove_role: other.into(),
                captcha_style: "slide".into(),
                ..Default::default()
            },
        );
        assert_eq!(config.rules.verification, "activity");
        assert_eq!(config.rules.verified_role.as_deref(), Some(ROLE));
        assert_eq!(config.rules.remove_role.as_deref(), Some(other));
        assert_eq!(config.rules.captcha_style, "slide");
    }

    #[test]
    fn scanline_sections() {
        let config = saved(
            "roles",
            GuildForm {
                enabled: Some("on".into()),
                channel: CHANNEL.into(),
                title: "Roles".into(),
                button_role: vec![ROLE.into(), "".into()],
                button_label: vec!["FR".into(), "skipped".into()],
                button_emoji: vec!["🇫🇷".into(), "".into()],
                button_description: vec!["".into(), "".into()],
                ..Default::default()
            },
        );
        assert_eq!(config.role_panel.buttons.len(), 1);
        assert_eq!(config.role_panel.buttons[0].label, "FR");

        let config = saved(
            "links",
            GuildForm {
                enabled: Some("on".into()),
                scope: "listed".into(),
                listed_channels: vec![CHANNEL.into()],
                x_channels: vec![CHANNEL.into()],
                review_channel: CHANNEL.into(),
                timeout: "60".into(),
                ..Default::default()
            },
        );
        assert_eq!(config.lock_url.scope, "listed");
        assert_eq!(config.lock_url.timeout_secs, 60);
        assert_eq!(config.lock_url.review_channel.as_deref(), Some(CHANNEL));

        let config = saved(
            "welcome",
            GuildForm {
                dm_enabled: Some("on".into()),
                link_label: vec!["Axiom".into(), "bad".into(), "Fomo".into()],
                link_url: vec![
                    "https://axiom.trade/@x".into(),
                    "".into(),
                    "https://fomo.family/r/x".into(),
                ],
                ..Default::default()
            },
        );
        assert!(config.welcome.dm_enabled && !config.welcome.dm_safety);
        assert_eq!(config.welcome.dm_links.len(), 2);

        let config = saved(
            "twitch",
            GuildForm {
                enabled: Some("on".into()),
                logins: "dh_trenches\nJunkoCry\n".into(),
                ..Default::default()
            },
        );
        assert_eq!(config.twitch.logins, vec!["dh_trenches", "junkocry"]);
    }

    #[test]
    fn join_mentions() {
        let config = saved(
            "welcome",
            GuildForm {
                channels: vec![CHANNEL.into(), ROLE.into(), "x".into()],
                ping_seconds: "999".into(),
                ..Default::default()
            },
        );
        assert_eq!(config.welcome.ping_channels, vec![ROLE, CHANNEL]);
        assert_eq!(config.welcome.ping_seconds, 60);
        // Works even with the welcome message off.
        assert!(!config.welcome.enabled);
    }

    #[test]
    fn unticked_checkboxes_turn_things_off() {
        let mut config = GuildConfig::default();
        config.welcome.enabled = true;
        apply_form(&mut config, "welcome", GuildForm::default());
        config.sanitize();
        assert!(!config.welcome.enabled && !config.welcome.image);
        // An emptied text falls back to the default instead of staying blank.
        assert!(!config.welcome.message.is_empty());
        assert_eq!(config.welcome.channel, None);
    }

    #[test]
    fn a_section_only_touches_its_own_settings() {
        let form = GuildForm {
            enabled: Some("on".into()),
            channel: CHANNEL.into(),
            ..Default::default()
        };
        let config = saved("logs", form);
        assert!(config.logs.enabled && !config.logs.message_delete);
        assert_eq!(config.logs.channel.as_deref(), Some(CHANNEL));
        assert_eq!(config.welcome, GuildConfig::default().welcome);
        assert_eq!(config.xp, GuildConfig::default().xp);
    }

    #[test]
    fn several_release_alerts() {
        let config = saved(
            "releases",
            GuildForm {
                enabled: Some("on".into()),
                repo: "Misty-MC/Misty".into(),
                channel: CHANNEL.into(),
                alert_repo: vec!["https://github.com/Misty-MC/Misty-Web".into(), "".into()],
                alert_channel: vec![CHANNEL.into(), CHANNEL.into()],
                alert_role: vec![ROLE.into(), "".into()],
                alert_pre: vec!["yes".into(), "no".into()],
                alert_download: vec!["https://mistly.cc/".into(), "".into()],
                ..Default::default()
            },
        );
        let alerts = &config.releases.alerts;
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].repo, "Misty-MC/Misty-Web");
        assert_eq!(alerts[0].role.as_deref(), Some(ROLE));
        assert!(alerts[0].prereleases);
        assert_eq!(config.releases.all_alerts().len(), 2);
    }

    #[test]
    fn levels_form() {
        let config = saved(
            "levels",
            GuildForm {
                enabled: Some("on".into()),
                min_xp: "10".into(),
                max_xp: "abc".into(),
                cooldown: "999999".into(),
                announce: "nowhere".into(),
                reward_level: vec!["5".into(), "".into(), "10".into()],
                reward_role: vec![ROLE.into(), ROLE.into(), "".into()],
                ..Default::default()
            },
        );
        assert_eq!(
            (config.xp.min_xp, config.xp.max_xp, config.xp.cooldown_secs),
            (10, 25, 3600)
        );
        assert_eq!(config.xp.announce, "same");
        let expected = Reward {
            level: 5,
            role: ROLE.into(),
        };
        assert_eq!(config.xp.rewards, vec![expected]);
    }

    #[test]
    fn links_and_tickets_lists() {
        let form = GuildForm {
            domains: "https://YouTube.com/x\n\n  tenor.com \nbad".into(),
            ..Default::default()
        };
        let config = saved("links", form);
        assert_eq!(
            config.lock_url.allowed_domains,
            vec!["tenor.com", "youtube.com"]
        );

        let form = GuildForm {
            topics: "Billing\n\nReport a member\n".into(),
            max_open: "50".into(),
            ..Default::default()
        };
        let config = saved("tickets", form);
        assert_eq!(config.tickets.topics, vec!["Billing", "Report a member"]);
        assert_eq!(config.tickets.max_open, 5);
    }
}
