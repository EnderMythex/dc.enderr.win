//! AutoMod: anti-spam, anti-mention spam, blocked words and anti-raid, on
//! every bot.
//!
//! - Spam, mentions and words are Discord's own AutoMod rules: the bot
//!   creates them, keeps them in line with the dashboard and deletes them
//!   when turned off. Discord blocks the message before anyone sees it. Only
//!   one rule of the spam, mention and preset kinds can exist on a server:
//!   when the server already has one, the bot takes it over (and leaves it
//!   alone when the protection is turned off).
//! - Flood (many messages, or the same text again and again) and raids (many
//!   members joining at once) are watched by the bot itself. A raid pauses
//!   the server's invites (and DMs between members) with Discord's "incident
//!   actions", and can kick the members who joined during it.

use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use dc_core::{cards::Tone, guild::AutoMod};
use futures_util::future::join_all;
use serde_json::{Value, json};

use crate::{
    antiscam,
    app::{App, iso8601, roles_of, str_of},
    logs,
    ui::Msg,
};

const KEYWORD: u64 = 1;
const SPAM: u64 = 3;
const PRESET: u64 = 4;
const MENTIONS: u64 = 5;
/// How long a repeated text counts as a duplicate.
const DUPLICATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_TRACKED: usize = 5000;

// ---------------------------------------------------------------- Discord rules

fn kind_label(kind: u64) -> &'static str {
    match kind {
        SPAM => "Anti-spam",
        MENTIONS => "Anti-mention spam",
        KEYWORD => "Blocked words",
        _ => "Blocked word lists",
    }
}

/// The rule wanted for each kind, `None` when that protection is off.
fn wanted_rules(
    automod: &AutoMod,
    admin_roles: &[String],
    ticket_category: Option<&str>,
    bot_name: &str,
) -> Vec<(u64, Option<Value>)> {
    let mut exempt_roles: Vec<String> = automod.exempt_roles.clone();
    for role in admin_roles {
        if !exempt_roles.contains(role) {
            exempt_roles.push(role.clone());
        }
    }
    exempt_roles.truncate(dc_core::guild::MAX_AUTOMOD_ROLES);
    let mut exempt_channels = automod.exempt_channels.clone();
    // Ticket channels (their category): members paste the scam they report.
    if let Some(category) = ticket_category
        && !exempt_channels.iter().any(|id| id == category)
    {
        exempt_channels.insert(0, category.to_owned());
    }
    exempt_channels.truncate(dc_core::guild::MAX_AUTOMOD_CHANNELS);

    let actions = |timeout: u32| {
        let mut block = json!({ "type": 1 });
        if !automod.block_message.is_empty() {
            block["metadata"] = json!({ "custom_message": automod.block_message });
        }
        let mut actions = vec![block];
        if let Some(channel) = &automod.alert_channel {
            actions.push(json!({ "type": 2, "metadata": { "channel_id": channel } }));
        }
        if timeout > 0 {
            actions.push(json!({ "type": 3, "metadata": { "duration_seconds": timeout } }));
        }
        actions
    };
    let rule = |kind: u64, metadata: Value, timeout: u32| {
        let name: String = format!("{} · {bot_name}", kind_label(kind))
            .chars()
            .take(100)
            .collect();
        json!({
            "name": name,
            "event_type": 1,
            "trigger_type": kind,
            "trigger_metadata": metadata,
            "actions": actions(timeout),
            "enabled": true,
            "exempt_roles": exempt_roles,
            "exempt_channels": exempt_channels,
        })
    };

    let has_words = !automod.keywords.is_empty() || !automod.regex.is_empty();
    let presets = automod.preset_ids();
    vec![
        // Discord refuses a timeout on its spam rule.
        (SPAM, automod.spam.then(|| rule(SPAM, json!({}), 0))),
        (
            MENTIONS,
            automod.mentions.then(|| {
                rule(
                    MENTIONS,
                    json!({
                        "mention_total_limit": automod.mention_limit,
                        "mention_raid_protection_enabled": automod.mention_raid,
                    }),
                    automod.mention_timeout_secs,
                )
            }),
        ),
        (
            KEYWORD,
            (automod.words && has_words).then(|| {
                rule(
                    KEYWORD,
                    json!({
                        "keyword_filter": automod.keywords,
                        "regex_patterns": automod.regex,
                        "allow_list": automod.allowed_words,
                    }),
                    automod.word_timeout_secs,
                )
            }),
        ),
        // Discord refuses a timeout on its preset rule.
        (
            PRESET,
            (automod.words && !presets.is_empty()).then(|| {
                rule(
                    PRESET,
                    json!({ "presets": presets, "allow_list": automod.allowed_words }),
                    0,
                )
            }),
        ),
    ]
}

