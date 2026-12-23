//! Automatic answer under every new post of the chosen forum channels (a
//! thanks, where to find help, what to add to a bug report…).

use std::time::Duration;

use dc_core::guild::GuildConfig;
use serde_json::Value;

use crate::{
    app::{App, str_of},
    ui::{self, Msg},
};

/// Forum and media channels: their threads are posts.
const FORUM_KINDS: [u64; 2] = [15, 16];

/// Is a new thread of `parent` a post the answer is for?
fn wanted(config: &GuildConfig, parent: &str, parent_kind: Option<u64>) -> bool {
    let forum = &config.forum;
    if !forum.enabled || parent.is_empty() {
        return false;
    }
    if forum.channels.is_empty() {
        parent_kind.is_some_and(|kind| FORUM_KINDS.contains(&kind))
    } else {
        forum.channels.iter().any(|id| id == parent)
    }
}

fn answer(config: &GuildConfig, author: &str, title: &str, server: &str) -> Msg {
    let text = config
        .forum
        .message
        .replace("{user}", &format!("<@{author}>"))
        .replace("{title}", &ui::escape(title))
        .replace("{server}", &ui::escape(server));
    let mut children = vec![ui::text(text)];
    if !config.forum.buttons.is_empty() {
        children.push(ui::row(
            config
                .forum
                .buttons
                .iter()
                .map(|button| ui::link_button(&button.label, &button.url))
                .collect(),
        ));
    }
    Msg::card(ui::BLUE, children)
}

pub async fn on_thread_create(app: &App, guild_id: &str, thread: &Value) {
    let config = app.config(guild_id);
    let parent = str_of(thread, "parent_id");
    let guild = app.guild(guild_id);
    let parent_kind = guild.channels.get(parent).map(|channel| channel.kind);
    if !wanted(&config, parent, parent_kind) {
        return;
    }
    let author = str_of(thread, "owner_id");
    if app.identity.get().is_some_and(|me| me.user_id == author) {
        return;
    }
    let msg = answer(&config, author, str_of(thread, "name"), &guild.name);
    let id = str_of(thread, "id");
    // The post's first message may not be there yet: Discord refuses
    // answers until it is.
    for wait in [2, 5] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        match app.api.send_message(id, &msg).await {
            Ok(_) => return,
            Err(error) => tracing::debug!(guild = guild_id, %error, "forum answer not sent yet"),
        }
    }
    tracing::warn!(
        guild = guild_id,
        thread = id,
        "the forum answer could not be sent"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_posts_of_the_chosen_forums() {
        let mut config = GuildConfig::default();
        assert!(!wanted(&config, "1", Some(15)));
        config.forum.enabled = true;
        // No forum picked: every forum, never a text channel's thread.
        assert!(wanted(&config, "1", Some(15)));
        assert!(wanted(&config, "1", Some(16)));
        assert!(!wanted(&config, "1", Some(0)));
        assert!(!wanted(&config, "1", None));
        config.forum.channels = vec!["2".into()];
        assert!(!wanted(&config, "1", Some(15)));
        assert!(wanted(&config, "2", None));

        config.forum.message = "Thanks {user} for “{title}” on {server}".into();
        let text = answer(&config, "42", "Crash_on_start", "Mistly")
            .payload()
            .to_string();
        assert!(
            text.contains("Thanks <@42> for “Crash\\\\_on\\\\_start” on Mistly"),
            "{text}"
        );
        config.forum.buttons = vec![dc_core::guild::LinkButton {
            label: "Bug page".into(),
            url: "https://mistly.cc/bugs".into(),
        }];
        let text = answer(&config, "42", "x", "y").payload().to_string();
        assert!(text.contains("https://mistly.cc/bugs"), "{text}");
    }
}
