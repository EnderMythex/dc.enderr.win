//! Control of the bot containers through the Docker Engine API.
//!
//! Every operation first inspects the container and checks its
//! `win.enderr.dc.bot` label: the panel only ever touches containers that
//! were explicitly declared as belonging to that bot.
//!
//! A bot's container is looked up by the name in `bot.toml`, then by its
//! label: platforms such as Coolify give containers their own names.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use bollard::{
    Docker,
    errors::Error,
    models::{ContainerStateStatusEnum as State, HealthStatusEnum as Health},
    models::{ContainerStatsResponse, ContainerUpdateBody},
    query_parameters::{
        InspectContainerOptions, ListContainersOptions, LogsOptions, RestartContainerOptions,
        StatsOptions, StopContainerOptions,
    },
};
use dc_core::registry::{BotDef, CONTAINER_LABEL};
use futures_util::StreamExt;

const INSPECT_TIMEOUT: Duration = Duration::from_secs(5);
const ACTION_TIMEOUT: Duration = Duration::from_secs(40);
/// Seconds Docker waits for a graceful shutdown before killing the bot.
const STOP_GRACE_SECS: i32 = 10;
const LOG_LINES: &str = "300";
const LOG_MAX_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Running {
        /// RFC 3339 start time, as reported by Docker.
        since: Option<String>,
        health: Option<HealthState>,
    },
    Restarting,
    Paused,
    Stopped {
        exit_code: Option<i64>,
        error: Option<String>,
    },
    /// The container does not exist (not deployed yet).
    Missing,
    /// A container with that name exists but is not labelled for this bot.
    Unmanaged,
    /// Docker cannot be reached.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthState {
    Starting,
    Healthy,
    Unhealthy,
}

impl Status {
    pub fn can_start(&self) -> bool {
        matches!(self, Self::Stopped { .. })
    }

    pub fn can_stop(&self) -> bool {
        matches!(self, Self::Running { .. } | Self::Restarting | Self::Paused)
    }

    pub fn is_controllable(&self) -> bool {
        !matches!(self, Self::Missing | Self::Unmanaged | Self::Unavailable)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Start,
    Stop,
    Restart,
}

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("Docker is not reachable from the panel.")]
    Unavailable,
    #[error("This bot has not been deployed yet.")]
    Missing,
    #[error("This container is not registered for this bot.")]
    Unmanaged,
    #[error("Docker took too long to respond.")]
    Timeout,
    #[error("Docker refused the action: {0}")]
    Refused(String),
}

pub struct LogLine {
    pub time: Option<String>,
    pub text: String,
}

/// What a bot uses: processor, memory and disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    /// Percent of one processor core (100 = a full core).
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    /// Memory limit of the container, or the machine's memory.
    pub memory_limit: Option<u64>,
    /// Files written in the container itself (its writable layer).
    pub container_bytes: Option<u64>,
    /// The bot folder: settings, database, pictures.
    pub data_bytes: Option<u64>,
}

/// Processor and memory are measured again after this long.
const USAGE_FRESH: Duration = Duration::from_secs(60);
/// Disk sizes cost Docker a walk through every file of the container:
/// measured rarely.
const SIZE_FRESH: Duration = Duration::from_secs(15 * 60);
const USAGE_TIMEOUT: Duration = Duration::from_secs(6);

#[derive(Clone)]
pub struct DockerClient(Option<Docker>, UsageCache);

type UsageCache = Arc<Mutex<UsageState>>;

/// Measures, and the bots waiting for one. A single worker measures them
/// one after the other, so Docker is never asked for several at once.
#[derive(Default)]
struct UsageState {
    entries: HashMap<String, UsageEntry>,
    queue: Vec<BotDef>,
    working: bool,
    limits: HashMap<String, LimitReport>,
}

/// What happened when the limits were last applied to a bot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimitReport {
    /// Docker refused the limits (shown to panel admins).
    pub error: Option<String>,
    /// The bot went over its memory: Docker stopped it (it restarts).
    pub out_of_memory: bool,
}

#[derive(Default)]
struct UsageEntry {
    measured: Option<Instant>,
    sized: Option<Instant>,
    usage: Usage,
}

