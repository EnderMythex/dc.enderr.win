//! Game servers of a Discord server (Minecraft and Rust, several per
//! server): their state, asked over the network and cached, and the card
//! shown by `/server` and by the panel of each server.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use dc_core::{
    cards,
    guild::{GameKind, GameServer, Games},
};

use crate::ui::{self, Msg};

const TIMEOUT: Duration = Duration::from_secs(3);
/// Answers kept, so clicks do not hammer the server.
const CACHE: Duration = Duration::from_secs(30);
/// Refresh button of the first server (the id of the former Minecraft
/// panel, so its posted messages keep working); `smp:refresh:<n>` for the
/// others.
pub const REFRESH: &str = "smp:refresh";

#[derive(Clone, Debug, Default)]
pub struct ServerStatus {
    pub online: bool,
    pub players: u64,
    pub max_players: u64,
    /// A few names (Minecraft servers only give a sample).
    pub sample: Vec<String>,
    pub version: String,
    /// Rust: the map.
    pub map: String,
    pub motd: Vec<String>,
    pub favicon: Option<Vec<u8>>,
    pub latency_ms: u64,
}

#[derive(Default)]
pub struct Pinger {
    cache: Mutex<HashMap<String, (Instant, ServerStatus)>>,
}

impl Pinger {
    /// State of the server (offline when unreachable), cached 30 seconds.
    pub async fn status(&self, http: &reqwest::Client, server: &GameServer) -> ServerStatus {
        let address = server.address.trim().to_lowercase();
        let key = format!("{}:{address}", server.kind.id());
        if let Some((at, status)) = self.cache.lock().unwrap().get(&key)
            && at.elapsed() < CACHE
        {
            return status.clone();
        }
        let (host, port) = split(&address);
        let asked = async {
            match server.kind {
                GameKind::Minecraft => crate::minecraft::query(http, &host, port).await,
                GameKind::Rust => {
                    crate::a2s::query(&host, port.unwrap_or(GameKind::Rust.default_port())).await
                }
            }
        };
        let status = match tokio::time::timeout(TIMEOUT * 2, asked).await {
            Ok(Ok(status)) => status,
            Ok(Err(error)) => {
                tracing::debug!("{} server {address}: {error:#}", server.kind.label());
                ServerStatus::default()
            }
            Err(_) => ServerStatus::default(),
        };
        let mut cache = self.cache.lock().unwrap();
        if cache.len() > 200 {
            cache.clear();
        }
        cache.insert(key, (Instant::now(), status.clone()));
        status
    }
}

/// `host:port` -> host and port (none when not given).
pub fn split(address: &str) -> (String, Option<u16>) {
    match address.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => match port.parse() {
            Ok(port) => (host.to_owned(), Some(port)),
            Err(_) => (address.to_owned(), None),
        },
        _ => (address.to_owned(), None),
    }
}

/// Saved panel of the n-th server: `minecraft` for the first (the former
/// Minecraft panel), `game:<n>` for the others.
pub fn panel_kind(index: usize) -> String {
    if index == 0 {
        "minecraft".to_owned()
    } else {
        format!("game:{index}")
    }
}

pub fn refresh_id(index: usize) -> String {
    if index == 0 {
        REFRESH.to_owned()
    } else {
        format!("{REFRESH}:{index}")
    }
}

/// The server a Refresh button is for.
pub fn refresh_index(custom_id: &str) -> Option<usize> {
    let rest = custom_id.strip_prefix(REFRESH)?;
    if rest.is_empty() {
        return Some(0);
    }
    rest.strip_prefix(':')?.parse().ok()
}

/// The server asked for in `/server`: by name (or part of it), else the
/// first one.
pub fn find<'a>(games: &'a Games, name: Option<&str>) -> Option<(usize, &'a GameServer)> {
    let mut active = games.active();
    let Some(wanted) = name.map(str::trim).filter(|n| !n.is_empty()) else {
        return active.next();
    };
    let wanted = wanted.to_lowercase();
    let all: Vec<_> = active.collect();
    all.iter()
        .find(|(_, server)| server.name.to_lowercase() == wanted)
        .or_else(|| {
            all.iter()
                .find(|(_, server)| server.name.to_lowercase().contains(&wanted))
        })
        .copied()
}