/// Serializes the syncs of each server.
static SYNCING: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Mutex::default);

/// What was last applied on each server, to skip unchanged settings.
static APPLIED: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);

fn fingerprint(rules: &[(u64, Option<Value>)]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for (kind, rule) in rules {
        kind.hash(&mut hasher);
        rule.as_ref().map(Value::to_string).hash(&mut hasher);
    }
    hasher.finish()
}

/// Brings the server's AutoMod rules in line with the settings. Called when
/// the bot joins or connects to a server, and when its settings change.
pub async fn sync(app: &App, guild: &str) {
    // One sync at a time per server: two at once would edit a rule the
    // other one just deleted.
    let lock = SYNCING
        .lock()
        .unwrap()
        .entry(guild.to_owned())
        .or_default()
        .clone();
    let _guard = lock.lock().await;
    let config = app.config(guild);
    let tickets = &config.tickets;
    let ticket_category = tickets.category.as_deref().filter(|_| tickets.enabled);
    let wanted = wanted_rules(
        &config.automod,
        &config.admins.roles,
        ticket_category,
        &app.name,
    );
    let fingerprint = fingerprint(&wanted);
    if APPLIED.lock().unwrap().get(guild) == Some(&fingerprint) {
        return;
    }
    let anything_wanted = wanted.iter().any(|(_, rule)| rule.is_some());
    let existing = match app
        .api
        .get(&format!("/guilds/{guild}/auto-moderation/rules"))
        .await
    {
        Ok(rules) => rules.as_array().cloned().unwrap_or_default(),
        Err(error) => {
            if anything_wanted {
                report_failure(app, guild, &error.user_message()).await;
            } else {
                // Nothing to manage (and maybe no Manage Server permission).
                APPLIED
                    .lock()
                    .unwrap()
                    .insert(guild.to_owned(), fingerprint);
            }
            return;
        }
    };
    let me = app.user_id().to_owned();
    let mut failures = Vec::new();
    for (kind, rule) in wanted {
        let of_kind = |rule: &&Value| rule["trigger_type"].as_u64() == Some(kind);
        let mine = existing
            .iter()
            .filter(of_kind)
            .find(|rule| str_of(rule, "creator_id") == me);
        // One spam, mention or preset rule per server: take over the existing one.
        let current = mine.or_else(|| {
            (kind != KEYWORD)
                .then(|| existing.iter().find(of_kind))
                .flatten()
        });
        let path = |rule: &Value| {
            format!(
                "/guilds/{guild}/auto-moderation/rules/{}",
                str_of(rule, "id")
            )
        };
        let rules_path = format!("/guilds/{guild}/auto-moderation/rules");
        let create = async |body: &Value| app.api.post(&rules_path, body).await;
        let (action, result) = match (rule, current) {
            (Some(body), Some(current)) => {
                let mut changes = body.clone();
                if let Some(fields) = changes.as_object_mut() {
                    fields.remove("trigger_type");
                }
                let reason = "AutoMod settings changed on the dashboard";
                match app.api.patch(&path(current), &changes, Some(reason)).await {
                    // Gone in the meantime (deleted by hand): created again.
                    Err(error) if error.is_not_found() => ("create", create(&body).await),
                    other => ("update", other),
                }
            }
            (Some(body), None) => ("create", create(&body).await),
            (None, Some(current)) if str_of(current, "creator_id") == me => {
                let reason = "AutoMod protection turned off on the dashboard";
                match app.api.delete(&path(current), Some(reason)).await {
                    Err(error) if error.is_not_found() => ("delete", Ok(Value::Null)),
                    other => ("delete", other),
                }
            }
            (None, _) => ("none", Ok(Value::Null)),
        };
        if let Err(error) = result {
            tracing::warn!(guild, kind, action, %error, "AutoMod rule not applied");
            failures.push(format!("{}: {}", kind_label(kind), error.user_message()));
        }
    }
    if failures.is_empty() {
        APPLIED
            .lock()
            .unwrap()
            .insert(guild.to_owned(), fingerprint);
    } else {
        report_failure(app, guild, &failures.join("\n")).await;
    }
}