impl DockerClient {
    pub fn connect() -> Self {
        match Docker::connect_with_local_defaults() {
            Ok(docker) => Self(Some(docker), UsageCache::default()),
            Err(error) => {
                tracing::warn!(%error, "Docker client unavailable, bot control disabled");
                Self(None, UsageCache::default())
            }
        }
    }

    /// Id of the bot's container: the one named in `bot.toml`, else the most
    /// recent container labelled with the bot's slug.
    async fn find(&self, docker: &Docker, bot: &BotDef) -> Result<Option<String>, Error> {
        match docker.inspect_container(&bot.container, None).await {
            Ok(info) => return Ok(info.id.or_else(|| Some(bot.container.clone()))),
            Err(Error::DockerResponseServerError {
                status_code: 404, ..
            }) => {}
            Err(error) => return Err(error),
        }
        let filters = HashMap::from([(
            "label".to_owned(),
            vec![format!("{CONTAINER_LABEL}={}", bot.slug)],
        )]);
        let options = ListContainersOptions {
            all: true,
            filters: Some(filters),
            ..Default::default()
        };
        let mut found = docker.list_containers(Some(options)).await?;
        found.sort_by_key(|container| std::cmp::Reverse(container.created.unwrap_or(0)));
        Ok(found.into_iter().find_map(|container| container.id))
    }

    pub async fn status(&self, bot: &BotDef) -> Status {
        self.locate(bot).await.1
    }

    /// The container id and its status.
    async fn locate(&self, bot: &BotDef) -> (Option<String>, Status) {
        let Some(docker) = &self.0 else {
            return (None, Status::Unavailable);
        };
        let id = match tokio::time::timeout(INSPECT_TIMEOUT, self.find(docker, bot)).await {
            Err(_) => return (None, Status::Unavailable),
            Ok(Err(error)) => {
                tracing::warn!(bot = %bot.slug, %error, "container lookup failed");
                return (None, Status::Unavailable);
            }
            Ok(Ok(None)) => return (None, Status::Missing),
            Ok(Ok(Some(id))) => id,
        };
        let status = self.inspect(docker, bot, &id).await;
        (Some(id), status)
    }

    async fn inspect(&self, docker: &Docker, bot: &BotDef, id: &str) -> Status {
        let inspected =
            tokio::time::timeout(INSPECT_TIMEOUT, docker.inspect_container(id, None)).await;
        let info = match inspected {
            Err(_) => return Status::Unavailable,
            Ok(Err(Error::DockerResponseServerError {
                status_code: 404, ..
            })) => return Status::Missing,
            Ok(Err(error)) => {
                tracing::warn!(bot = %bot.slug, %error, "container inspection failed");
                return Status::Unavailable;
            }
            Ok(Ok(info)) => info,
        };

        let label = info
            .config
            .and_then(|config| config.labels)
            .and_then(|labels| labels.get(CONTAINER_LABEL).cloned());
        if label.as_deref() != Some(bot.slug.as_str()) {
            return Status::Unmanaged;
        }

        let state = info.state.unwrap_or_default();
        match state.status {
            Some(State::RUNNING) => Status::Running {
                since: state.started_at,
                health: state.health.and_then(|h| h.status).and_then(|h| match h {
                    Health::STARTING => Some(HealthState::Starting),
                    Health::HEALTHY => Some(HealthState::Healthy),
                    Health::UNHEALTHY => Some(HealthState::Unhealthy),
                    _ => None,
                }),
            },
            Some(State::RESTARTING) => Status::Restarting,
            Some(State::PAUSED) => Status::Paused,
            _ => Status::Stopped {
                exit_code: state.exit_code.filter(|_| state.finished_at.is_some()),
                error: state.error.filter(|e| !e.is_empty()),
            },
        }
    }

