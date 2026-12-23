//! Slash command definitions: registered with Discord by the bot at
//! startup, and listed on the panel's Commands tab.

use serde_json::{Value, json};

const SUB: u8 = 1;
const STRING: u8 = 3;
const INTEGER: u8 = 4;
const BOOLEAN: u8 = 5;
const USER: u8 = 6;
const CHANNEL: u8 = 7;
const ROLE: u8 = 8;
const ATTACHMENT: u8 = 11;

/// Channel types offered by channel pickers.
const TEXT_CHANNELS: [u8; 2] = [0, 5];
const CATEGORIES: [u8; 1] = [4];

fn option(kind: u8, name: &str, description: &str, required: bool) -> Value {
    json!({ "type": kind, "name": name, "description": description, "required": required })
}

fn channel(name: &str, description: &str, types: &[u8]) -> Value {
    let mut value = option(CHANNEL, name, description, false);
    value["channel_types"] = json!(types);
    value
}

fn sub(name: &str, description: &str, options: Vec<Value>) -> Value {
    json!({ "type": SUB, "name": name, "description": description, "options": options })
}

fn command(name: &str, description: &str, options: Vec<Value>) -> Value {
    json!({
        "name": name,
        "description": description,
        "options": options,
        // Server only: none of these make sense in private messages.
        "contexts": [0],
    })
}

/// Who to mention, for announcements and maintenance notices.
fn mention_options() -> Vec<Value> {
    let mut mention = option(STRING, "mention", "Mention @everyone or @here", false);
    mention["choices"] = json!([
        { "name": "Nobody", "value": "none" },
        { "name": "@everyone", "value": "everyone" },
        { "name": "@here", "value": "here" },
    ]);
    vec![mention, option(ROLE, "role", "Or mention this role", false)]
}

fn user_and_reason(what: &str) -> Vec<Value> {
    vec![
        option(USER, "user", what, true),
        option(STRING, "reason", "Reason, shown in the audit log", false),
    ]
}

/// Pack of the Scanline bot (`packs = ["scanline"]` in `bot.toml`).
pub const SCANLINE: &str = "scanline";

/// Pack of the Mistly bot. Its commands (release, download, status, game
/// servers, staff tasks) are now on every bot; the pack only keeps the
/// move of its settings to the new website.
pub const MISTY: &str = "misty";

/// Commands every member can use; the others are for bot admins.
pub const PUBLIC: &[&str] = &[
    "status",
    "release",
    "download",
    "server",
    "map",
    "rank",
    "leaderboard",
    "help",
    "filters",
    "tools",
    "tuto-terminal",
    "wallet-tracker",
];

/// Every command of a bot: the common ones and those of its packs.
pub fn for_bot(packs: &[String]) -> Vec<Value> {
    let mut commands = all();
    commands.extend(integrations());
    if packs.iter().any(|pack| pack == SCANLINE) {
        commands.extend(scanline());
    }
    commands
}

/// Commands of the integrations, on every bot (set up in the Releases,
/// Status, Game servers and Staff tasks sections of the dashboard).
pub fn integrations() -> Vec<Value> {
    vec![
        command(
            "status",
            "Status: websites, latest version, downloads",
            vec![],
        ),
        command("release", "Latest version and what's new", vec![]),
        command("download", "Download links of the latest version", vec![]),
        command(
            "server",
            "Game server: address, players and status",
            vec![{
                let mut name = option(
                    STRING,
                    "name",
                    "Which server, when there are several (its name)",
                    false,
                );
                name["max_length"] = json!(80);
                name
            }],
        ),
        command(
            "map",
            "Map of the Rust server",
            vec![{
                let mut name = option(
                    STRING,
                    "name",
                    "Which Rust server, when there are several (its name)",
                    false,
                );
                name["max_length"] = json!(80);
                name
            }],
        ),
        command(
            "todo",
            "Tasks of the staff",
            vec![
                sub(
                    "add",
                    "Add a task to the panel",
                    vec![
                        {
                            let mut title = option(STRING, "task", "What has to be done", true);
                            title["max_length"] = json!(100);
                            title
                        },
                        {
                            let mut details =
                                option(STRING, "details", "More about it (optional)", false);
                            details["max_length"] = json!(400);
                            details
                        },
                        option(USER, "assign", "Claim it for this staff member", false),
                    ],
                ),
                sub("claim", "Claim a task", vec![todo_id()]),
                sub(
                    "unclaim",
                    "Give a claimed task back to the staff",
                    vec![todo_id()],
                ),
                sub("finish", "Mark a task done", vec![todo_id()]),
                sub("remove", "Delete a task", vec![todo_id()]),
                sub("list", "The open tasks, with yours first", vec![]),
            ],
        ),
    ]
}

