//! Ready-made settings a bot owner applies in one go from the Backup page:
//! a security bot, a community bot… A preset only turns features on and
//! fills texts; it never picks channels or roles (they differ on every
//! server). Applying one goes through the import review, so every change
//! is shown and can be unticked before it is saved.

use dc_core::guild::GuildConfig;
use serde_json::{Map, Value, json};

pub struct Preset {
    pub id: &'static str,
    pub emoji: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// What to set afterwards: channels, roles…
    pub then: &'static str,
    /// Fields set, by section (`welcome`, `anti_scam`…).
    fields: fn() -> Value,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "security",
        emoji: "🛡️",
        name: "Security bot",
        description: "Anti-scam (invites, scam pitches, scam pictures), link lock, AutoMod against spam, floods and mass mentions, and logs of what happens.",
        then: "Pick the log channel in Logs, and allowed websites in Link lock.",
        fields: || {
            json!({
                "anti_scam": { "invites": true, "insider": true, "images": true },
                "lock_url": { "enabled": true },
                "automod": { "spam": true, "flood": true, "mentions": true, "mention_raid": true },
                "logs": {
                    "enabled": true,
                    "message_delete": true,
                    "message_edit": true,
                    "channels": true,
                    "members": true,
                    "moderation": true
                }
            })
        },
    },
    Preset {
        id: "community",
        emoji: "👋",
        name: "Community bot",
        description: "Welcome message with its picture and a thread to greet newcomers, levels with announcements, and answers under new forum posts.",
        then: "Pick the welcome channel in Welcome, and role rewards in Levels if you want some.",
        fields: || {
            json!({
                "welcome": { "enabled": true, "image": true, "thread": true },
                "xp": { "enabled": true, "announce": "same" },
                "forum": { "enabled": true }
            })
        },
    },
    Preset {
        id: "support",
        emoji: "🎫",
        name: "Support bot",
        description: "Tickets with topics (bug, question, partnership, other) and a form before opening, plus answers under new forum posts.",
        then: "Pick the panel channel, the category and the staff roles in Tickets. Add a link for bug reports if you have a page for them.",
        fields: || {
            json!({
                "tickets": {
                    "enabled": true,
                    "topics": ["Report a bug", "Question", "Partnership", "Other"],
                    "questions": true
                },
                "forum": { "enabled": true }
            })
        },
    },
    Preset {
        id: "game",
        emoji: "🎮",
        name: "Game server bot",
        description: "Game server status (/server, /map for Rust), welcome message with its picture, levels and safety reminders against scams.",
        then: "Add your servers in Game servers, then pick the channels of Welcome and Safety reminders.",
        fields: || {
            json!({
                "games": { "enabled": true },
                "welcome": { "enabled": true, "image": true },
                "xp": { "enabled": true, "announce": "same" },
                "reminders": { "enabled": true }
            })
        },
    },
];

pub fn find(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.id == id)
}

/// The preset laid over the current settings, as settings to import: each
/// section keeps its other fields (channels, roles, texts).
pub fn overlay(preset: &Preset, current: &GuildConfig) -> String {
    let current = serde_json::to_value(current).unwrap_or_default();
    let mut sections = Map::new();
    if let Value::Object(wanted) = (preset.fields)() {
        for (section, fields) in wanted {
            let mut merged = current.get(&section).cloned().unwrap_or(json!({}));
            if let (Value::Object(target), Value::Object(fields)) = (&mut merged, fields) {
                target.extend(fields);
            }
            sections.insert(section, merged);
        }
    }
    Value::Object(sections).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_apply_and_keep_the_rest() {
        let mut current = GuildConfig::default();
        current.logs.channel = Some("123456789012345678".into());
        current.welcome.message = "Hi {user}".into();
        for preset in PRESETS {
            let raw = overlay(preset, &current);
            let sections: Map<String, Value> = serde_json::from_str(&raw).unwrap();
            // Every section and field of a preset exists in the settings.
            let known = serde_json::to_value(GuildConfig::default()).unwrap();
            if let Value::Object(fields) = (preset.fields)() {
                for (section, fields) in fields {
                    for key in fields.as_object().unwrap().keys() {
                        assert!(
                            known[&section].get(key).is_some(),
                            "{} {section}.{key}",
                            preset.id
                        );
                    }
                }
            }
            let mut merged = serde_json::to_value(&current).unwrap();
            for (key, value) in sections {
                merged[&key] = value;
            }
            let mut config: GuildConfig = serde_json::from_value(merged).unwrap();
            config.sanitize();
            match preset.id {
                "security" => {
                    assert!(
                        config.anti_scam.insider && config.lock_url.enabled && config.automod.flood
                    );
                    assert!(config.logs.enabled);
                    assert_eq!(config.logs.channel.as_deref(), Some("123456789012345678"));
                }
                "community" => {
                    assert!(config.welcome.enabled && config.welcome.thread && config.xp.enabled);
                    assert_eq!(config.welcome.message, "Hi {user}");
                }
                "support" => assert_eq!(config.tickets.topics.len(), 4),
                "game" => assert!(config.games.enabled && config.reminders.enabled),
                other => panic!("untested preset {other}"),
            }
        }
        assert!(find("security").is_some() && find("nope").is_none());
    }
}