async fn report_failure(app: &App, guild: &str, details: &str) {
    let text = format!(
        "The AutoMod rules of the dashboard could not be applied. The bot needs the **Manage Server** \
         permission; a keyword or regular expression may also be refused by Discord.\n{details}"
    );
    logs::moderation(app, guild, "AutoMod not applied", &text).await;
    alert(app, guild, "AutoMod not applied", &text).await;
}

/// Posts in the AutoMod alert channel, when there is one.
async fn alert(app: &App, guild: &str, title: &str, text: &str) {
    let config = app.config(guild);
    let Some(channel) = &config.automod.alert_channel else {
        return;
    };
    let msg = Msg::banner(Tone::Warning, title, text, Vec::new());
    if let Err(error) = app.api.send_message(channel, &msg).await {
        tracing::warn!(guild, %error, "AutoMod alert failed");
    }
}

// ---------------------------------------------------------------- flood

struct Sent {
    at: Instant,
    channel: String,
    id: String,
    text: Option<u64>,
}

/// Recent messages of each member, by `(server, member)`.
type SentByMember = HashMap<(String, String), VecDeque<Sent>>;

static SENT: LazyLock<Mutex<SentByMember>> = LazyLock::new(Mutex::default);

fn text_key(content: &str) -> Option<u64> {
    let text = content
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    (!text.is_empty()).then(|| {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        hasher.finish()
    })
}

/// Records a message; returns the messages to delete when it is a flood.
fn record(
    rules: &AutoMod,
    key: (String, String),
    sent: Sent,
    now: Instant,
) -> Option<Vec<(String, String)>> {
    let mut all = SENT.lock().unwrap();
    if all.len() > MAX_TRACKED {
        all.retain(|_, list| {
            list.back()
                .is_some_and(|last| now.duration_since(last.at) < DUPLICATE_WINDOW)
        });
    }
    let window = Duration::from_secs(rules.flood_secs.into());
    let list = all.entry(key.clone()).or_default();
    let text = sent.text;
    list.push_back(sent);
    while list
        .front()
        .is_some_and(|first| now.duration_since(first.at) > window.max(DUPLICATE_WINDOW))
    {
        list.pop_front();
    }
    let fast = list
        .iter()
        .filter(|m| now.duration_since(m.at) <= window)
        .count();
    let same = text.map_or(0, |text| {
        list.iter().filter(|m| m.text == Some(text)).count()
    });
    let flood = fast >= rules.flood_messages as usize
        || (rules.flood_duplicates > 0 && same >= rules.flood_duplicates as usize);
    if !flood {
        return None;
    }
    let list = all.remove(&key).unwrap_or_default();
    Some(list.into_iter().map(|m| (m.channel, m.id)).collect())
}

fn exempt(app: &App, guild: &str, rules: &AutoMod, message: &Value) -> bool {
    let roles = roles_of(&message["member"]);
    rules
        .exempt_channels
        .iter()
        .any(|id| id == str_of(message, "channel_id"))
        || rules.exempt_roles.iter().any(|role| roles.contains(role))
        || app.is_staff(guild, str_of(&message["author"], "id"), &roles)
}

/// Flood check of a new message. `true` when it was removed.
pub async fn check_flood(app: &App, guild: &str, message: &Value) -> bool {
    let config = app.config(guild);
    let rules = &config.automod;
    if !rules.flood || exempt(app, guild, rules, message) {
        return false;
    }
    let user = str_of(&message["author"], "id").to_owned();
    let sent = Sent {
        at: Instant::now(),
        channel: str_of(message, "channel_id").to_owned(),
        id: str_of(message, "id").to_owned(),
        text: text_key(str_of(message, "content")),
    };
    let Some(messages) = record(
        rules,
        (guild.to_owned(), user.clone()),
        sent,
        Instant::now(),
    ) else {
        return false;
    };
    let deletions = messages
        .iter()
        .map(|(channel, id)| app.api.delete_message(channel, id));
    let reason = "Flood: too many messages in a short time";
    let timeout = async {
        rules.flood_timeout_secs > 0
            && antiscam::timeout(app, guild, &user, rules.flood_timeout_secs.into(), reason).await
    };
    let (_, timed_out) = tokio::join!(join_all(deletions), timeout);
    let text = format!(
        "**Member:** <@{user}>\n**Channel:** <#{}>\n**Messages removed:** {}\n**Result:** {}",
        str_of(message, "channel_id"),
        messages.len(),
        if timed_out {
            format!(
                "timed out for {}",
                crate::app::format_duration(rules.flood_timeout_secs.into())
            )
        } else if rules.flood_timeout_secs > 0 {
            "NOT timed out: check my permissions and role position".to_owned()
        } else {
            "messages removed".to_owned()
        }
    );
    logs::moderation(app, guild, "Flood stopped", &text).await;
    alert(app, guild, "Flood stopped", &text).await;
    true
}

