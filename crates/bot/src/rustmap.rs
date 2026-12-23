//! `/map`: the map of a Rust server. Its seed and size come from the server
//! (`A2S_RULES`) or the dashboard; the picture from RustMaps.com when the
//! bot has a `RUSTMAPS_API_KEY` (`.env` or `RUSTMAPS_API_KEY_<SLUG>`),
//! else a link to the map's RustMaps page. A picture link set on the
//! dashboard (custom maps) is shown as it is.

use std::time::Duration;

use dc_core::guild::{GameKind, GameServer, Games, MapSource};
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::{
    app::App,
    gameserver,
    ui::{self, Msg},
};

const API: &str = "https://api.rustmaps.com/v4/maps";
const TIMEOUT: Duration = Duration::from_secs(8);

/// What RustMaps knows about a map.
#[derive(Debug, PartialEq, Eq)]
enum Lookup {
    Ready {
        image: String,
        page: String,
    },
    /// Asked for: RustMaps draws it within a few minutes.
    Generating,
    Failed,
}

/// The Rust server asked for: by name, else the first Rust server.
pub fn find<'a>(games: &'a Games, name: Option<&str>) -> Option<&'a GameServer> {
    let wanted = name.map(str::trim).filter(|n| !n.is_empty());
    match wanted {
        Some(_) => gameserver::find(games, wanted)
            .map(|(_, server)| server)
            .filter(|server| server.kind == GameKind::Rust),
        None => games
            .active()
            .map(|(_, server)| server)
            .find(|server| server.kind == GameKind::Rust),
    }
}

pub fn page_url(size: u32, seed: u32) -> String {
    format!("https://rustmaps.com/map/{size}_{seed}")
}

fn api_key(app: &App) -> Option<String> {
    dc_core::registry::read_env(&app.dir, "RUSTMAPS_API_KEY").filter(|key| !key.trim().is_empty())
}

async fn lookup(app: &App, key: &str, size: u32, seed: u32) -> Lookup {
    let url = format!("{API}/{size}/{seed}?staging=false");
    let answer = app
        .web
        .get(&url)
        .header("X-API-Key", key)
        .timeout(TIMEOUT)
        .send()
        .await;
    match answer {
        Ok(response) if response.status().is_success() => {
            let body: Value = response.json().await.unwrap_or_default();
            ready(&body["data"]).unwrap_or(Lookup::Generating)
        }
        Ok(response) if response.status() == StatusCode::NOT_FOUND => {
            // Never drawn: ask for it.
            let asked = app
                .web
                .post(API)
                .header("X-API-Key", key)
                .timeout(TIMEOUT)
                .json(&json!({ "size": size, "seed": seed, "staging": false }))
                .send()
                .await;
            match asked {
                Ok(response)
                    if response.status().is_success()
                        || response.status() == StatusCode::CONFLICT =>
                {
                    Lookup::Generating
                }
                Ok(response) => {
                    tracing::warn!(status = %response.status(), "RustMaps refused to draw a map");
                    Lookup::Failed
                }
                Err(error) => {
                    tracing::warn!(%error, "RustMaps cannot be reached");
                    Lookup::Failed
                }
            }
        }
        // 409: being drawn.
        Ok(response) if response.status() == StatusCode::CONFLICT => Lookup::Generating,
        Ok(response) => {
            tracing::warn!(status = %response.status(), "RustMaps answered with an error");
            Lookup::Failed
        }
        Err(error) => {
            tracing::warn!(%error, "RustMaps cannot be reached");
            Lookup::Failed
        }
    }
}

/// The picture of a drawn map (with its monument icons when there is one).
fn ready(data: &Value) -> Option<Lookup> {
    let image = ["imageIconUrl", "imageUrl", "thumbnailUrl"]
        .iter()
        .find_map(|key| {
            data[*key]
                .as_str()
                .filter(|url| url.starts_with("https://"))
        })?;
    let page = data["url"]
        .as_str()
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_default();
    Some(Lookup::Ready {
        image: image.to_owned(),
        page: page.to_owned(),
    })
}