fn todo_id() -> Value {
    let mut id = option(INTEGER, "id", "Task number, e.g. 3 for #3", true);
    id["min_value"] = json!(1);
    id
}

/// The commands to register: those of the bot without the ones turned off.
pub fn enabled(packs: &[String], disabled: &[String]) -> Vec<Value> {
    for_bot(packs)
        .into_iter()
        .filter(|command| {
            let name = command["name"].as_str().unwrap_or_default();
            !disabled.iter().any(|off| off == name)
        })
        .collect()
}

/// Commands of the `scanline` pack.
pub fn scanline() -> Vec<Value> {
    vec![
        command(
            "filters",
            "Get my filters to import (Axiom Solana, Axiom Robinhood or Terminal)",
            vec![],
        ),
        command(
            "tools",
            "Useful links: Axiom, Padre, Mockape, Incinerator, real-time tweets",
            vec![],
        ),
        command(
            "tuto-terminal",
            "Get the Terminal (Padre) setup tutorial",
            vec![],
        ),
        command(
            "wallet-tracker",
            "Get my Axiom wallet tracker to import",
            vec![],
        ),
    ]
}

/// One line per command and subcommand, for the panel:
/// `(usage, description, options)`, e.g. `("/role add", "...", ["user", "role"])`.
pub struct Listed {
    /// Top-level command (`role` for `/role add`): what is turned on or off.
    pub command: String,
    pub usage: String,
    pub description: String,
    /// Option names, `?` after the optional ones.
    pub options: Vec<String>,
    pub public: bool,
}

