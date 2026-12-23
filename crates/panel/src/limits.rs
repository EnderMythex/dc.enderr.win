//! Resources a bot may use: memory, processor and disk. Panel admins set
//! them; bot owners see them and ask an administrator for more.
//!
//! Memory and processor are enforced by Docker (`docker update`): a bot
//! going over its memory is stopped by Docker and restarted. Coolify gives
//! a redeployed container no limit, so a background task applies them
//! again every minute. Docker cannot limit the disk of a container on most
//! hosts: the disk limit is a warning shown on the dashboard.

use std::{fs, io, path::Path, time::Duration};

use serde::{Deserialize, Serialize};

use crate::AppState;

const FILE_NAME: &str = "limits.json";
const ENFORCE_EVERY: Duration = Duration::from_secs(60);

pub const MEMORY_RANGE: (u32, u32) = (32, 8192);
pub const CPU_RANGE: (u32, u32) = (5, 800);
pub const DISK_RANGE: (u32, u32) = (50, 100_000);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Memory in MB (MiB, as Docker counts it).
    pub memory_mb: u32,
    /// Processor in percent of one core (100 = one full core).
    pub cpu_percent: u32,
    /// Disk in MB: the bot folder and the container's own files.
    pub disk_mb: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory_mb: 100,
            cpu_percent: 25,
            disk_mb: 250,
        }
    }
}

const MB: u64 = 1024 * 1024;

impl Limits {
    pub fn load(bot_dir: &Path) -> Self {
        fs::read_to_string(bot_dir.join(FILE_NAME))
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .map(Self::clamped)
            .unwrap_or_default()
    }

    /// Written atomically, like the bot settings.
    pub fn save(&self, bot_dir: &Path) -> io::Result<()> {
        let json = serde_json::to_string_pretty(&self.clamped()).map_err(io::Error::other)?;
        let tmp = bot_dir.join(format!(".{FILE_NAME}.tmp"));
        fs::write(&tmp, json + "\n")?;
        fs::rename(&tmp, bot_dir.join(FILE_NAME))
    }

    pub fn clamped(self) -> Self {
        let clamp = |value: u32, (low, high): (u32, u32)| value.clamp(low, high);
        Self {
            memory_mb: clamp(self.memory_mb, MEMORY_RANGE),
            cpu_percent: clamp(self.cpu_percent, CPU_RANGE),
            disk_mb: clamp(self.disk_mb, DISK_RANGE),
        }
    }

    pub fn memory_bytes(&self) -> u64 {
        u64::from(self.memory_mb) * MB
    }

    pub fn disk_bytes(&self) -> u64 {
        u64::from(self.disk_mb) * MB
    }

    /// Docker's unit: billionths of a core.
    pub fn nano_cpus(&self) -> i64 {
        i64::from(self.cpu_percent) * 10_000_000
    }
}

/// Applies every bot's limits, again and again (containers recreated by a
/// redeploy start without them).
pub async fn enforce(state: AppState) {
    loop {
        let (bots, _) = dc_core::registry::load(&state.cfg.bots_dir);
        for bot in bots {
            let limits = Limits::load(&bot.dir);
            state.docker.apply_limits(&bot, &limits).await;
        }
        tokio::time::sleep(ENFORCE_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_kept_in_range() {
        let dir = std::env::temp_dir().join(format!("dc-limits-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Limits::load(&dir), Limits::default());
        Limits {
            memory_mb: 1,
            cpu_percent: 5000,
            disk_mb: 300,
        }
        .save(&dir)
        .unwrap();
        let saved = Limits::load(&dir);
        assert_eq!(
            (saved.memory_mb, saved.cpu_percent, saved.disk_mb),
            (32, 800, 300)
        );
        assert_eq!(Limits::default().nano_cpus(), 250_000_000);
        assert_eq!(Limits::default().memory_bytes(), 100 * 1024 * 1024);
        fs::write(dir.join(FILE_NAME), "not json").unwrap();
        assert_eq!(Limits::load(&dir), Limits::default());
        fs::remove_dir_all(&dir).unwrap();
    }
}
