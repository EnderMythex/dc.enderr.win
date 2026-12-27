//! The patch notes of the panel and its bots, newest first, shown at
//! `/patch-notes`. Add an entry at the top for each update.

pub struct Entry {
    /// Unique, used to show a dot on the button until the notes are read.
    pub id: &'static str,
    pub date: &'static str,
    pub title: &'static str,
    pub items: &'static [&'static str],
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        id: "2026-12-28-github-display",
        date: "2026-12-28",
        title: "Prettier releases, line counts and commit threads",
        items: &[
            "Release announcements are redone: the banner shows the project's picture (its GitHub owner), the version, its title, day and author, and what changed since the previous version: commits, lines added and removed, files.",
            "Release notes read well on Discord: short links for pull requests, issues and people, no stray HTML, and the Full Changelog line becomes a Changelog button. Each file shows its system, a direct link and its size; update files (.blockmap, latest.yml) are hidden.",
            "GitHub activity: each push and pull request shows the lines added and removed and the number of files changed.",
            "A thread opens under each push with one message per commit: its whole message, its co-authors, its lines and its files. A merged pull request names the thread after its title. Both can be turned off in GitHub activity → Details.",
            "Fixed: Hide the colored bar did nothing in Releases and GitHub activity.",
        ],
    },
    Entry {
        id: "2026-12-28-redesign",
        date: "2026-12-28",
        title: "A new panel: simpler, clearer, yours",
        items: &[
            "New design: calmer colors, more room, and the live preview of a section stays beside its settings on wide screens.",
            "Each server opens on an Overview: how many features are on, the next steps worth doing (staff, verification, anti-scam, logs…) and every section with its state.",
            "Search everything with Ctrl K (⌘ K on a Mac) or /: sections, their parts and the bot pages, even with a typo in the accents.",
            "Appearance (palette button at the top): light or dark theme, 10 accent colors or your own, density, corners, text size, contrast, preview position, background glow, the old blueprint lines and animations. Saved in your browser.",
            "Every section starts with its icon, a one-line summary and whether it is on; long sections have tabs for their parts.",
            "Account menu: Appearance, theme, patch notes, Log out and a new Log out everywhere, which ends your sessions on every device.",
            "Fixed: big empty gaps between the fields of a form, the side menu jumping back to the top after a click, Escape only clearing the search.",
            "Security: the captcha has a budget per member (no more endless retries), a link filter bypass with special capital letters is closed, and the bot's caches stay bounded.",
        ],
    },
    Entry {
        id: "2026-12-27-style-banners",
        date: "2026-12-27",
        title: "Message style and banners drawn by the bot",
        items: &[
            "New Message style section (Server): one color for every message of the bot on the server, or no colored bar at all. Green, orange and red keep meaning success, warning and error.",
            "Every panel (rules, verification, tickets, roles, staff tasks, resources) can hide its colored bar, next to its side color.",
            "Tickets: a banner drawn by the bot at the top of each ticket (number, topic, priority), like the welcome cards. With the panel's banner on, the banner is a block of its own.",
            "Resources: the title can be drawn on a banner too, no picture link needed.",
        ],
    },
    Entry {
        id: "2026-12-27-tickets-resources",
        date: "2026-12-27",
        title: "Ticket priority, pictures and a resources message",
        items: &[
            "Tickets: members pick a priority (Low, Normal, High, Urgent) from a menu in their ticket; its color follows it and Urgent pings the staff. The transcript shows it.",
            "The first message of a ticket is redone: ticket number, topic, greeting, who handles it, priority and opening time. Add a picture at its top and your own greeting (Tickets → Look and form).",
            "The ticket panel is now made of separate blocks: an optional picture, the title and text, then the way to open a ticket.",
            "New Resources section (Community): one message with every useful link, grouped in sections, each with a button on the right, plus a picture and a footer. The bot keeps it up to date.",
        ],
    },
    Entry {
        id: "2026-12-24-tickets-free",
        date: "2026-12-24",
        title: "Anything goes in tickets",
        items: &[
            "Inside a ticket, members can post links, Discord invites and the scam messages they report: the anti-scam, link lock and flood checks leave tickets alone, so nobody is banned or kicked by mistake.",
            "The AutoMod rules made by the bot also skip the ticket category.",
        ],
    },
    Entry {
        id: "2026-12-23-limits",
        date: "2026-12-23",
        title: "Resource limits per bot",
        items: &[
            "Each bot has limits: 200 MB of memory, 25% of a processor core and 250 MB of disk by default. Memory and processor are enforced by Docker; going over the disk limit shows a warning.",
            "The overview shows the use against each limit. Bot owners ask an administrator for more; panel admins change the limits right there.",
            "The site loads faster: resources are measured in the background, one bot at a time.",
        ],
    },
    Entry {
        id: "2026-12-23-parts-usage-presets",
        date: "2026-12-23",
        title: "Sub-menus, bot resources, presets",
        items: &[
            "Welcome, Tickets and Levels are split into parts listed under them in the side menu; one part shows at a time.",
            "Long lists of channels or roles get a search field.",
            "Each bot's overview shows its processor, memory (RAM) and storage use; the dashboard cards show them too.",
            "Backup → Presets: Security bot, Community bot, Support bot and Game server bot set up the matching features in one go, after reviewing every change.",
        ],
    },
    Entry {
        id: "2026-12-23-map-rows-previews",
        date: "2026-12-23",
        title: "/map for Rust, easier link editors, more previews",
        items: &[
            "New /map command: the map of a Rust server, its size and seed read from the server (or typed in Game servers → Map), with the picture from RustMaps when the bot has a RUSTMAPS_API_KEY.",
            "Tickets: the topic menu empties after each pick, so the same topic can be picked again.",
            "Topics answered with a link are now rows (topic, link, message) with Add and Remove buttons, like the welcome DM buttons.",
            "Forum replies: buttons under the answer, a clearer message when the server has no forum yet, and a preview of the post and the answer that follows what you type.",
            "New previews: ticket topics answered with a link, the welcome thread, Link lock, Anti-scam, AutoMod, AI assistant and /map.",
        ],
    },
    Entry {
        id: "2026-12-23-dashboard-uptime",
        date: "2026-12-23",
        title: "New dashboard, online time",
        items: &[
            "The bots page is now cards: counters (bots, online, offline) at the top, then each bot with its state, how long it has been online and quick links to its servers, logs and settings.",
            "A bot's overview shows \"Online for\" next to \"Running since\".",
            "Features that need a key on the server now tell bot owners to ask their administrator; only panel admins see the variable to set.",
        ],
    },
    Entry {
        id: "2026-12-22-forum-thread-redirect",
        date: "2026-12-22",
        title: "Forum replies, welcome threads, ticket topics answered with a link",
        items: &[
            "New section Forum replies: the bot answers every new post of the chosen forums (all of them by default) with your message.",
            "Welcome: a thread can be opened on each welcome message, for members to greet the newcomer there.",
            "Tickets: topics answered with a link, e.g. \"bug | https://mistly.cc/bugs\". Picking a bug topic first shows the bug page privately, with a Human assistance button that opens the ticket anyway.",
        ],
    },
    Entry {
        id: "2026-12-16-rust-query-port",
        date: "2026-12-16",
        title: "Game servers: Rust servers found on their query port",
        items: &[
            "A Rust server showed offline when its query port was not the port typed (or 28015). The bot now also asks the two next ports, where hosts usually put it.",
        ],
    },
    Entry {
        id: "2026-12-16-game-servers",
        date: "2026-12-16",
        title: "Game servers, same features on every bot, Rust Server bot",
        items: &[
            "\"Minecraft server\" becomes \"Game servers\": up to 10 servers per Discord server, Minecraft or Rust, each with its own panel channel. The Minecraft server already set up is kept as the first one, and its panel keeps working.",
            "Rust servers are asked with the Steam query (players, map, ping): give the query port, e.g. 1.2.3.4:28017.",
            "/smp becomes /server, with an optional name to pick a server: /server name:Rust.",
            "Every bot now has every section and command: /status, /release, /download, /server and /todo, and the Staff tasks section, are no longer kept for Mistly Bot. Every bot accepts the same keys (AI, Twitch, GitHub).",
            "New bot: Rust Server.",
        ],
    },
    Entry {
        id: "2026-12-10-crosspost",
        date: "2026-12-10",
        title: "Anti-scam: the same message spammed in several channels",
        items: &[
            "With \"Block the insider scam pitch\" on, a member who posts the same message (20 characters or more) in 3 channels within 15 minutes has every copy removed and is timed out for a day. It shows in the moderation log.",
        ],
    },
    Entry {
        id: "2026-12-10-keyword-dm",
        date: "2026-12-10",
        title: "Anti-scam: trading \"mentors\" asking for a word in DM",
        items: &[
            "Now caught (deleted, author banned): \"tired of figuring everything out alone… send me an inbox with the word READY… becoming a more informed trader\".",
        ],
    },
    Entry {
        id: "2026-12-08-trading-team",
        date: "2026-12-08",
        title: "Anti-scam: \"trading team\" recruiting",
        items: &[
            "Now caught (deleted, author banned): \"Je monte une équipe de traders… memecoins… envoie-moi un message en DM\" and its English version (\"building a team of traders… DM me\").",
        ],
    },
    Entry {
        id: "2026-12-08-no-reload",
        date: "2026-12-08",
        title: "Panel: no more page reloads",
        items: &[
            "The bot tabs (Overview, Servers, Commands, Logs, Settings) and the server menu (Admins, Welcome, AutoMod…) change the page in place: no white flash, the menu stays where it is, and the page starts loading when you hover a link.",
            "Saving settings no longer reloads the page either: the form stays where it was and \"Saved\" shows at the bottom.",
        ],
    },
    Entry {
        id: "2026-12-08-smooth-fast-safe",
        date: "2026-12-08",
        title: "Smoother panel, faster bots, security check",
        items: &[
            "Panel: pages cross-fade when you change tab or section instead of flashing, and a page starts loading as soon as you press a link.",
            "Settings: \"Use the card background picture\" for the slide captcha stays ticked after saving, follows the background when you change it, and unticking it goes back to random shapes.",
            "Bots: fewer disk reads on every message and faster database writes, for servers with many members.",
            "Security: websites of the status panel, the player count address and the Minecraft address can only be public addresses (never the host's own network). Pictures too large to decode safely (over 40 megapixels) are refused. Dependencies updated (SQLite, serde_json, url, cookie).",
        ],
    },
    Entry {
        id: "2026-12-07-verified-on-arrival",
        date: "2026-12-07",
        title: "Verification: members with the verified role and the blocking role",
        items: &[
            "A member who already has the verified role (given on arrival or by an invite link) but still the role removed once verified is no longer told \"Already verified\": they pass the check and the blocking role is removed.",
        ],
    },
    Entry {
        id: "2026-12-07-scam-families",
        date: "2026-12-07",
        title: "Anti-scam: three more scam messages",
        items: &[
            "Now caught (deleted, author banned): \"join the discord in my bio\" to pump coins together, insider groups with \"DMs wide open\", and \"I'll help the first 20 people earn $40k within 72 hours, reimburse me 10% of your profits\".",
        ],
    },
    Entry {
        id: "2026-12-04-wallet-scam",
        date: "2026-12-04",
        title: "Anti-scam: more wallet buying scams",
        items: &[
            "Messages offering SOL for an old or empty Phantom, Axiom or Pump.fun wallet \"used in trading, with dead coins\" are now caught (deleted, author banned).",
        ],
    },
    Entry {
        id: "2026-12-02-purge",
        date: "2026-12-02",
        title: "/purge, AutoMod fix",
        items: &[
            "New /purge command: deletes up to 1000 recent messages of a channel at once. Optionally only those of a member, of bots, with a link or containing a text. Pinned messages are kept.",
            "AutoMod: a rule deleted on Discord in the meantime is created again instead of failing, and changes saved quickly one after the other no longer collide.",
        ],
    },
    Entry {
        id: "2026-12-02-automod",
        date: "2026-12-02",
        title: "AutoMod: anti-spam, mentions, blocked words, anti-raid",
        items: &[
            "New AutoMod section on every bot, under Protection. The spam, mention and word rules are Discord's own AutoMod: the bot creates them and keeps them in line with the dashboard, and Discord blocks the message before anyone sees it. The bot needs the Manage Server permission.",
            "Anti-spam: Discord's suspected spam detection, and floods (too many messages in a few seconds, or the same text again and again): messages deleted, member timed out.",
            "Anti-mention spam: a limit of mentions per message, mention raid detection, timeout.",
            "Blocked words: your words and phrases (exact, starting with, ending with, anywhere), regular expressions, always-allowed words, and Discord's lists (profanity, sexual content, slurs).",
            "Anti-raid: when many members join at once, invites (and DMs between members) are paused and the staff is alerted; the raiders can be kicked.",
        ],
    },
    Entry {
        id: "2026-11-30-scam-families-links",
        date: "2026-11-30",
        title: "Anti-scam: new scam messages, faster link lock",
        items: &[
            "New scam messages caught (deleted, author banned): insider calls (\"50x-100x per trade, dm\", \"dm me for insider info\"), \"learn how to rug, reach out to me\", fake remote moderator jobs paid by the hour (English and French), buying aged Phantom wallets.",
            "Link lock: forbidden links are removed at once, no longer after the AI picture check or the token address check.",
            "Link lock: links written without https:// (axiom.trade/@x, t.me/x, pump.fun) and links in forwarded messages are caught too.",
        ],
    },
    Entry {
        id: "2026-11-19-ca-chains",
        date: "2026-11-19",
        title: "Token addresses on every chain",
        items: &[
            "Token addresses from new members are now caught on Ethereum, Base, BSC, Arbitrum and the other EVM chains, Tron, TON and Sui, not only Solana. Wallets stay allowed: an address counts as a token when it trades on DexScreener.",
        ],
    },
    Entry {
        id: "2026-11-19-anti-scam-pnl-ca",
        date: "2026-11-19",
        title: "Anti-scam: PnL cards, token addresses from new members",
        items: &[
            "Pictures checked by AI: PnL cards (Axiom, GMGN, Photon, Padre…) are never treated as scam ads anymore, even with a referral code, a QR code or a big gain.",
            "New: a memecoin contract address (CA) posted by a member who joined less than 7 days ago is deleted, its author timed out for 1 minute and told why in a private message. Wallet addresses stay allowed. On by default on Scanline, in the Anti-scam section.",
        ],
    },
    Entry {
        id: "2026-11-18-release-alerts",
        date: "2026-11-18",
        title: "Several release announcements",
        items: &[
            "Release announcements: up to 10 more repositories, each posted in its own channel with its own role, pre-releases and download link.",
            "The test button sends the latest version of every repository to its channel.",
        ],
    },
    Entry {
        id: "2026-11-18-mistly",
        date: "2026-11-18",
        title: "Misty Bot becomes Mistly Bot",
        items: &[
            "The bot is now called Mistly Bot, and its website is https://mistly.cc.",
            "Links, status panel sites and download addresses saved on the servers move from misty-launcher.online to mistly.cc by themselves when the bot starts.",
        ],
    },
    Entry {
        id: "2026-11-12-todo",
        date: "2026-11-12",
        title: "Staff tasks on Misty Bot",
        items: &[
            "New section Staff tasks: a panel with each task to do and a button on its right, Claim, then Finish once claimed.",
            "The staff adds tasks with the Add a task button or /todo add (optionally claimed for someone), and uses /todo claim, unclaim, finish, remove and list.",
            "Only the member who claimed a task, or a bot admin, can finish it or give it back. The last finished tasks show crossed out.",
        ],
    },
    Entry {
        id: "2026-11-12-captcha-commands",
        date: "2026-11-12",
        title: "Your own captcha picture, commands on and off",
        items: &[
            "Slide captcha: choose its picture in Settings (or reuse the card background); each captcha zooms and moves it at random.",
            "Commands tab: a switch per command. A command turned off disappears from Discord on every server within a few seconds.",
        ],
    },
    Entry {
        id: "2026-11-12-light-theme",
        date: "2026-11-12",
        title: "Light theme, patch notes, choose what an import changes",
        items: &[
            "Light theme for the whole site: the button at the top (or in the footer) switches it; without a choice the site follows your system.",
            "Patch notes: this page, with a dot on the button when something new came out.",
            "Import review: tick or untick each change before confirming, or a whole section at once.",
        ],
    },
    Entry {
        id: "2026-11-12-looks",
        date: "2026-11-12",
        title: "Panels that look like Misty",
        items: &[
            "Rules, verification, tickets and role panels: custom side color and an optional banner (title on the card background, small label, subtitle).",
            "Release announcements in the Misty style: version and date on a banner, the role mentioned above the card, custom color.",
            "GitHub activity: custom side color.",
            "Import review: every change listed (before → after, with channel and role names), saved only once confirmed.",
            "Dashboard: the bots in a list, one line each.",
        ],
    },
    Entry {
        id: "2026-11-12-misty",
        date: "2026-11-12",
        title: "Misty Bot",
        items: &[
            "New bot: Misty Bot, with the night landscape of the Misty website behind its cards.",
            "Release announcements, live GitHub activity (commits, pull requests, issues, stars, forks, tags), a status panel with the history of each website, and a Minecraft server panel.",
            "Commands /status, /release, /download and /smp.",
            "Activity \"1,234 players · 0.3.7\" like the former Misty bot.",
            "Tickets: an optional form before opening, with questions chosen from the topic (bug, idea or other), in French or English.",
            "The former bot's data/state.json can be imported as is.",
        ],
    },
    Entry {
        id: "2026-11-12-backup",
        date: "2026-11-12",
        title: "Backup, new navigation, separate verification",
        items: &[
            "Backup: export the settings of a server as a file and import them on any server or bot.",
            "The sections of a server in a grouped side menu, with a dot on the ones in use.",
            "Rules and verification separated: a verification message in its own channel, or the verification without rules.",
            "Previews of the welcome DM, role panel, safety reminders and Twitch alerts.",
            "Commands tab, card background picture, panel activity log.",
            "Fewer Discord errors when browsing quickly; links of the AI assistant are clickable.",
        ],
    },
    Entry {
        id: "2026-11-11-scanline",
        date: "2026-11-11",
        title: "Scanline",
        items: &[
            "New bot: Scanline, with every Sang feature.",
            "Anti-scam (invites, \"insider\" pitch, scam pictures checked by AI), link review by the staff, role panel, AI assistant, Twitch alerts, safety reminders, welcome DM, color verification, SOL price activity.",
        ],
    },
    Entry {
        id: "2026-11-11-elyzium",
        date: "2026-11-11",
        title: "ElyZium Bot, announcements, security",
        items: &[
            "New bot: ElyZium Bot.",
            "Announcements and maintenance notices, giveaways, a role for every member, mentions of new members.",
            "Captcha on the website, legal pages, rate limits and security hardening.",
            "Unsaved changes bar and a reconnect screen during updates.",
        ],
    },
    Entry {
        id: "2026-11-11-first",
        date: "2026-11-11",
        title: "First version",
        items: &[
            "Log in with Discord and manage the bots assigned to you: start, stop, logs, profile and presence.",
            "Sang: moderation, levels, welcome, rules and verification, tickets, logs and settings from the dashboard.",
        ],
    },
];

/// Id of the newest entry.
pub fn latest() -> &'static str {
    ENTRIES.first().map_or("", |entry| entry.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique_and_newest_first() {
        let mut ids: Vec<&str> = ENTRIES.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ENTRIES.len());
        assert!(ENTRIES.windows(2).all(|w| w[0].date >= w[1].date));
        assert!(!latest().is_empty());
    }
}