pub fn listing(packs: &[String]) -> Vec<Listed> {
    fn options_of(value: &Value) -> Vec<String> {
        value["options"]
            .as_array()
            .map(|options| {
                options
                    .iter()
                    .map(|option| {
                        let name = option["name"].as_str().unwrap_or_default();
                        if option["required"].as_bool().unwrap_or(false) {
                            name.to_owned()
                        } else {
                            format!("{name}?")
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    let mut out = Vec::new();
    for command in for_bot(packs) {
        let name = command["name"].as_str().unwrap_or_default().to_owned();
        let public = PUBLIC.contains(&name.as_str());
        let subs: Vec<&Value> = command["options"]
            .as_array()
            .map(|options| options.iter().filter(|o| o["type"] == SUB).collect())
            .unwrap_or_default();
        if subs.is_empty() {
            out.push(Listed {
                command: name.to_owned(),
                usage: format!("/{name}"),
                description: command["description"].as_str().unwrap_or_default().into(),
                options: options_of(&command),
                public,
            });
        }
        for sub in subs {
            out.push(Listed {
                command: name.to_owned(),
                usage: format!("/{name} {}", sub["name"].as_str().unwrap_or_default()),
                description: sub["description"].as_str().unwrap_or_default().into(),
                options: options_of(sub),
                public,
            });
        }
    }
    out
}

pub fn all() -> Vec<Value> {
    let target_channel = || channel("channel", "Channel (defaults to this one)", &TEXT_CHANNELS);
    let enabled = || option(BOOLEAN, "enabled", "Turn the module on or off", false);

    vec![
        command(
            "lock",
            "Prevent members from writing in a channel",
            vec![
                target_channel(),
                option(STRING, "reason", "Reason, shown in the channel", false),
            ],
        ),
        command(
            "unlock",
            "Let members write in a channel again",
            vec![target_channel()],
        ),
        command(
            "hide",
            "Hide a channel from members",
            vec![target_channel()],
        ),
        command(
            "unhide",
            "Make a hidden channel visible again",
            vec![target_channel()],
        ),
        command(
            "lockurl",
            "Block or allow links posted by members",
            vec![option(BOOLEAN, "enabled", "Block links?", true)],
        ),
        command(
            "ownerbot",
            "Manage who can administrate the bot on this server",
            vec![
                sub(
                    "add",
                    "Give a member access to the bot's admin commands",
                    vec![option(USER, "user", "Member to add", true)],
                ),
                sub(
                    "remove",
                    "Remove a member's admin access",
                    vec![option(USER, "user", "Member to remove", true)],
                ),
                sub("list", "Show the bot admins of this server", vec![]),
            ],
        ),
        command(
            "mute",
            "Time out a member",
            vec![
                option(USER, "user", "Member to mute", true),
                option(
                    STRING,
                    "duration",
                    "For how long: 10m, 2h, 1d… (28 days max)",
                    true,
                ),
                option(STRING, "reason", "Reason, shown in the audit log", false),
            ],
        ),
        command(
            "unmute",
            "Remove a member's timeout",
            vec![option(USER, "user", "Member to unmute", true)],
        ),
        command("ban", "Ban a member", {
            let mut options = user_and_reason("Member to ban");
            let mut days = option(
                INTEGER,
                "delete_days",
                "Delete their messages of the last N days (0-7)",
                false,
            );
            days["min_value"] = json!(0);
            days["max_value"] = json!(7);
            options.push(days);
            options
        }),
        command(
            "unban",
            "Lift a ban",
            vec![option(STRING, "user_id", "Id of the banned user", true)],
        ),
        command("kick", "Kick a member", user_and_reason("Member to kick")),
        command("purge", "Delete the last messages of a channel quickly", {
            let mut amount = option(INTEGER, "amount", "How many messages (1-1000)", true);
            amount["min_value"] = json!(1);
            amount["max_value"] = json!(1000);
            vec![
                amount,
                option(USER, "user", "Only the messages of this member", false),
                option(
                    STRING,
                    "contains",
                    "Only the messages containing this text",
                    false,
                ),
                option(
                    BOOLEAN,
                    "bots",
                    "Only the messages of bots and webhooks",
                    false,
                ),
                option(BOOLEAN, "links", "Only the messages with a link", false),
                target_channel(),
            ]
        }),
        command(
            "role",
            "Give or take a role",
            vec![
                sub(
                    "add",
                    "Give a role to a member",
                    vec![
                        option(USER, "user", "Member", true),
                        option(ROLE, "role", "Role to give", true),
                    ],
                ),
                sub(
                    "remove",
                    "Take a role from a member",
                    vec![
                        option(USER, "user", "Member", true),
                        option(ROLE, "role", "Role to take", true),
                    ],
                ),
                sub(
                    "add-all",
                    "Give a role to every member of the server (@everyone)",
                    vec![
                        option(ROLE, "role", "Role to give", true),
                        option(BOOLEAN, "include_bots", "Give it to bots too", false),
                    ],
                ),
                sub(
                    "remove-all",
                    "Take a role from every member of the server (@everyone)",
                    vec![
                        option(ROLE, "role", "Role to take", true),
                        option(BOOLEAN, "include_bots", "Take it from bots too", false),
                    ],
                ),
            ],
        ),
        command(
            "rank",
            "Show your level, or another member's",
            vec![option(USER, "user", "Member (defaults to you)", false)],
        ),
        command("leaderboard", "Show the most active members", vec![]),
        command(
            "xp",
            "Adjust a member's XP",
            vec![
                sub(
                    "add",
                    "Give XP to a member",
                    vec![
                        option(USER, "user", "Member", true),
                        option(INTEGER, "amount", "XP to give", true),
                    ],
                ),
                sub(
                    "remove",
                    "Take XP from a member",
                    vec![
                        option(USER, "user", "Member", true),
                        option(INTEGER, "amount", "XP to take", true),
                    ],
                ),
                sub(
                    "reset",
                    "Reset a member's XP to zero",
                    vec![option(USER, "user", "Member", true)],
                ),
            ],
        ),
        command(
            "settings",
            "Configure the bot on this server",
            vec![
                sub("view", "Show the current configuration", vec![]),
                sub(
                    "welcome",
                    "Welcome messages",
                    vec![
                        enabled(),
                        channel("channel", "Where to welcome new members", &TEXT_CHANNELS),
                        option(
                            STRING,
                            "message",
                            "Text; placeholders: {user} {name} {server} {count}",
                            false,
                        ),
                        option(BOOLEAN, "image", "Attach the welcome image?", false),
                        option(ROLE, "role", "Role given on arrival", false),
                    ],
                ),
                sub(
                    "rules",
                    "Rules panel and verification",
                    vec![
                        enabled(),
                        channel("channel", "Where the rules panel is posted", &TEXT_CHANNELS),
                        {
                            let mut mode =
                                option(STRING, "verification", "How members verify", false);
                            mode["choices"] = json!([
                                { "name": "None (rules only)", "value": "none" },
                                { "name": "Button", "value": "button" },
                                { "name": "Captcha image", "value": "captcha" },
                                { "name": "Captcha in a Discord Activity", "value": "activity" },
                                { "name": "Captcha on the website (personal link)", "value": "web" },
                            ]);
                            mode
                        },
                        option(ROLE, "role", "Role given once verified", false),
                    ],
                ),
                sub(
                    "tickets",
                    "Ticket system",
                    vec![
                        enabled(),
                        channel(
                            "channel",
                            "Where the ticket panel is posted",
                            &TEXT_CHANNELS,
                        ),
                        channel("category", "Category for ticket channels", &CATEGORIES),
                        option(
                            ROLE,
                            "staff_role",
                            "Role that can see and answer tickets",
                            false,
                        ),
                        channel("log_channel", "Where transcripts are sent", &TEXT_CHANNELS),
                    ],
                ),
                sub(
                    "xp",
                    "Levels and XP",
                    vec![
                        enabled(),
                        channel(
                            "announce_channel",
                            "Announce level-ups in this channel",
                            &TEXT_CHANNELS,
                        ),
                    ],
                ),
                sub(
                    "logs",
                    "Server logs",
                    vec![
                        enabled(),
                        channel("channel", "Where logs are sent", &TEXT_CHANNELS),
                    ],
                ),
                sub(
                    "preview",
                    "Send yourself a preview of the welcome message",
                    vec![],
                ),
            ],
        ),
        command(
            "giveaway",
            "Run giveaways",
            vec![
                sub(
                    "start",
                    "Start a giveaway",
                    vec![
                        option(STRING, "prize", "What the winners get", true),
                        option(
                            STRING,
                            "duration",
                            "How long it runs: 30m, 2h, 3d… (30 days max)",
                            true,
                        ),
                        {
                            let mut winners = option(
                                INTEGER,
                                "winners",
                                "Number of winners (1 by default)",
                                false,
                            );
                            winners["min_value"] = json!(1);
                            winners["max_value"] = json!(20);
                            winners
                        },
                        channel(
                            "channel",
                            "Where to post it (defaults to this channel)",
                            &TEXT_CHANNELS,
                        ),
                        option(
                            ROLE,
                            "required_role",
                            "Only members with this role can enter",
                            false,
                        ),
                    ],
                ),
                sub(
                    "end",
                    "End a giveaway now and draw its winners",
                    vec![option(
                        INTEGER,
                        "id",
                        "Giveaway number, e.g. 3 for #3",
                        true,
                    )],
                ),
                sub(
                    "reroll",
                    "Draw new winners for an ended giveaway",
                    vec![
                        option(INTEGER, "id", "Giveaway number, e.g. 3 for #3", true),
                        {
                            let mut winners = option(
                                INTEGER,
                                "winners",
                                "How many new winners (1 by default)",
                                false,
                            );
                            winners["min_value"] = json!(1);
                            winners["max_value"] = json!(20);
                            winners
                        },
                    ],
                ),
                sub(
                    "cancel",
                    "Cancel a giveaway without winners",
                    vec![option(
                        INTEGER,
                        "id",
                        "Giveaway number, e.g. 3 for #3",
                        true,
                    )],
                ),
                sub("list", "Show the running giveaways", vec![]),
            ],
        ),
        command("announce", "Post an announcement with an image banner", {
            let mut options = vec![channel(
                "channel",
                "Where to post it (defaults to this channel)",
                &TEXT_CHANNELS,
            )];
            options.extend(mention_options());
            options.push(option(
                ATTACHMENT,
                "image",
                "A picture shown in the announcement",
                false,
            ));
            options
        }),
        command(
            "maintenance",
            "Announce a maintenance, then its end",
            vec![
                sub("start", "Announce that a maintenance starts", {
                    let mut options = vec![
                        option(STRING, "reason", "What is happening", false),
                        option(STRING, "duration", "Expected length: 30m, 2h, 1d…", false),
                        channel(
                            "channel",
                            "Where to post it (defaults to this channel)",
                            &TEXT_CHANNELS,
                        ),
                    ];
                    options.extend(mention_options());
                    options
                }),
                sub("end", "Announce that the maintenance is over", {
                    let mut options = vec![option(
                        STRING,
                        "message",
                        "Message shown with the end",
                        false,
                    )];
                    options.extend(mention_options());
                    options
                }),
            ],
        ),
        command(
            "stats",
            "Member arrivals: today, this month, and the trend",
            vec![],
        ),
        command(
            "missing-role",
            "List the members who do not have a role",
            vec![option(ROLE, "role", "Role to look for", true)],
        ),
        command("help", "List the bot's commands", vec![]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Discord rejects the whole registration if a single command is invalid.
    #[test]
    fn definitions_respect_discord_limits() {
        fn check(options: &[Value]) {
            assert!(options.len() <= 25);
            let mut seen_optional = false;
            for option in options {
                let name = option["name"].as_str().unwrap();
                assert!(name.len() <= 32 && name == name.to_lowercase(), "{name}");
                assert!(!name.contains(' '), "{name}");
                let description = option["description"].as_str().unwrap();
                assert!(
                    (1..=100).contains(&description.chars().count()),
                    "{description}"
                );
                if option["type"] == SUB {
                    check(option["options"].as_array().unwrap());
                } else {
                    // Required options must come first.
                    let required = option["required"].as_bool().unwrap();
                    assert!(!(required && seen_optional), "{name}");
                    seen_optional |= !required;
                }
            }
        }
        let commands = for_bot(&[SCANLINE.to_owned(), MISTY.to_owned()]);
        let mut names: Vec<&str> = commands
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        for command in &commands {
            check(command["options"].as_array().unwrap());
        }
        names.sort_unstable();
        let total = names.len();
        names.dedup();
        assert_eq!(names.len(), total, "duplicate command name");
    }

    #[test]
    fn turned_off_commands_are_not_registered() {
        let all = for_bot(&[]).len();
        let some = enabled(&[], &["role".to_owned(), "giveaway".to_owned()]);
        assert_eq!(some.len(), all - 2);
        assert!(!some.iter().any(|c| c["name"] == "role"));
    }

    #[test]
    fn listing_splits_subcommands() {
        let listed = listing(&[]);
        assert!(listed.iter().any(|l| l.usage == "/role add" && !l.public));
        assert!(listed.iter().any(|l| l.usage == "/rank" && l.public));
        assert!(!listed.iter().any(|l| l.usage == "/role"));
        assert!(!listed.iter().any(|l| l.usage == "/filters"));
        let mute = listed.iter().find(|l| l.usage == "/mute").unwrap();
        assert_eq!(mute.options, ["user", "duration", "reason?"]);
    }
}
