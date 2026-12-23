//! State of a Rust server with the Steam server query (`A2S_INFO`, over
//! UDP): name, map, players, version and ping. Rust gives the real player
//! counts in its keywords (`cp12,mp200`), since the plain fields stop at 255.
//! `A2S_RULES` gives the map's seed and size (`world.seed`, `world.size`),
//! used by `/map`.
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
const RULES: u8 = 0x56;
const RULES_ANSWER: u8 = 0x45;
/// First 4 bytes of a packet that is one part of a long answer.
const SPLIT: [u8; 4] = [0xfe, 0xff, 0xff, 0xff];
/// Parts of a long answer accepted at most.
const MAX_PARTS: usize = 16;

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

/// A socket talking to a server typed on the dashboard: never an address
/// of the host's own network.
async fn connect(host: &str, port: u16) -> Result<UdpSocket> {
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
    Ok(socket)
}

/// The server's rules (`world.seed`, `world.size`…), from every candidate
/// port at once.
pub async fn rules_any(host: &str, port: Option<u16>) -> Result<Vec<(String, String)>> {
    let tries = candidate_ports(port)
        .into_iter()
        .map(|port| Box::pin(rules(host, port)));
    futures_util::future::select_ok(tries)
        .await
        .map(|(rules, _)| rules)
}

pub async fn rules(host: &str, port: u16) -> Result<Vec<(String, String)>> {
    let socket = connect(host, port).await?;
    // The first request asks for a challenge, sent back with the second.
    let mut challenge = [0xff; 4];
    let mut buf = vec![0u8; 1400];
    for _ in 0..3 {
        let request = [&HEADER[..], &[RULES], &challenge].concat();
        socket.send(&request).await?;
        let answer = receive(&socket, &mut buf).await?;
        if answer.len() < 5 || answer[..4] != HEADER {
            bail!("unexpected answer");
        }
        match answer[4] {
            CHALLENGE if answer.len() >= 9 => challenge.copy_from_slice(&answer[5..9]),
            RULES_ANSWER => return parse_rules(&answer[5..]).context("malformed rules"),
            _ => bail!("unexpected answer"),
        }
    }
    bail!("no rules after the challenge")
}

/// One answer, put back together when the server split it into parts.
async fn receive(socket: &UdpSocket, buf: &mut [u8]) -> Result<Vec<u8>> {
    let mut parts: Vec<Option<Vec<u8>>> = Vec::new();
    loop {
        let n = tokio::time::timeout(TIMEOUT, socket.recv(buf))
            .await
            .context("timed out")??;
        let packet = &buf[..n];
        if packet.len() < 4 || packet[..4] != SPLIT {
            return Ok(packet.to_vec());
        }
        let (total, number, body) = split_part(packet).context("malformed part")?;
        if parts.is_empty() {
            parts = vec![None; total];
        }
        if total != parts.len() || number >= total {
            bail!("inconsistent parts");
        }
        parts[number] = Some(body.to_vec());
        if parts.iter().all(Option::is_some) {
            return Ok(parts.into_iter().flatten().flatten().collect());
        }
    }
}

/// A part of a long answer (Source format, as Rust sends it): count, index
/// and payload.
fn split_part(packet: &[u8]) -> Option<(usize, usize, &[u8])> {
    let id = u32::from_le_bytes(packet.get(4..8)?.try_into().ok()?);
    if id & 0x8000_0000 != 0 {
        // Compressed answers are not used by Rust.
        return None;
    }
    let total = usize::from(*packet.get(8)?);
    let number = usize::from(*packet.get(9)?);
    if total == 0 || total > MAX_PARTS {
        return None;
    }
    Some((total, number, packet.get(12..)?))
}

/// The `A2S_RULES` answer, after its header byte.
fn parse_rules(data: &[u8]) -> Option<Vec<(String, String)>> {
    let mut r = Reader(data);
    let count = r.u16()?;
    let mut rules = Vec::new();
    for _ in 0..count {
        let (Some(key), Some(value)) = (r.string(), r.string()) else {
            break;
        };
        rules.push((key, value));
    }
    Some(rules)
}

/// Seed and size of the map, from the rules.
pub fn world(rules: &[(String, String)]) -> Option<(u32, u32)> {
    let get = |key: &str| {
        rules
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, value)| value.trim().parse::<u32>().ok())
    };
    Some((get("world.seed")?, get("world.size")?))
}

pub async fn query(host: &str, port: u16) -> Result<ServerStatus> {
    let socket = connect(host, port).await?;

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
    fn parses_rules_and_parts() {
        let mut data = 3u16.to_le_bytes().to_vec();
        for text in ["world.seed", "1337", "world.size", "4250", "fps", "60"] {
            data.extend_from_slice(text.as_bytes());
            data.push(0);
        }
        let rules = parse_rules(&data).unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(world(&rules), Some((1337, 4250)));
        assert_eq!(world(&rules[2..]), None);

        let mut part = SPLIT.to_vec();
        part.extend_from_slice(&7u32.to_le_bytes());
        part.extend_from_slice(&[2, 1, 0xe0, 0x04]);
        part.extend_from_slice(b"tail");
        assert_eq!(split_part(&part), Some((2, 1, &b"tail"[..])));
        part[7] = 0x80;
        assert_eq!(split_part(&part), None);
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