// ---------------------------------------------------------------- raids

#[derive(Default)]
struct RaidWatch {
    joins: VecDeque<(Instant, String)>,
    until: Option<Instant>,
}

static RAIDS: LazyLock<Mutex<HashMap<String, RaidWatch>>> = LazyLock::new(Mutex::default);

enum Join {
    Calm,
    /// The raid starts: these members joined during it.
    Started(Vec<String>),
    /// Already in a raid.
    During,
}

fn record_join(rules: &AutoMod, guild: &str, user: &str, now: Instant) -> Join {
    let mut all = RAIDS.lock().unwrap();
    let watch = all.entry(guild.to_owned()).or_default();
    if watch.until.is_some_and(|until| now < until) {
        return Join::During;
    }
    let window = Duration::from_secs(rules.raid_secs.into());
    watch.joins.push_back((now, user.to_owned()));
    while watch
        .joins
        .front()
        .is_some_and(|(at, _)| now.duration_since(*at) > window)
    {
        watch.joins.pop_front();
    }
    if watch.joins.len() < rules.raid_joins as usize {
        return Join::Calm;
    }
    watch.until = Some(now + Duration::from_secs(u64::from(rules.raid_pause_minutes) * 60));
    Join::Started(watch.joins.drain(..).map(|(_, user)| user).collect())
}

async fn kick(app: &App, guild: &str, user: &str) -> bool {
    app.api
        .delete(
            &format!("/guilds/{guild}/members/{user}"),
            Some("Anti-raid: joined during a raid"),
        )
        .await
        .is_ok()
}