    pub async fn run(&self, bot: &BotDef, action: Action) -> Result<(), ActionError> {
        let docker = self.0.as_ref().ok_or(ActionError::Unavailable)?;
        let id = match self.locate(bot).await {
            (_, Status::Unavailable) => return Err(ActionError::Unavailable),
            (_, Status::Missing) | (None, _) => return Err(ActionError::Missing),
            (_, Status::Unmanaged) => return Err(ActionError::Unmanaged),
            (Some(id), _) => id,
        };

        let name = id.as_str();
        let request = async {
            match action {
                Action::Start => docker.start_container(name, None).await,
                Action::Stop => {
                    let options = StopContainerOptions {
                        t: Some(STOP_GRACE_SECS),
                        ..Default::default()
                    };
                    docker.stop_container(name, Some(options)).await
                }
                Action::Restart => {
                    let options = RestartContainerOptions {
                        t: Some(STOP_GRACE_SECS),
                        ..Default::default()
                    };
                    docker.restart_container(name, Some(options)).await
                }
            }
        };
        match tokio::time::timeout(ACTION_TIMEOUT, request).await {
            Err(_) => Err(ActionError::Timeout),
            // 304: already started / already stopped.
            Ok(Ok(()))
            | Ok(Err(Error::DockerResponseServerError {
                status_code: 304, ..
            })) => Ok(()),
            Ok(Err(Error::DockerResponseServerError { message, .. })) => {
                Err(ActionError::Refused(message))
            }
            Ok(Err(error)) => {
                tracing::warn!(bot = %bot.slug, %error, "container action failed");
                Err(ActionError::Unavailable)
            }
        }
    }

    /// The last measure of a bot's usage, right away. When it is old, the
    /// bot is queued for the background worker: pages never wait for it.
    pub fn usage_cached(&self, bot: &BotDef) -> Option<Usage> {
        let mut state = self.1.lock().unwrap();
        let entry = state.entries.get(&bot.slug);
        let cached = entry
            .filter(|entry| entry.usage != Usage::default())
            .map(|entry| entry.usage.clone());
        let stale = entry
            .and_then(|entry| entry.measured)
            .is_none_or(|at| at.elapsed() > USAGE_FRESH);
        if stale && self.0.is_some() && !state.queue.iter().any(|b| b.slug == bot.slug) {
            state.queue.push(bot.clone());
            if !state.working {
                state.working = true;
                let client = self.clone();
                tokio::spawn(async move { client.work().await });
            }
        }
        cached
    }

    /// The last report of [`DockerClient::apply_limits`] for a bot.
    pub fn limit_report(&self, bot: &BotDef) -> LimitReport {
        self.1
            .lock()
            .unwrap()
            .limits
            .get(&bot.slug)
            .cloned()
            .unwrap_or_default()
    }

    /// Gives the bot's container its memory and processor limits, when it
    /// does not have them yet.
    pub async fn apply_limits(&self, bot: &BotDef, limits: &crate::limits::Limits) {
        let Some(docker) = &self.0 else { return };
        let (Some(id), status) = self.locate(bot).await else {
            return;
        };
        if status == Status::Unmanaged {
            return;
        }
        let inspected =
            tokio::time::timeout(INSPECT_TIMEOUT, docker.inspect_container(&id, None)).await;
        let Ok(Ok(info)) = inspected else { return };
        let host = info.host_config.unwrap_or_default();
        let memory = i64::try_from(limits.memory_bytes()).unwrap_or(i64::MAX);
        let mut report = LimitReport {
            out_of_memory: info
                .state
                .as_ref()
                .and_then(|state| state.oom_killed)
                .unwrap_or(false),
            ..LimitReport::default()
        };
        let wanted = (Some(memory), Some(limits.nano_cpus()));
        if (
            host.memory.filter(|m| *m > 0),
            host.nano_cpus.filter(|n| *n > 0),
        ) != wanted
        {
            let update = ContainerUpdateBody {
                memory: Some(memory),
                // The same as the memory: no swap on top of it.
                memory_swap: Some(memory),
                nano_cpus: Some(limits.nano_cpus()),
                ..Default::default()
            };
            match tokio::time::timeout(ACTION_TIMEOUT, docker.update_container(&id, update)).await {
                Ok(Ok(())) => {
                    tracing::info!(bot = %bot.slug, memory_mb = limits.memory_mb, cpu = limits.cpu_percent, "limits applied");
                }
                Ok(Err(error)) => {
                    tracing::warn!(bot = %bot.slug, %error, "applying the limits failed");
                    report.error = Some(error.to_string());
                }
                Err(_) => report.error = Some("Docker did not answer in time.".into()),
            }
        }
        self.1
            .lock()
            .unwrap()
            .limits
            .insert(bot.slug.clone(), report);
    }

