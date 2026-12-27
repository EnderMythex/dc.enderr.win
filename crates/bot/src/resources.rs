//! The resources message: every useful link of the server (website,
//! downloads, socials), grouped in sections, kept up to date in a channel.

use dc_core::guild::GuildConfig;
use serde_json::Value;

use crate::ui::{self, Msg};

/// The message, in one card: picture, title and text, then each section
/// (links with a description on their own line with a button on the
/// right; the others as buttons at the end of the section), then the
/// footer.
pub fn panel(config: &GuildConfig) -> Msg {
    let resources = &config.resources;
    let look = &resources.look;
    let color = look.color_or(ui::WHITE);
    let mut blocks: Vec<Value> = Vec::new();
    if look.banner {
        // The title is drawn on the banner (see `ui::panel_card`).
        if !resources.text.is_empty() {
            blocks.push(ui::text(resources.text.clone()));
        }
    } else {
        if !resources.image.is_empty() {
            blocks.push(ui::gallery(&resources.image));
        }
        let mut heading = format!("# {}", resources.title.replace('\n', " "));
        if !resources.text.is_empty() {
            heading.push('\n');
            heading.push_str(&resources.text);
        }
        blocks.push(ui::text(heading));
    }
    for (name, links) in resources.sections() {
        blocks.push(ui::separator());
        if !name.is_empty() {
            blocks.push(ui::text(format!("## {}", ui::escape(name))));
        }
        let mut buttons = Vec::new();
        for link in links {
            let label = if link.button.is_empty() {
                "Open"
            } else {
                &link.button
            };
            if link.description.is_empty() {
                buttons.push(ui::link_button(&link.label, &link.url));
            } else {
                let line = format!("**{}**\n-# {}", ui::escape(&link.label), link.description);
                blocks.push(ui::section_button(line, ui::link_button(label, &link.url)));
            }
        }
        for chunk in buttons.chunks(5) {
            blocks.push(ui::row(chunk.to_vec()));
        }
    }
    if !resources.footer.is_empty() {
        blocks.push(ui::separator());
        blocks.push(ui::text(format!("-# {}", resources.footer)));
    }
    if look.banner {
        ui::panel_card(look, &resources.title, blocks)
    } else if look.hide_bar {
        Msg::card(color, blocks).without_bar()
    } else {
        Msg::card(color, blocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_core::guild::{MAX_MESSAGE_COMPONENTS, ResourceLink};

    /// Components Discord counts, nested ones included.
    fn count(value: &Value) -> usize {
        let own = usize::from(value.get("type").is_some());
        let nested: usize = value
            .get("components")
            .and_then(Value::as_array)
            .map_or(0, |list| list.iter().map(count).sum());
        let accessory = value.get("accessory").map_or(0, count);
        own + nested + accessory
    }

    #[test]
    fn sections_and_buttons() {
        let mut config = GuildConfig::default();
        let link = |section: &str, label: &str, description: &str| ResourceLink {
            section: section.into(),
            label: label.into(),
            description: description.into(),
            button: String::new(),
            url: "https://example.com".into(),
        };
        config.resources.image = "https://example.com/banner.png".into();
        config.resources.footer = "Need a hand? Open a ticket.".into();
        config.resources.links = vec![
            link("Play now", "Browser", "No download"),
            link("Community", "Website", ""),
            link("Play now", "Telegram", "Inside Telegram"),
            link("Community", "Discord", ""),
        ];
        let msg = panel(&config);
        let card = &msg.components[0];
        let blocks = card["components"].as_array().unwrap();
        assert_eq!(blocks[0]["type"], 12);
        // Both "Play now" links together, before "Community".
        let texts: Vec<String> = blocks
            .iter()
            .filter(|b| b["type"] == 9)
            .map(|b| b["components"][0]["content"].as_str().unwrap().to_owned())
            .collect();
        assert!(texts[0].contains("Browser") && texts[1].contains("Telegram"));
        assert_eq!(blocks.last().unwrap()["type"], 10);
        let row = blocks.iter().find(|b| b["type"] == 1).unwrap();
        assert_eq!(row["components"].as_array().unwrap().len(), 2);
        assert_eq!(count(card), config.resources.components());
        assert!(count(card) <= MAX_MESSAGE_COMPONENTS);
    }
}