fn title(server: &GameServer) -> String {
    format!("### 🗺️ {}", ui::escape(&server.name))
}

/// The answer to `/map`.
pub async fn card(app: &App, server: &GameServer) -> Msg {
    let (size, seed) = match server.map_source() {
        MapSource::Picture(url) => {
            return Msg::card(ui::BLUE, vec![ui::text(title(server)), ui::gallery(&url)]);
        }
        MapSource::World { size, seed } => (size, seed),
        MapSource::Auto => {
            let (host, port) = gameserver::split(&server.address);
            let rules = tokio::time::timeout(TIMEOUT, crate::a2s::rules_any(&host, port)).await;
            match rules {
                Ok(Ok(rules)) => match crate::a2s::world(&rules) {
                    Some(world) => world,
                    None => {
                        return Msg::warning(
                            "Map unknown",
                            "The server does not tell its map's seed and size (custom map?). An administrator can enter them, or a picture link, in the Game servers section of the dashboard.",
                        );
                    }
                },
                _ => {
                    return Msg::warning(
                        "Server not answering",
                        "The server did not answer, so its map is unknown. Try again in a moment, or enter the map's size and seed in the Game servers section of the dashboard.",
                    );
                }
            }
        }
    };
    let page = page_url(size, seed);
    let details = format!("Size **{}** · Seed **{seed}**", ui::number(u64::from(size)));
    let Some(key) = api_key(app) else {
        return Msg::card(
            ui::BLUE,
            vec![
                ui::text(title(server)),
                ui::text(details),
                ui::row(vec![ui::link_button("Open the map on RustMaps", &page)]),
            ],
        );
    };
    match lookup(app, &key, size, seed).await {
        Lookup::Ready { image, page: drawn } => {
            let page = if drawn.is_empty() { page } else { drawn };
            Msg::card(
                ui::BLUE,
                vec![
                    ui::text(title(server)),
                    ui::text(details),
                    ui::gallery(&image),
                    ui::row(vec![ui::link_button("Open the map on RustMaps", &page)]),
                ],
            )
        }
        Lookup::Generating => Msg::card(
            ui::AMBER,
            vec![
                ui::text(title(server)),
                ui::text(format!(
                    "{details}\nRustMaps is drawing this map: try `/map` again in a few minutes."
                )),
                ui::row(vec![ui::link_button("Open the map on RustMaps", &page)]),
            ],
        ),
        Lookup::Failed => Msg::card(
            ui::BLUE,
            vec![
                ui::text(title(server)),
                ui::text(format!(
                    "{details}\nThe picture cannot be loaded right now."
                )),
                ui::row(vec![ui::link_button("Open the map on RustMaps", &page)]),
            ],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rustmaps_answers() {
        let data = json!({
            "imageUrl": "https://content.rustmaps.com/maps/a/map.png",
            "imageIconUrl": "https://content.rustmaps.com/maps/a/icons.png",
            "url": "https://rustmaps.com/map/abc"
        });
        assert_eq!(
            ready(&data),
            Some(Lookup::Ready {
                image: "https://content.rustmaps.com/maps/a/icons.png".into(),
                page: "https://rustmaps.com/map/abc".into(),
            })
        );
        assert_eq!(ready(&json!({ "imageUrl": "http://x" })), None);
        assert_eq!(page_url(4250, 1337), "https://rustmaps.com/map/4250_1337");
    }

    #[test]
    fn finds_rust_servers() {
        let games = Games {
            enabled: true,
            servers: vec![
                GameServer {
                    address: "play.misty.fr".into(),
                    name: "SMP".into(),
                    ..GameServer::default()
                },
                GameServer {
                    kind: GameKind::Rust,
                    address: "1.2.3.4:28018".into(),
                    name: "Solo".into(),
                    ..GameServer::default()
                },
            ],
        };
        assert_eq!(find(&games, None).unwrap().name, "Solo");
        assert_eq!(find(&games, Some("solo")).unwrap().name, "Solo");
        assert!(find(&games, Some("smp")).is_none());
    }
}