    /// Measures the queued bots one by one.
    async fn work(&self) {
        loop {
            let next = {
                let mut state = self.1.lock().unwrap();
                if state.queue.is_empty() {
                    state.working = false;
                    return;
                }
                let bot = state.queue.remove(0);
                let sized = state.entries.get(&bot.slug).and_then(|entry| entry.sized);
                let previous = state
                    .entries
                    .get(&bot.slug)
                    .map(|entry| entry.usage.clone());
                (bot, sized, previous)
            };
            let (bot, sized, previous) = next;
            let with_sizes = sized.is_none_or(|at| at.elapsed() > SIZE_FRESH);
            let mut usage = self.measure(&bot, with_sizes).await;
            if !with_sizes && let Some(previous) = previous {
                usage.container_bytes = previous.container_bytes;
                usage.data_bytes = previous.data_bytes;
            }
            let now = Instant::now();
            let mut state = self.1.lock().unwrap();
            let entry = state.entries.entry(bot.slug.clone()).or_default();
            entry.measured = Some(now);
            if with_sizes {
                entry.sized = Some(now);
            }
            entry.usage = usage;
        }
    }

    async fn measure(&self, bot: &BotDef, with_sizes: bool) -> Usage {
        let mut usage = Usage::default();
        let Some(docker) = &self.0 else {
            return usage;
        };
        if with_sizes {
            let dir = bot.dir.clone();
            usage.data_bytes = tokio::task::spawn_blocking(move || folder_size(&dir))
                .await
                .ok();
        }
        let (id, status) = self.locate(bot).await;
        let Some(id) = id.filter(|_| status.is_controllable()) else {
            return usage;
        };
        let stats = async {
            let options = StatsOptions {
                stream: false,
                one_shot: false,
            };
            docker.stats(&id, Some(options)).next().await
        };
        if let Ok(Some(Ok(stats))) = tokio::time::timeout(USAGE_TIMEOUT, stats).await {
            usage.cpu_percent = cpu_percent(&stats);
            (usage.memory_bytes, usage.memory_limit) = memory(&stats);
        }
        if with_sizes {
            let size = docker.inspect_container(&id, Some(InspectContainerOptions { size: true }));
            if let Ok(Ok(info)) = tokio::time::timeout(USAGE_TIMEOUT, size).await {
                usage.container_bytes = info.size_rw.and_then(|bytes| u64::try_from(bytes).ok());
            }
        }
        usage
    }

    /// Last lines of the container output (stdout and stderr).
    pub async fn logs(&self, bot: &BotDef) -> Result<Vec<LogLine>, ActionError> {
        let docker = self.0.as_ref().ok_or(ActionError::Unavailable)?;
        let id = match self.locate(bot).await {
            (_, Status::Unavailable) => return Err(ActionError::Unavailable),
            (_, Status::Missing) | (None, _) => return Err(ActionError::Missing),
            (_, Status::Unmanaged) => return Err(ActionError::Unmanaged),
            (Some(id), _) => id,
        };

        let options = LogsOptions {
            stdout: true,
            stderr: true,
            timestamps: true,
            tail: LOG_LINES.into(),
            ..Default::default()
        };
        let collect = async {
            let mut raw = String::new();
            let mut stream = docker.logs(&id, Some(options));
            while let Some(chunk) = stream.next().await {
                match chunk {
                    Ok(output) => raw.push_str(&output.to_string()),
                    Err(error) => {
                        tracing::warn!(bot = %bot.slug, %error, "reading logs failed");
                        break;
                    }
                }
                if raw.len() > LOG_MAX_BYTES {
                    break;
                }
            }
            raw
        };
        let raw = tokio::time::timeout(ACTION_TIMEOUT, collect)
            .await
            .map_err(|_| ActionError::Timeout)?;
        Ok(parse_logs(&raw))
    }
}

