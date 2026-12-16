//! State of a Rust server with the Steam server query (`A2S_INFO`, over
//! UDP): name, map, players, version and ping. Rust gives the real player
//! counts in its keywords (`cp12,mp200`), since the plain fields stop at 255.
//! The address is `host` or `host:port`. The query port
//! (`server.queryport`) is often not the game port: the ports right after
//! the one given (28015 when none) are asked too, and the first answer wins.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use tokio::net::UdpSocket;

use crate::gameserver::ServerStatus;

const TIMEOUT: Duration = Duration::from_secs(3);
const HEADER: [u8; 4] = [0xff; 4];
const INFO: &[u8] = b"TSource Engine Query\0";
const CHALLENGE: u8 = 0x41;
const ANSWER: u8 = 0x49;

/// Ports asked for an address: the one given (else 28015) and the two after
/// it, where hosts usually put the query port.
pub fn candidate_ports(port: Option<u16>) -> Vec<u16> {
    let first = port.unwrap_or(28015);
    (0..3)
        .filter_map(|offset| first.checked_add(offset))
        .collect()
}

/// Asks every candidate port at once; the first one that answers wins.
pub async fn query_any(host: &str, port: Option<u16>) -> Result<ServerStatus> {
    let tries = candidate_ports(port)
        .into_iter()
        .map(|port| Box::pin(query(host, port)));
    futures_util::future::select_ok(tries)
        .await
        .map(|(status, _)| status)
}

pub async fn query(host: &str, port: u16) -> Result<ServerStatus> {
    // Typed on the dashboard: never an address of the host's own network.
    let target = tokio::time::timeout(TIMEOUT, crate::netguard::public_socket(host, port))
        .await
        .context("timed out")?
        .context("no public address")?;
    let local = if target.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(local).await?;
    socket.connect(target).await?;

    let mut request = [&HEADER[..], INFO].concat();
    let mut buf = vec![0u8; 1400];
    // Servers may answer with a challenge first: the request is sent again
    // with it.
    for _ in 0..3 {
        let start = Instant::now();
        socket.send(&request).await?;
        let n = tokio::time::timeout(TIMEOUT, socket.recv(&mut buf))
            .await
            .context("timed out")??;
        let answer = &buf[..n];
        if answer.len() < 5 || answer[..4] != HEADER {
            bail!("unexpected answer");
        }
        match answer[4] {
            CHALLENGE if answer.len() >= 9 => {
                request = [&HEADER[..], INFO, &answer[5..9]].concat();
            }
            ANSWER => {
                let latency = start.elapsed().as_millis() as u64;
                return parse(&answer[5..], latency).context("malformed answer");
            }
            _ => bail!("unexpected answer"),
        }
    }
    bail!("no answer after the challenge")
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        self.0 = self.0.get(n..)?;
        Some(())
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    fn string(&mut self) -> Option<String> {
        let end = self.0.iter().position(|b| *b == 0)?;
        let text = String::from_utf8_lossy(&self.0[..end]).into_owned();
        self.0 = &self.0[end + 1..];
        Some(text)
    }
}

/// The `A2S_INFO` answer, after its header byte.
fn parse(data: &[u8], latency_ms: u64) -> Option<ServerStatus> {
    let mut r = Reader(data);
    let _protocol = r.u8()?;
    let name = r.string()?;
    let map = r.string()?;
    let _folder = r.string()?;
    let _game = r.string()?;
    let _app_id = r.u16()?;
    let mut players = u64::from(r.u8()?);
    let mut max_players = u64::from(r.u8()?);
    let _bots = r.u8()?;
    // Server type, environment, visibility, VAC.
    r.skip(4)?;
    let version = r.string().unwrap_or_default();
    let mut keywords = String::new();
    if let Some(flags) = r.u8() {
        if flags & 0x80 != 0 {
            r.skip(2)?;
        }
        if flags & 0x10 != 0 {
            r.skip(8)?;
        }
        if flags & 0x40 != 0 {
            r.skip(2)?;
            r.string()?;
        }
        if flags & 0x20 != 0 {
            keywords = r.string().unwrap_or_default();
        }
    }
    for word in keywords.split(',') {
        let number = |prefix: &str| word.strip_prefix(prefix)?.parse::<u64>().ok();
        if let Some(count) = number("cp") {
            players = count;
        } else if let Some(count) = number("mp") {
            max_players = count;
        }
    }
    let name = name.trim().to_owned();
    Some(ServerStatus {
        online: true,
        players,
        max_players,
        sample: Vec::new(),
        version: version.trim().to_owned(),
        map: map.trim().to_owned(),
        motd: if name.is_empty() {
            Vec::new()
        } else {
            vec![name]
        },
        favicon: None,
        latency_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(keywords: Option<&str>) -> Vec<u8> {
        let mut out = vec![17];
        for text in ["[EU] Big Rust", "Procedural Map", "rust", "Rust"] {
            out.extend_from_slice(text.as_bytes());
            out.push(0);
        }
        out.extend_from_slice(&252490u32.to_le_bytes()[..2]);
        out.extend_from_slice(&[255, 255, 0, b'd', b'l', 0, 1]);
        out.extend_from_slice(b"2563\0");
        match keywords {
            Some(words) => {
                out.push(0x80 | 0x20);
                out.extend_from_slice(&28015u16.to_le_bytes());
                out.extend_from_slice(words.as_bytes());
                out.push(0);
            }
            None => out.push(0),
        }
        out
    }

    #[test]
    fn ports_tried() {
        assert_eq!(candidate_ports(None), vec![28015, 28016, 28017]);
        assert_eq!(candidate_ports(Some(28025)), vec![28025, 28026, 28027]);
        assert_eq!(candidate_ports(Some(65535)), vec![65535]);
    }

    #[test]
    fn parses_rust_answers() {
        let status = parse(&answer(Some("mp400,cp312,qp5,v2563,born123")), 40).unwrap();
        assert!(status.online);
        assert_eq!((status.players, status.max_players), (312, 400));
        assert_eq!(status.map, "Procedural Map");
        assert_eq!(status.version, "2563");
        assert_eq!(status.motd, vec!["[EU] Big Rust"]);
        assert_eq!(status.latency_ms, 40);

        let plain = parse(&answer(None), 1).unwrap();
        assert_eq!((plain.players, plain.max_players), (255, 255));
        assert!(parse(&[17, b'x'], 1).is_none());
    }
}