/// A member joined. Starts the raid protection when too many join at once.
pub async fn on_member_add(app: &App, guild: &str, member: &Value) {
    let config = app.config(guild);
    let rules = &config.automod;
    if !rules.raid || member["user"]["bot"] == true {
        return;
    }
    let user = str_of(&member["user"], "id");
    match record_join(rules, guild, user, Instant::now()) {
        Join::Calm => {}
        Join::During => {
            if rules.raid_kick {
                kick(app, guild, user).await;
            }
        }
        Join::Started(raiders) => {
            let until = iso8601(dc_core::now() + i64::from(rules.raid_pause_minutes) * 60);
            let mut body = json!({ "invites_disabled_until": until });
            if rules.raid_pause_dms {
                body["dms_disabled_until"] = json!(until);
            }
            let paused = app
                .api
                .put(
                    &format!("/guilds/{guild}/incident-actions"),
                    &body,
                    Some("Anti-raid: too many members joining at once"),
                )
                .await;
            let kicked = if rules.raid_kick {
                let kicks = raiders.iter().map(|user| kick(app, guild, user));
                join_all(kicks).await.into_iter().filter(|ok| *ok).count()
            } else {
                0
            };
            let pause = crate::app::format_duration(i64::from(rules.raid_pause_minutes) * 60);
            let mut text = format!(
                "**{}** members joined within {} seconds.\n",
                raiders.len(),
                rules.raid_secs
            );
            text.push_str(&match &paused {
                Ok(_) if rules.raid_pause_dms => {
                    format!("Invites and DMs between members are paused for {pause}.")
                }
                Ok(_) => format!("Invites are paused for {pause}."),
                Err(error) => format!(
                    "Invites could NOT be paused (the bot needs Manage Server): {}",
                    error.user_message()
                ),
            });
            if rules.raid_kick {
                text.push_str(&format!(
                    "\n{kicked} of them kicked; members joining until the end of the pause are kicked too."
                ));
            }
            let mentions: Vec<String> =
                raiders.iter().take(30).map(|u| format!("<@{u}>")).collect();
            text.push_str(&format!("\n**Members:** {}", mentions.join(" ")));
            text.push_str("\n-# Resume invites early in Server Settings › Invites (or the shield in the member list).");
            logs::moderation(app, guild, "Raid detected", &text).await;
            alert(app, guild, "🚨 Raid detected", &text).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_follow_the_settings() {
        let mut automod = AutoMod::default();
        let none = wanted_rules(&automod, &[], None, "Bot");
        assert!(none.iter().all(|(_, rule)| rule.is_none()));

        automod.spam = true;
        automod.mentions = true;
        automod.words = true;
        automod.keywords = vec!["scam*".into()];
        automod.presets = vec!["slurs".into()];
        automod.alert_channel = Some("123456789012345678".into());
        automod.block_message = "Not here".into();
        let rules = wanted_rules(
            &automod,
            &["111111111111111111".into()],
            Some("222222222222222222"),
            "Bot",
        );
        let rule = |kind| {
            rules
                .iter()
                .find(|(k, _)| *k == kind)
                .and_then(|(_, rule)| rule.clone())
                .unwrap()
        };
        let spam = rule(SPAM);
        assert_eq!(spam["actions"].as_array().unwrap().len(), 2);
        assert_eq!(spam["actions"][0]["metadata"]["custom_message"], "Not here");
        assert_eq!(spam["exempt_roles"][0], "111111111111111111");
        // Ticket channels are left alone.
        assert_eq!(spam["exempt_channels"][0], "222222222222222222");
        let mentions = rule(MENTIONS);
        assert_eq!(mentions["trigger_metadata"]["mention_total_limit"], 5);
        // Timeout on mentions (600 s by default), not on spam or presets.
        assert_eq!(mentions["actions"][2]["metadata"]["duration_seconds"], 600);
        assert_eq!(
            rule(KEYWORD)["trigger_metadata"]["keyword_filter"][0],
            "scam*"
        );
        assert_eq!(rule(PRESET)["trigger_metadata"]["presets"][0], 3);
        assert_eq!(rule(PRESET)["actions"].as_array().unwrap().len(), 2);
        assert!(rule(SPAM)["name"].as_str().unwrap().contains("Bot"));

        // Words on but empty: no keyword rule.
        automod.keywords.clear();
        let rules = wanted_rules(&automod, &[], None, "Bot");
        assert!(rules.iter().any(|(k, r)| *k == KEYWORD && r.is_none()));
        assert_eq!(
            rules.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            [SPAM, MENTIONS, KEYWORD, PRESET]
        );
    }

    #[test]
    fn floods() {
        let rules = AutoMod {
            flood: true,
            ..AutoMod::default()
        };
        let start = Instant::now();
        let key = ("g-flood".to_owned(), "u".to_owned());
        let sent = |i: u64, text: &str| Sent {
            at: start + Duration::from_millis(i * 500),
            channel: "c".into(),
            id: i.to_string(),
            text: text_key(text),
        };
        for i in 0..5 {
            let at = start + Duration::from_millis(i * 500);
            assert!(record(&rules, key.clone(), sent(i, &format!("msg {i}")), at).is_none());
        }
        let at = start + Duration::from_millis(5 * 500);
        let removed = record(&rules, key.clone(), sent(5, "msg 5"), at).unwrap();
        assert_eq!(removed.len(), 6);

        // The same text three times, slowly.
        let key = ("g-dup".to_owned(), "u".to_owned());
        let slow = |i: u64| Sent {
            at: start + Duration::from_secs(i * 10),
            channel: "c".into(),
            id: i.to_string(),
            text: text_key("Free  NITRO here"),
        };
        assert!(record(&rules, key.clone(), slow(0), start).is_none());
        assert!(
            record(
                &rules,
                key.clone(),
                slow(1),
                start + Duration::from_secs(10)
            )
            .is_none()
        );
        assert!(
            record(
                &rules,
                key.clone(),
                slow(2),
                start + Duration::from_secs(20)
            )
            .is_some()
        );
    }

    #[test]
    fn raids() {
        let rules = AutoMod {
            raid: true,
            raid_joins: 3,
            raid_secs: 10,
            ..AutoMod::default()
        };
        let start = Instant::now();
        let guild = "g-raid";
        assert!(matches!(record_join(&rules, guild, "1", start), Join::Calm));
        // Too slow: the first one leaves the window.
        let later = start + Duration::from_secs(11);
        assert!(matches!(record_join(&rules, guild, "2", later), Join::Calm));
        assert!(matches!(record_join(&rules, guild, "3", later), Join::Calm));
        match record_join(&rules, guild, "4", later) {
            Join::Started(users) => assert_eq!(users, ["2", "3", "4"]),
            _ => panic!("raid not detected"),
        }
        assert!(matches!(
            record_join(&rules, guild, "5", later),
            Join::During
        ));
    }
}