fn parse_logs(raw: &str) -> Vec<LogLine> {
    raw.lines()
        .map(strip_ansi)
        .map(|line| {
            // Docker prefixes each line with an RFC 3339 timestamp.
            match line.split_once(' ') {
                Some((ts, text)) if ts.len() >= 20 && ts.as_bytes().get(10) == Some(&b'T') => {
                    LogLine {
                        // `get`: a line without Docker's timestamp could
                        // have a multi-byte character there.
                        time: ts.get(..19).map(|ts| ts.replace('T', " ")),
                        text: text.to_owned(),
                    }
                }
                _ => LogLine {
                    time: None,
                    text: line,
                },
            }
        })
        .collect()
}

/// Removes terminal color codes (`ESC [ ... letter`).
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_are_parsed() {
        let raw = "2026-11-11T10:12:33.123456789Z \u{1b}[32mINFO\u{1b}[0m ready\nplain line\n";
        let lines = parse_logs(raw);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time.as_deref(), Some("2026-11-11 10:12:33"));
        assert_eq!(lines[0].text, "INFO ready");
        assert_eq!(lines[1].time, None);
        assert_eq!(lines[1].text, "plain line");
    }

    #[test]
    fn permissions_follow_state() {
        let stopped = Status::Stopped {
            exit_code: Some(0),
            error: None,
        };
        assert!(stopped.can_start() && !stopped.can_stop());
        assert!(Status::Restarting.can_stop());
        assert!(!Status::Missing.is_controllable());
        assert!(!Status::Unmanaged.can_start());
    }
}

/// Processor use between Docker's two samples, in percent of one core.
fn cpu_percent(stats: &ContainerStatsResponse) -> Option<f64> {
    let now = stats.cpu_stats.as_ref()?;
    let before = stats.precpu_stats.as_ref()?;
    let used = now.cpu_usage.as_ref()?.total_usage? as f64
        - before.cpu_usage.as_ref()?.total_usage? as f64;
    let system = now.system_cpu_usage? as f64 - before.system_cpu_usage? as f64;
    let cores = f64::from(now.online_cpus.unwrap_or(1).max(1));
    (system > 0.0 && used >= 0.0).then_some(used / system * cores * 100.0)
}

/// Memory in use (without the file cache, as `docker stats` shows it) and
/// the limit.
fn memory(stats: &ContainerStatsResponse) -> (Option<u64>, Option<u64>) {
    let Some(memory) = &stats.memory_stats else {
        return (None, None);
    };
    let cache = memory.stats.as_ref().and_then(|stats| {
        stats
            .get("inactive_file")
            .or_else(|| stats.get("total_inactive_file"))
            .or_else(|| stats.get("cache"))
            .copied()
    });
    let used = memory
        .usage
        .map(|usage| usage.saturating_sub(cache.unwrap_or(0)));
    (used, memory.limit.filter(|limit| *limit > 0))
}

/// Size of a folder and everything in it (links are not followed).
fn folder_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 200_000 {
                return total;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

#[cfg(test)]
mod usage_tests {
    use super::*;

    #[test]
    fn computes_usage() {
        let stats: ContainerStatsResponse = serde_json::from_value(serde_json::json!({
            "cpu_stats": { "cpu_usage": { "total_usage": 3_000_000u64 }, "system_cpu_usage": 200_000_000u64, "online_cpus": 4 },
            "precpu_stats": { "cpu_usage": { "total_usage": 1_000_000u64 }, "system_cpu_usage": 100_000_000u64 },
            "memory_stats": { "usage": 60_000_000u64, "limit": 1_000_000_000u64, "stats": { "inactive_file": 10_000_000u64 } }
        }))
        .unwrap();
        let cpu = cpu_percent(&stats).unwrap();
        assert!((cpu - 8.0).abs() < 1e-9, "{cpu}");
        assert_eq!(memory(&stats), (Some(50_000_000), Some(1_000_000_000)));

        let dir = std::env::temp_dir().join(format!("dc-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("sub/b"), [0u8; 5]).unwrap();
        assert_eq!(folder_size(&dir), 15);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