/// The server's card: image (state, players, version or map, ping),
/// address, players online, refresh button.
pub fn card(settings: &GameServer, index: usize, status: &ServerStatus) -> Msg {
    let mut numbers = Vec::new();
    if status.online {
        numbers.push((
            "Players".to_owned(),
            format!(
                "{} / {}",
                ui::number(status.players),
                ui::number(status.max_players)
            ),
        ));
        if !status.map.is_empty() {
            numbers.push(("Map".to_owned(), ui::truncate(&status.map, 24)));
        } else if !status.version.is_empty() {
            numbers.push(("Version".to_owned(), ui::truncate(&status.version, 24)));
        }
        numbers.push(("Ping".to_owned(), format!("{} ms", status.latency_ms)));
    }
    let motd = if status.online {
        status.motd.clone()
    } else {
        vec!["The server is not answering right now.".to_owned()]
    };
    let label = GameServer::default_name(settings.kind);
    let svg = cards::server(&cards::ServerCard {
        label: &label,
        name: &settings.name,
        address: &settings.address,
        online: status.online,
        motd: &motd,
        icon: status.favicon.as_deref(),
        numbers: &numbers,
    });
    let mut children = Vec::new();
    if !settings.description.trim().is_empty() {
        children.push(ui::text(ui::truncate(settings.description.trim(), 1500)));
    }
    let address = settings.address.replace('`', "");
    let mut lines = vec![format!("**Address** `{address}`")];
    if status.online && settings.show_players && !status.sample.is_empty() {
        let names: Vec<String> = status.sample.iter().map(|n| ui::escape(n)).collect();
        lines.push(format!("**Online** {}", names.join(", ")));
    }
    lines.push(format!("-# Checked <t:{}:R>", dc_core::now()));
    children.push(ui::separator());
    children.push(ui::text(lines.join("\n")));
    children.push(ui::row(vec![ui::button(
        ui::STYLE_SECONDARY,
        "Refresh",
        &refresh_id(index),
    )]));
    let fallback = vec![ui::text(format!("## {}", ui::escape(&settings.name)))];
    let color = if status.online { ui::GREEN } else { ui::RED };
    Msg::with_image(color, "server.png", svg, children, fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_ids_and_cards() {
        assert_eq!(split("play.misty.fr"), ("play.misty.fr".into(), None));
        assert_eq!(split("1.2.3.4:25570"), ("1.2.3.4".into(), Some(25570)));
        assert_eq!(refresh_index(REFRESH), Some(0));
        assert_eq!(refresh_index(&refresh_id(3)), Some(3));
        assert_eq!(refresh_index("smp:refreshx"), None);
        assert_eq!(panel_kind(0), "minecraft");
        assert_eq!(panel_kind(2), "game:2");

        let games = Games {
            enabled: true,
            servers: vec![
                GameServer {
                    address: "play.misty.fr".into(),
                    name: "Misty SMP".into(),
                    ..GameServer::default()
                },
                GameServer {
                    kind: GameKind::Rust,
                    address: "rust.example.com:28017".into(),
                    name: "Rust Main".into(),
                    ..GameServer::default()
                },
            ],
        };
        assert_eq!(find(&games, None).unwrap().0, 0);
        assert_eq!(find(&games, Some("rust")).unwrap().0, 1);
        assert_eq!(find(&games, Some("RUST MAIN")).unwrap().0, 1);
        assert!(find(&games, Some("hypixel")).is_none());

        let online = ServerStatus {
            online: true,
            players: 3,
            max_players: 50,
            sample: vec!["Ender_*".into()],
            ..ServerStatus::default()
        };
        let text = card(&games.servers[0], 0, &online).payload().to_string();
        assert!(text.contains("play.misty.fr") && text.contains("Ender\\\\_\\\\*"));
        let offline = card(&games.servers[1], 1, &ServerStatus::default())
            .payload()
            .to_string();
        assert!(offline.contains("smp:refresh:1") && !offline.contains("**Online**"));
    }
}
