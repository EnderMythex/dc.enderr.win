//! GitHub in Discord (ported from the Misty bot): new releases announced
//! with a drawn banner, their notes and download links, and the activity of
//! repositories (commits, pull requests, issues, stars, forks, tags and
//! branches) with their line counts and a thread holding every commit.
//!
//! GitHub's "events" API can be hours late, so the repositories are read
//! directly and compared with the previous check. The first check of a
//! repository only records where it stands: nothing old is announced.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use dc_core::{
    cards::{self, Chip},
    guild::{GitHubFeed, Releases},
};

use crate::{
    api::ApiError,
    app::App,
    ghtext::{self, Diffstat, plural},
    github::{self, Actor, Asset, Commit, CommitChanges, FileChange, GitHub, Release, Ticket},
    ui::{self, Msg},
};

const RELEASE_EVERY: Duration = Duration::from_secs(120);
const ACTIVITY_EVERY: Duration = Duration::from_secs(60);

/// Without a token (60 requests per hour for the whole bot), check less often.
fn pace(app: &App, normal: Duration, without_token: u64) -> Duration {
    if app.github.authenticated() {
        normal
    } else {
        normal.max(Duration::from_secs(without_token))
    }
}

fn log_error(what: &str, error: &anyhow::Error) {
    if !github::is_rate_limited(error) {
        tracing::warn!("{what}: {error:#}");
    }
}

/// Servers the bot is in, with their configuration.
fn servers(app: &App) -> Vec<(String, Arc<dc_core::guild::GuildConfig>)> {
    let ids: Vec<String> = app.guilds.lock().unwrap().keys().cloned().collect();
    ids.into_iter()
        .map(|id| {
            let config = app.config(&id);
            (id, config)
        })
        .collect()
}

fn repo_name(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

fn short_sha(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

// ---------------------------------------------------------------- releases

/// Notes shown in an announcement, in characters.
const NOTES_LENGTH: usize = 1500;
/// Files listed under an announcement.
const MAX_RELEASE_FILES: usize = 6;
const RELEASE_BLUE: u32 = 0x6F9CFF;

/// What an announcement adds to GitHub's data: the version it follows, the
/// changes since, and the project's picture.
#[derive(Debug, Clone, Default)]
pub struct ReleaseExtras {
    /// Tag of the version before.
    pub previous: Option<String>,
    /// No version before this one.
    pub first: bool,
    /// Commits, lines and files since the previous version.
    pub changes: Option<Diffstat>,
    /// Picture of the repository's owner, drawn on the banner.
    pub logo: Option<Vec<u8>>,
}

/// The version a release follows: the previous stable one for a stable
/// release (else the previous one), the previous one for a pre-release.
/// GitHub lists the newest first.
fn previous_release<'a>(list: &'a [Release], release: &Release) -> Option<&'a Release> {
    let older = &list[list.iter().position(|r| r.id == release.id)? + 1..];
    older
        .iter()
        .find(|r| release.prerelease || !r.prerelease)
        .or_else(|| older.first())
}

/// Looks up what the announcement of `release` shows beyond GitHub's list.
pub async fn release_extras(
    app: &App,
    repo: &str,
    list: &[Release],
    release: &Release,
) -> ReleaseExtras {
    let previous = previous_release(list, release);
    let changes = match previous {
        Some(previous) => changes_between(app, repo, &previous.tag_name, &release.tag_name).await,
        None => None,
    };
    ReleaseExtras {
        previous: previous.map(|r| r.tag_name.clone()),
        // GitHub lists 100 releases at most: the last one may not be the first.
        first: list.len() < 100 && list.last().is_some_and(|last| last.id == release.id),
        changes,
        logo: project_logo(app, repo).await,
    }
}

/// What changed between two versions, kept: it does not change, and
/// `/release` would otherwise ask GitHub each time.
static CHANGES: LazyLock<Mutex<HashMap<String, Diffstat>>> = LazyLock::new(Mutex::default);

async fn changes_between(app: &App, repo: &str, base: &str, head: &str) -> Option<Diffstat> {
    let key = format!("{repo} {base}...{head}");
    if let Some(known) = CHANGES.lock().unwrap().get(&key) {
        return Some(*known);
    }
    match app.github.compare(repo, base, head).await {
        Ok(comparison) => {
            let changes = Diffstat {
                commits: Some(comparison.total_commits),
                ..Diffstat::of_files(&comparison.files)
            };
            let mut known = CHANGES.lock().unwrap();
            if known.len() >= 200 {
                known.clear();
            }
            known.insert(key, changes);
            Some(changes)
        }
        Err(error) => {
            log_error(&format!("changes of {repo} {head}"), &error);
            None
        }
    }
}

/// The announcement of `release`, with everything looked up.
pub async fn release_message(
    app: &App,
    settings: &Releases,
    repo: &str,
    list: &[Release],
    release: &Release,
    mention: bool,
) -> Msg {
    let extras = release_extras(app, repo, list, release).await;
    release_card(settings, repo, release, &extras, mention)
}

/// Picture of each repository owner, and when it was looked up.
type Logos = HashMap<String, (Instant, Option<Vec<u8>>)>;

/// Pictures of repository owners (the project's logo), kept a few hours.
static LOGOS: LazyLock<Mutex<Logos>> = LazyLock::new(Mutex::default);
const LOGO_LIFETIME: Duration = Duration::from_secs(6 * 3600);
const MAX_LOGO_BYTES: usize = 1024 * 1024;

async fn project_logo(app: &App, repo: &str) -> Option<Vec<u8>> {
    let owner = repo.split('/').next().filter(|o| !o.is_empty())?.to_owned();
    if let Some((at, logo)) = LOGOS.lock().unwrap().get(&owner)
        && at.elapsed() < LOGO_LIFETIME
    {
        return logo.clone();
    }
    // The repository's details are kept by the GitHub client: asking again
    // costs nothing when they did not change.
    let picture = match app.github.repo(repo).await {
        Ok(info) => info.owner.map(|owner| owner.avatar_url),
        Err(error) => {
            log_error(&format!("details of {repo}"), &error);
            None
        }
    };
    let logo = match picture {
        Some(url) => download_logo(app, &url).await,
        None => None,
    };
    let mut logos = LOGOS.lock().unwrap();
    if logos.len() >= 100 {
        logos.clear();
    }
    logos.insert(owner, (Instant::now(), logo.clone()));
    logo
}

/// The picture at `url`, only from GitHub's picture server, 240 pixels wide.
async fn download_logo(app: &App, url: &str) -> Option<Vec<u8>> {
    let url = logo_address(url)?;
    let response = app
        .web
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|n| n > MAX_LOGO_BYTES as u64)
    {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    (bytes.len() <= MAX_LOGO_BYTES && dc_core::render::image_type(&bytes).is_some())
        .then(|| bytes.to_vec())
}

/// `https://avatars.githubusercontent.com/u/1?v=4` -> the same at 240
/// pixels; any other address is refused.
fn logo_address(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://avatars.githubusercontent.com/")?;
    if rest.is_empty() || rest.contains(['#', '@', '\\', ' ']) {
        return None;
    }
    let join = if rest.contains('?') { '&' } else { '?' };
    Some(format!("{url}{join}s=240"))
}

/// `2026-11-11T02:52:10Z` -> `Nov 11, 2026`.
fn release_day(iso: Option<&str>) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(iso) = iso.filter(|iso| github::unix(Some(iso)).is_some()) else {
        return String::new();
    };
    let month = iso
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
        .copied()
        .unwrap_or("");
    let day = iso.get(8..10).unwrap_or("").trim_start_matches('0');
    format!("{month} {day}, {}", iso.get(..4).unwrap_or(""))
}

/// The release's title when it says more than the version: "1.4.1 –
/// Winter update" -> "Winter update"; "Mistly v1.4.1" or "Version 1.4.1"
/// -> nothing.
fn release_title(release: &Release, project: &str) -> Option<String> {
    let mut name = release.name.as_deref()?.trim().to_owned();
    let tag = release.tag_name.as_str();
    let bare = tag.trim_start_matches(['v', 'V']);
    for known in [tag, bare, project].into_iter().filter(|k| !k.is_empty()) {
        // ASCII lowercase keeps every byte where it was.
        if let Some(at) = name.to_ascii_lowercase().find(&known.to_ascii_lowercase()) {
            name.replace_range(at..at + known.len(), "");
        }
    }
    let name = name.trim_matches(|c: char| c.is_whitespace() || "-–—:·|()[]".contains(c));
    let generic = ["v", "version", "release", "update"];
    (!name.is_empty() && !generic.contains(&name.to_ascii_lowercase().as_str()))
        .then(|| name.to_owned())
}

/// Text under the version on the banner: title, day, author.
fn release_subtitle(release: &Release, project: &str) -> String {
    let mut parts = Vec::new();
    parts.extend(release_title(release, project));
    let day = release_day(release.published_at.as_deref());
    if !day.is_empty() {
        parts.push(day);
    }
    if let Some(author) = release
        .author
        .as_ref()
        .filter(|a| !a.login.ends_with("[bot]"))
    {
        parts.push(format!("by {}", author.login));
    }
    parts.join(" · ")
}

/// The numbers under the version: changes since the previous one, or
/// "First release"; downloads once there are some.
fn release_chips(release: &Release, extras: &ReleaseExtras) -> Vec<Chip> {
    let mut chips = Vec::new();
    if let (Some(previous), Some(changes)) = (&extras.previous, &extras.changes) {
        let commits = changes.commits.unwrap_or(0);
        chips.push(Chip::Text(format!(
            "{} commit{} since {previous}",
            ui::number(commits),
            plural(commits)
        )));
        if changes.additions + changes.deletions > 0 {
            chips.push(Chip::Lines(changes.additions, changes.deletions));
        }
        if changes.files > 0 {
            chips.push(Chip::Text(format!(
                "{} file{} changed",
                ui::number(changes.files),
                plural(changes.files)
            )));
        }
    } else if extras.first {
        chips.push(Chip::Accent("First release".into()));
    }
    let downloads = release.downloads();
    if downloads > 0 {
        chips.push(Chip::Text(format!(
            "{} download{}",
            ui::number(downloads),
            plural(downloads)
        )));
    }
    chips
}

/// The files people download (no update metadata or checksums).
fn downloads(release: &Release) -> Vec<&Asset> {
    release
        .assets
        .iter()
        .filter(|asset| ghtext::is_download(&asset.name))
        .collect()
}

fn usable_link(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.contains(['(', ')', ' ', '<', '>'])
}

/// "**Files**" and one line per file: its system, a direct link, its size
/// and, once there are some, its downloads.
fn files_text(release: &Release) -> Option<String> {
    let files = downloads(release);
    if files.is_empty() {
        return None;
    }
    let mut lines = vec!["**Files**".to_owned()];
    for asset in files.iter().take(MAX_RELEASE_FILES) {
        let name = ui::escape(&asset.name);
        let link = if usable_link(&asset.browser_download_url) {
            format!("[{name}]({})", asset.browser_download_url)
        } else {
            name
        };
        let mut line = format!(
            "{} {link} · {}",
            ghtext::platform_icon(&asset.name),
            ghtext::size(asset.size)
        );
        if asset.download_count > 0 {
            line.push_str(&format!(
                " · {} download{}",
                ui::number(asset.download_count),
                plural(asset.download_count)
            ));
        }
        lines.push(line);
    }
    if files.len() > MAX_RELEASE_FILES {
        lines.push(format!(
            "-# + {} more on GitHub",
            files.len() - MAX_RELEASE_FILES
        ));
    }
    Some(lines.join("\n"))
}

/// Where "Download" goes: the address set on the dashboard, else the file
/// itself when there is only one.
fn download_link(settings: &Releases, release: &Release) -> Option<String> {
    if !settings.download_url.is_empty() {
        return Some(settings.download_url.clone());
    }
    match downloads(release).as_slice() {
        [only] if usable_link(&only.browser_download_url) => {
            Some(only.browser_download_url.clone())
        }
        _ => None,
    }
}

/// Announcement of a version: a drawn banner (project picture, version,
/// day, author and the changes since the previous version), the notes made
/// readable on Discord, the files with direct links, and buttons. The role
/// is mentioned above the card. `mention`: announcements, not `/release`.
pub fn release_card(
    settings: &Releases,
    repo: &str,
    release: &Release,
    extras: &ReleaseExtras,
    mention: bool,
) -> Msg {
    let project = repo_name(repo);
    let label = if release.prerelease {
        "Pre-release"
    } else {
        "New version"
    };
    let color = settings.look.color_or(if release.prerelease {
        ui::AMBER
    } else {
        RELEASE_BLUE
    });
    let subtitle = release_subtitle(release, project);
    let chips = release_chips(release, extras);
    let svg = cards::release(&cards::ReleaseCard {
        label,
        project,
        version: &release.tag_name,
        subtitle: &subtitle,
        chips: &chips,
        logo: extras.logo.as_deref(),
        accent: color,
    });

    let notes = release
        .body
        .as_deref()
        .map(|body| ghtext::release_notes(body, repo, NOTES_LENGTH));
    let mut children = Vec::new();
    if let Some(notes) = notes.as_ref().filter(|n| !n.text.is_empty()) {
        children.push(ui::text(notes.text.clone()));
        if notes.cut {
            children.push(ui::text(format!(
                "-# The notes go on [on GitHub]({}).",
                release.html_url
            )));
        }
    }
    if let Some(files) = files_text(release) {
        if !children.is_empty() {
            children.push(ui::separator());
        }
        children.push(ui::text(files));
    }
    let mut buttons = Vec::new();
    if let Some(url) = download_link(settings, release) {
        buttons.push(ui::link_button("Download", &url));
    }
    buttons.push(ui::link_button("Release notes", &release.html_url));
    let changelog = notes
        .and_then(|n| n.changelog)
        .or_else(|| {
            extras.previous.as_ref().map(|previous| {
                format!(
                    "https://github.com/{repo}/compare/{}...{}",
                    github::segment(previous),
                    github::segment(&release.tag_name)
                )
            })
        })
        .filter(|url| usable_link(url));
    if let Some(url) = changelog {
        buttons.push(ui::link_button("Changelog", &url));
    }
    children.push(ui::row(buttons));

    let mut fallback = format!(
        "## {} {}\n-# {label}",
        ui::escape(project),
        ui::escape(&release.tag_name)
    );
    if !subtitle.is_empty() {
        fallback.push_str(&format!(" · {}", ui::escape(&subtitle)));
    }
    let mut msg = Msg::with_image(
        color,
        "release.png",
        svg,
        children,
        vec![ui::text(fallback)],
    );
    if settings.look.hide_bar {
        msg = msg.without_bar();
    }
    if let Some(role) = settings.role.as_deref().filter(|_| mention) {
        msg = msg.prepend(ui::text(format!("<@&{role}>")));
        msg.ping_roles = vec![role.to_owned()];
    }
    msg
}

/// `/download`: the latest version and its links.
pub fn download_card(settings: &Releases, repo: &str, latest: Option<&Release>) -> Msg {
    let mut children = vec![ui::text(format!("## Download {}", repo_name(repo)))];
    match latest {
        Some(release) => {
            let when = github::unix(release.published_at.as_deref())
                .map(|t| format!(" · <t:{t}:R>"))
                .unwrap_or_default();
            children.push(ui::text(format!(
                "**Latest version** `{}`{when}\n**Downloads** {}",
                release.tag_name.replace('`', ""),
                ui::number(release.downloads())
            )));
            if let Some(files) = files_text(release) {
                children.push(ui::text(files));
            }
            let download =
                download_link(settings, release).unwrap_or_else(|| release.html_url.clone());
            let mut buttons = vec![ui::link_button("Download", &download)];
            if !settings.website.is_empty() {
                buttons.push(ui::link_button("Website", &settings.website));
            }
            buttons.push(ui::link_button("GitHub", &release.html_url));
            children.push(ui::row(buttons));
        }
        None => children.push(ui::text(
            "GitHub cannot be reached right now, or there is no release yet.",
        )),
    }
    Msg::card(ui::BLUE, children)
}

/// The repository announced on this server, if set up.
pub fn release_repo(settings: &Releases) -> Option<&str> {
    Some(settings.repo.as_str()).filter(|repo| !repo.is_empty())
}

async fn check_releases(app: &App) {
    let servers = servers(app);
    let repos: BTreeSet<String> = servers
        .iter()
        .filter(|(_, c)| c.releases.enabled)
        .flat_map(|(_, c)| c.releases.all_alerts())
        .filter(|alert| alert.channel.is_some())
        .filter_map(|alert| release_repo(&alert).map(str::to_owned))
        .collect();
    for repo in repos {
        let list = match app.github.releases(&repo).await {
            Ok(list) => list,
            Err(error) => {
                log_error(&format!("releases of {repo}"), &error);
                continue;
            }
        };
        let Some(max) = list.iter().map(|r| r.id).max() else {
            continue;
        };
        let seen = app.watch.update(|s| {
            s.releases
                .insert(repo.clone(), max.max(*s.releases.get(&repo).unwrap_or(&0)))
        });
        let Some(seen) = seen else {
            tracing::info!(repo, "releases: starting point recorded");
            continue;
        };
        let mut fresh: Vec<&Release> = list.iter().filter(|r| r.id > seen).collect();
        fresh.sort_by_key(|r| r.id);
        for release in fresh {
            tracing::info!(repo, tag = release.tag_name, "new release");
            let extras = release_extras(app, &repo, &list, release).await;
            for (guild, config) in &servers {
                for settings in config.releases.all_alerts() {
                    let Some(channel) = settings.channel.as_deref() else {
                        continue;
                    };
                    if !settings.enabled
                        || settings.repo != repo
                        || (release.prerelease && !settings.prereleases)
                    {
                        continue;
                    }
                    let msg = release_card(&settings, &repo, release, &extras, true);
                    if let Err(error) = app.api.send_message(channel, &msg).await {
                        tracing::warn!(guild, %error, "announcing a release failed");
                    }
                }
            }
        }
    }
}

pub async fn watch_releases(app: Arc<App>) {
    loop {
        tokio::time::sleep(pace(&app, RELEASE_EVERY, 600)).await;
        check_releases(&app).await;
    }
}

// ---------------------------------------------------------------- activity

/// Commits listed in the thread under a push.
const MAX_THREAD_COMMITS: usize = 10;
/// Commits whose line counts and files are asked without a token.
const MAX_DETAILED_WITHOUT_TOKEN: usize = 3;
/// Files listed under a commit in the thread.
const MAX_COMMIT_FILES: usize = 12;
/// Characters of a commit message shown in the thread (Discord allows 4000
/// per message, with the title, the trailers and the files).
const MESSAGE_LENGTH: usize = 1600;

/// Something new in a repository, ready to be shown.
#[derive(Debug, Clone)]
pub struct Activity {
    /// One of `dc_core::guild::GITHUB_EVENTS`.
    pub kind: &'static str,
    pub repo: String,
    pub actor: Actor,
    pub title: String,
    pub details: Option<String>,
    pub url: String,
    pub color: u32,
    /// Lines added and removed (pushes and pull requests).
    pub stats: Option<Diffstat>,
    /// The commits of a push, for the thread under its card.
    pub thread: Option<CommitThread>,
}

/// The thread under a push: one message per commit.
#[derive(Debug, Clone)]
pub struct CommitThread {
    pub name: String,
    /// Newest first, like the card.
    pub commits: Vec<CommitView>,
    /// Commits of the push left out (too many).
    pub more: usize,
    /// Every change of the push on GitHub.
    pub compare_url: String,
}

/// One commit as the thread shows it.
#[derive(Debug, Clone)]
pub struct CommitView {
    pub sha: String,
    /// The whole message.
    pub message: String,
    pub author: Actor,
    /// When it was written (ISO 8601).
    pub date: Option<String>,
    pub stats: Option<Diffstat>,
    pub files: Vec<FileChange>,
}

/// What the servers following a repository want beyond the cards: each
/// costs GitHub requests, so nothing is asked when nobody wants it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wants {
    pub stats: bool,
    pub threads: bool,
}

const MERGED: u32 = 0xA371F7;
const STAR: u32 = 0xE3B341;
const GIT: u32 = 0x8B949E;
const PUSH: u32 = 0x6F9CFF;

/// Default author: the owner of the repository.
fn owner(repo: &str) -> Actor {
    let login = repo.split('/').next().unwrap_or(repo).to_owned();
    Actor {
        avatar_url: format!("https://github.com/{login}.png"),
        login,
    }
}

/// A link to the GitHub account; plain text for a name that is not one
/// (a git author without account, `github-actions[bot]`).
fn actor_link(actor: &Actor) -> String {
    let login = &actor.login;
    let is_login = (1..=39).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if is_login {
        format!("[**{login}**](https://github.com/{login})")
    } else {
        format!("**{}**", ui::escape(login))
    }
}

/// First line of a commit message, cleaned for Discord.
fn first_line(message: &str) -> String {
    let line = message
        .lines()
        .next()
        .unwrap_or("")
        .replace(['`', '[', ']'], "");
    ui::truncate(&line, 72)
}

/// The card of an activity; `show_stats` adds its line counts.
pub fn card(activity: &Activity, show_stats: bool) -> Msg {
    let repo = &activity.repo;
    let mut text = format!(
        "-# [{repo}](https://github.com/{repo}) · <t:{}:R>\n{}",
        dc_core::now(),
        activity.title
    );
    if let Some(details) = &activity.details {
        text.push('\n');
        text.push_str(details);
    }
    if show_stats && let Some(stats) = &activity.stats {
        text.push('\n');
        text.push_str(&ghtext::stats_line(stats));
    }
    Msg::card(
        activity.color,
        vec![
            ui::section_thumb(text, &activity.actor.avatar_url),
            ui::row(vec![ui::link_button("View on GitHub", &activity.url)]),
        ],
    )
}

/// The messages of the thread under a push: one card per commit with its
/// whole message and, when `show_stats`, its lines and files.
pub fn thread_messages(
    repo: &str,
    thread: &CommitThread,
    show_stats: bool,
    color: u32,
) -> Vec<Msg> {
    let mut messages: Vec<Msg> = thread
        .commits
        .iter()
        .map(|commit| commit_message(repo, commit, show_stats, color))
        .collect();
    if thread.more > 0 {
        messages.push(Msg::card(
            color,
            vec![ui::text(format!(
                "-# + {} more commit{} · [See every change on GitHub]({})",
                thread.more,
                plural(thread.more as u64),
                thread.compare_url
            ))],
        ));
    }
    messages
}

fn commit_message(repo: &str, commit: &CommitView, show_stats: bool, color: u32) -> Msg {
    let parts = ghtext::commit_text(&commit.message);
    let url = format!("https://github.com/{repo}/commit/{}", commit.sha);
    let short = short_sha(&commit.sha);
    let title = if parts.title.is_empty() {
        format!("Commit {short}")
    } else {
        ghtext::commit_title(&parts.title, repo)
    };
    let when = github::unix(commit.date.as_deref())
        .map(|t| format!(" · <t:{t}:R>"))
        .unwrap_or_default();
    let mut head = format!(
        "### {title}\n-# [`{short}`]({url}) · {}{when}",
        actor_link(&commit.author)
    );
    if show_stats && let Some(stats) = &commit.stats {
        head.push('\n');
        head.push_str(&ghtext::stats_line(stats));
    }
    let mut children = vec![ui::section_thumb(head, &commit.author.avatar_url)];
    if !parts.body.is_empty() {
        let (body, cut) = ghtext::commit_body(&parts.body, repo, MESSAGE_LENGTH);
        children.push(ui::text(body));
        if cut {
            children.push(ui::text(format!(
                "-# The message goes on [on GitHub]({url})."
            )));
        }
    }
    if !parts.trailers.is_empty() {
        children.push(ui::text(ghtext::trailers(&parts.trailers)));
    }
    if show_stats && !commit.files.is_empty() {
        let (mut files, hidden) = ghtext::files_block(&commit.files, MAX_COMMIT_FILES);
        if hidden > 0 {
            files.push_str(&format!(
                "\n-# + {hidden} more file{}",
                plural(hidden as u64)
            ));
        }
        children.push(ui::separator());
        children.push(ui::text(files));
    }
    children.push(ui::row(vec![ui::link_button("View on GitHub", &url)]));
    Msg::card(color, children)
}

/// The GitHub account of a commit's author, or its git name with the
/// repository owner's picture.
fn commit_author(repo: &str, commit: &Commit) -> Actor {
    commit.author.clone().unwrap_or_else(|| {
        let mut actor = owner(repo);
        if let Some(name) = commit.commit.author.as_ref().and_then(|s| s.name.clone()) {
            actor.login = name;
        }
        actor
    })
}

fn push_activity(repo: &str, branch: &str, before: &str, fresh: &[Commit]) -> Activity {
    let head = &fresh[0];
    let actor = commit_author(repo, head);
    let n = fresh.len();
    let repo_url = format!("https://github.com/{repo}");
    let lines: Vec<String> = fresh
        .iter()
        .take(5)
        .map(|commit| {
            format!(
                "[`{}`]({repo_url}/commit/{}) {}",
                short_sha(&commit.sha),
                commit.sha,
                first_line(&commit.commit.message)
            )
        })
        .collect();
    let mut details = lines.join("\n");
    if n > lines.len() {
        details.push_str(&format!("\n-# + {} more", n - lines.len()));
    }
    Activity {
        kind: "push",
        repo: repo.to_owned(),
        title: format!(
            "{} pushed **{n}** commit{} to `{branch}`",
            actor_link(&actor),
            if n > 1 { "s" } else { "" }
        ),
        actor,
        details: Some(details),
        url: format!(
            "{repo_url}/compare/{}...{}",
            &before[..before.len().min(12)],
            &head.sha[..head.sha.len().min(12)]
        ),
        color: PUSH,
        stats: None,
        thread: None,
    }
}

/// Lines and files of one commit.
fn commit_stats(changes: &CommitChanges) -> Diffstat {
    let mut stat = Diffstat::of_files(&changes.files);
    if let Some(lines) = changes.stats {
        stat.additions = lines.additions;
        stat.deletions = lines.deletions;
    }
    stat
}

fn commit_view(repo: &str, commit: &Commit, changes: Option<CommitChanges>) -> CommitView {
    CommitView {
        sha: commit.sha.clone(),
        message: commit.commit.message.clone(),
        author: commit_author(repo, commit),
        date: commit.commit.author.as_ref().and_then(|s| s.date.clone()),
        stats: changes.as_ref().map(commit_stats),
        files: changes.map(|c| c.files).unwrap_or_default(),
    }
}

/// The thread's name (Discord allows 100 characters): the newest commit's
/// first line, or for a merged pull request its number and title.
fn thread_name(head: &Commit) -> String {
    let text = ghtext::commit_text(&head.commit.message);
    let pull_title = text.body.lines().next().unwrap_or("").trim();
    let name = match merged_pull(&text.title) {
        Some(number) if !pull_title.is_empty() => format!("#{number} {pull_title}"),
        _ if text.title.is_empty() => format!("Commit {}", short_sha(&head.sha)),
        _ => text.title,
    };
    name.chars().take(100).collect()
}

/// `Merge pull request #23 from owner/branch` -> 23.
fn merged_pull(title: &str) -> Option<u64> {
    let rest = title.strip_prefix("Merge pull request #")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    rest[digits..]
        .starts_with(" from ")
        .then(|| rest[..digits].parse().ok())
        .flatten()
}

/// Adds what the servers want to a push: its line counts (one commit: its
/// own; more: the comparison of the push) and the thread with each commit.
/// `linear`: `before` is an ancestor of the new commits (no rewritten
/// history).
async fn enrich_push(
    gh: &GitHub,
    repo: &str,
    activity: &mut Activity,
    before: &str,
    fresh: &[Commit],
    linear: bool,
    wants: Wants,
) {
    let shown = fresh.len().min(MAX_THREAD_COMMITS);
    // The messages come with the list of commits; their lines and files
    // cost a request each: only when wanted, fewer without a token.
    let detailed = if !wants.stats {
        0
    } else if wants.threads {
        shown.min(if gh.authenticated() {
            MAX_THREAD_COMMITS
        } else {
            MAX_DETAILED_WITHOUT_TOKEN
        })
    } else if fresh.len() == 1 {
        1
    } else {
        0
    };
    let mut changes: Vec<Option<CommitChanges>> = Vec::new();
    for commit in &fresh[..detailed] {
        changes.push(match gh.commit(repo, &commit.sha).await {
            Ok(found) => Some(found),
            Err(error) => {
                log_error(
                    &format!("commit {} of {repo}", short_sha(&commit.sha)),
                    &error,
                );
                None
            }
        });
    }
    if wants.stats {
        activity.stats = if fresh.len() == 1 {
            changes.first().cloned().flatten().map(|c| commit_stats(&c))
        } else if linear {
            match gh.compare(repo, before, &fresh[0].sha).await {
                Ok(comparison) => Some(Diffstat::of_files(&comparison.files)),
                Err(error) => {
                    log_error(&format!("changes of a push to {repo}"), &error);
                    None
                }
            }
        } else {
            None
        };
    }
    if wants.threads {
        let commits = fresh[..shown]
            .iter()
            .enumerate()
            .map(|(index, commit)| commit_view(repo, commit, changes.get(index).cloned().flatten()))
            .collect();
        activity.thread = Some(CommitThread {
            name: thread_name(&fresh[0]),
            commits,
            more: fresh.len() - shown,
            compare_url: activity.url.clone(),
        });
    }
}

/// New activity of a repository since the previous check, older first.
pub async fn poll(app: &App, repo: &str, wants: Wants) -> anyhow::Result<Vec<Activity>> {
    let gh = &app.github;
    let info = gh.repo(repo).await?;
    let mut out = Vec::new();

    // Commits on the default branch.
    let branch = if info.default_branch.is_empty() {
        "main".to_owned()
    } else {
        info.default_branch.clone()
    };
    if let Ok(commits) = gh.commits(repo, &branch).await
        && let Some(head) = commits.first()
    {
        let seen = app.watch.read(|s| s.commits.get(repo).cloned());
        if let Some(seen) = seen
            && seen != head.sha
        {
            // Rewritten history: only the last commit, never an avalanche.
            let found = commits.iter().position(|c| c.sha == seen);
            let fresh: Vec<Commit> = match found {
                Some(index) => commits[..index].to_vec(),
                None => vec![head.clone()],
            };
            let mut activity = push_activity(repo, &branch, &seen, &fresh);
            enrich_push(
                gh,
                repo,
                &mut activity,
                &seen,
                &fresh,
                found.is_some(),
                wants,
            )
            .await;
            out.push(activity);
        }
        let sha = head.sha.clone();
        app.watch.update(|s| s.commits.insert(repo.to_owned(), sha));
    }

    // Pull requests and issues.
    let pulls = gh.pulls(repo).await.unwrap_or_default();
    let issues = gh.issues(repo).await.unwrap_or_default();
    let known = app.watch.read(|s| s.tickets.get(repo).cloned());
    let first = known.is_none();
    let mut known = known.unwrap_or_default();
    for (prefix, list) in [("pr", &pulls), ("issue", &issues)] {
        for ticket in list.iter().rev() {
            let key = format!("{prefix}-{}", ticket.number);
            let now = ticket.status().to_owned();
            let before = known.insert(key, now.clone());
            if first {
                continue;
            }
            let action = match (before.as_deref(), now.as_str()) {
                (None, "open") => "opened",
                (Some("open") | None, "merged") => "merged",
                (Some("open"), "closed") => "closed",
                (Some("closed" | "merged"), "open") => "reopened",
                _ => continue,
            };
            out.push(ticket_activity(app, repo, prefix, ticket, action, wants).await);
        }
    }
    if known.len() > 300 {
        let mut keys: Vec<(u64, String)> = known
            .keys()
            .map(|k| {
                let n = k
                    .rsplit('-')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
                (n, k.clone())
            })
            .collect();
        keys.sort();
        let drop = known.len() - 300;
        for (_, key) in keys.iter().take(drop) {
            known.remove(key);
        }
    }
    app.watch
        .update(|s| s.tickets.insert(repo.to_owned(), known));

    // Forks.
    if let Ok(forks) = gh.forks(repo).await
        && let Some(max) = forks.iter().map(|f| f.id).max()
    {
        let seen = app.watch.read(|s| s.forks.get(repo).copied());
        if let Some(seen) = seen {
            let mut fresh: Vec<_> = forks.iter().filter(|f| f.id > seen).collect();
            fresh.sort_by_key(|f| f.id);
            for fork in fresh {
                out.push(Activity {
                    kind: "fork",
                    repo: repo.to_owned(),
                    title: format!(
                        "{} forked it to [`{1}`](https://github.com/{1})",
                        actor_link(&fork.owner),
                        fork.full_name
                    ),
                    actor: fork.owner.clone(),
                    details: None,
                    url: format!("https://github.com/{}", fork.full_name),
                    color: GIT,
                    stats: None,
                    thread: None,
                });
            }
        }
        app.watch
            .update(|s| s.forks.insert(repo.to_owned(), max.max(seen.unwrap_or(0))));
    }

    // Tags and branches.
    if let (Ok(tags), Ok(branches)) = (gh.tags(repo).await, gh.branches(repo).await) {
        let current: Vec<String> = tags
            .iter()
            .map(|t| format!("tag:{}", t.name))
            .chain(branches.iter().map(|b| format!("branch:{}", b.name)))
            .collect();
        let seen = app.watch.read(|s| s.refs.get(repo).cloned());
        if let Some(seen) = seen {
            for created in current.iter().filter(|r| !seen.contains(r)) {
                let (kind, name) = created.split_once(':').unwrap_or(("tag", created));
                let actor = owner(repo);
                out.push(Activity {
                    kind: "tag",
                    repo: repo.to_owned(),
                    title: format!(
                        "{} created {} `{}`",
                        actor_link(&actor),
                        if kind == "branch" { "branch" } else { "tag" },
                        name.replace('`', "")
                    ),
                    actor,
                    details: None,
                    url: format!("https://github.com/{repo}/tree/{name}"),
                    color: GIT,
                    stats: None,
                    thread: None,
                });
            }
        }
        app.watch
            .update(|s| s.refs.insert(repo.to_owned(), current));
    }

    // Stars: five cards at most at once.
    let count = info.stargazers_count;
    let seen = app.watch.read(|s| s.stars.get(repo).copied());
    if let Some(seen) = seen
        && count > seen
    {
        for n in (count - (count - seen).min(5) + 1)..=count {
            if let Ok(Some(star)) = gh.stargazer(repo, n).await {
                out.push(Activity {
                    kind: "star",
                    repo: repo.to_owned(),
                    title: format!("{} starred the repository", actor_link(&star.user)),
                    actor: star.user,
                    details: None,
                    url: format!("https://github.com/{repo}"),
                    color: STAR,
                    stats: None,
                    thread: None,
                });
            }
        }
    }
    app.watch.update(|s| s.stars.insert(repo.to_owned(), count));
    Ok(out)
}

/// A pull request or an issue; for a merge or a close, who did it; for a
/// pull request, its lines, files and commits.
async fn ticket_activity(
    app: &App,
    repo: &str,
    prefix: &str,
    ticket: &Ticket,
    action: &str,
    wants: Wants,
) -> Activity {
    let mut actor = ticket.user.clone().unwrap_or_else(|| owner(repo));
    let ended = matches!(action, "merged" | "closed");
    let detail = if prefix == "pr" && (ended || wants.stats) {
        app.github.pull(repo, ticket.number).await.ok()
    } else if prefix != "pr" && ended {
        app.github.issue(repo, ticket.number).await.ok()
    } else {
        None
    };
    if ended
        && let Some(who) = detail
            .as_ref()
            .and_then(|d| d.merged_by.clone().or_else(|| d.closed_by.clone()))
    {
        actor = who;
    }
    let stats = detail.as_ref().filter(|_| prefix == "pr").and_then(|d| {
        Some(Diffstat {
            additions: d.additions?,
            deletions: d.deletions?,
            files: d.changed_files.unwrap_or(0),
            commits: d.commits,
        })
    });
    let what = if prefix == "pr" { "" } else { " issue" };
    let color = match action {
        "merged" => MERGED,
        "closed" if prefix == "pr" => ui::RED,
        "closed" => MERGED,
        _ => ui::GREEN,
    };
    Activity {
        kind: if prefix == "pr" {
            "pull_request"
        } else {
            "issues"
        },
        repo: repo.to_owned(),
        title: format!(
            "{} {action}{what} **#{}**",
            actor_link(&actor),
            ticket.number
        ),
        actor,
        details: Some(format!(
            "> {}",
            ui::truncate(&ui::escape(&ticket.title), 120)
        )),
        url: ticket.html_url.clone(),
        color,
        stats,
        thread: None,
    }
}

/// Posts an activity for a server following it: its card, then the thread
/// with the commits when the server wants one. `Ok(Some(error))`: the card
/// was posted but the thread could not be opened.
pub async fn post(
    app: &App,
    guild: &str,
    feed: &GitHubFeed,
    activity: &Activity,
    test: bool,
) -> Result<Option<ApiError>, ApiError> {
    let Some(channel) = feed.channel.as_deref() else {
        return Ok(None);
    };
    let color = dc_core::guild::color_value(&feed.color);
    let mut msg = card(activity, feed.stats);
    if let Some(color) = color {
        msg = msg.recolor(color);
    }
    if feed.hide_bar {
        msg = msg.without_bar();
    }
    if test {
        msg = msg.push(ui::text("-# Test sent from the dashboard."));
    }
    let sent = app.api.send_message(channel, &msg).await?;
    let thread = activity.thread.as_ref().filter(|_| feed.threads);
    let (Some(thread), Some(message)) = (thread, sent["id"].as_str()) else {
        return Ok(None);
    };
    let place = Place {
        guild,
        channel,
        message,
    };
    Ok(open_thread(app, &place, &activity.repo, thread, feed)
        .await
        .err())
}

/// Where a card was posted.
struct Place<'a> {
    guild: &'a str,
    channel: &'a str,
    message: &'a str,
}

/// Opens the thread under a posted card and fills it with the commits, in
/// the server's colors.
async fn open_thread(
    app: &App,
    place: &Place<'_>,
    repo: &str,
    thread: &CommitThread,
    feed: &GitHubFeed,
) -> Result<(), ApiError> {
    let path = format!(
        "/channels/{}/messages/{}/threads",
        place.channel, place.message
    );
    let body = serde_json::json!({ "name": thread.name, "auto_archive_duration": 1440 });
    let created = app.api.post(&path, &body).await?;
    let thread_id = created["id"].as_str().unwrap_or(place.message).to_owned();
    app.api.note_channel(&thread_id, place.guild);
    let color = dc_core::guild::color_value(&feed.color).unwrap_or(PUSH);
    for mut msg in thread_messages(repo, thread, feed.stats, color) {
        if feed.hide_bar {
            msg = msg.without_bar();
        }
        app.api.send_message(&thread_id, &msg).await?;
    }
    Ok(())
}

async fn check_activity(app: &App) {
    let servers = servers(app);
    let follows = |feed: &GitHubFeed, repo: &str| {
        feed.enabled && feed.channel.is_some() && feed.repos.iter().any(|r| r == repo)
    };
    let repos: BTreeSet<String> = servers
        .iter()
        .filter(|(_, c)| c.github.enabled && c.github.channel.is_some())
        .flat_map(|(_, c)| c.github.repos.iter().cloned())
        .collect();
    for repo in repos {
        let followers: Vec<(&str, &GitHubFeed)> = servers
            .iter()
            .filter(|(_, c)| follows(&c.github, &repo))
            .map(|(guild, c)| (guild.as_str(), &c.github))
            .collect();
        let wants = Wants {
            stats: followers.iter().any(|(_, feed)| feed.stats),
            threads: followers
                .iter()
                .any(|(_, feed)| feed.threads && feed.events.iter().any(|e| e == "push")),
        };
        let activities = match poll(app, &repo, wants).await {
            Ok(activities) => activities,
            Err(error) => {
                log_error(&format!("GitHub activity of {repo}"), &error);
                continue;
            }
        };
        for activity in &activities {
            for (guild, feed) in &followers {
                if !feed.events.iter().any(|event| event == activity.kind) {
                    continue;
                }
                match post(app, guild, feed, activity, false).await {
                    Ok(None) => {}
                    Ok(Some(error)) => {
                        tracing::warn!(guild, %error, "opening the commit thread failed")
                    }
                    Err(error) => tracing::warn!(guild, %error, "posting GitHub activity failed"),
                }
            }
        }
    }
}

pub async fn watch_activity(app: Arc<App>) {
    loop {
        tokio::time::sleep(pace(&app, ACTIVITY_EVERY, 900)).await;
        check_activity(&app).await;
    }
}

/// A sample for the dashboard's test: the latest commit of the first
/// repository, with its line counts and its thread when they are on.
pub async fn sample(app: &App, repo: &str, wants: Wants) -> Result<Activity, String> {
    let info = app.github.repo(repo).await.map_err(|e| e.to_string())?;
    let branch = if info.default_branch.is_empty() {
        "main".to_owned()
    } else {
        info.default_branch
    };
    let commits = app
        .github
        .commits(repo, &branch)
        .await
        .map_err(|e| e.to_string())?;
    let head = commits.first().ok_or("This repository has no commits.")?;
    let before = commits.get(1).map_or(head.sha.as_str(), |c| c.sha.as_str());
    let fresh = std::slice::from_ref(head);
    let mut activity = push_activity(repo, &branch, before, fresh);
    enrich_push(&app.github, repo, &mut activity, before, fresh, true, wants).await;
    Ok(activity)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "Misty-MC/Misty";

    fn asset(name: &str, size: u64) -> Asset {
        Asset {
            name: name.into(),
            size,
            download_count: 0,
            browser_download_url: format!(
                "https://github.com/Misty-MC/Misty/releases/download/0.3.4/{name}"
            ),
        }
    }

    fn release(id: u64, tag: &str, prerelease: bool) -> Release {
        Release {
            id,
            tag_name: tag.into(),
            name: Some(format!("{tag} – Winter update")),
            body: Some(
                "## What's Changed\n* Faster start by @octocat in https://github.com/Misty-MC/Misty/pull/15\n\n\
                 **Full Changelog**: https://github.com/Misty-MC/Misty/compare/0.3.3...0.3.4"
                    .into(),
            ),
            html_url: format!("https://github.com/Misty-MC/Misty/releases/tag/{tag}"),
            published_at: Some("2026-11-08T10:00:00Z".into()),
            prerelease,
            draft: false,
            assets: vec![
                asset("Misty-Setup-0.3.4.exe", 9_437_184),
                asset("Misty-Setup-0.3.4.exe.blockmap", 9_000),
                asset("latest.yml", 300),
            ],
            author: Some(Actor {
                login: "EnderMythex".into(),
                avatar_url: String::new(),
            }),
        }
    }

    fn extras() -> ReleaseExtras {
        ReleaseExtras {
            previous: Some("0.3.3".into()),
            first: false,
            changes: Some(Diffstat {
                additions: 1204,
                deletions: 310,
                files: 18,
                commits: Some(12),
            }),
            logo: None,
        }
    }

    /// (label, address) of the buttons of the card.
    fn buttons(msg: &Msg) -> Vec<(String, String)> {
        let payload = msg.payload();
        let card = payload["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == 17)
            .unwrap()
            .clone();
        let row = card["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == 1)
            .unwrap()
            .clone();
        row["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["label"].as_str().unwrap().to_owned(),
                    b["url"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn release_cards() {
        let settings = Releases {
            role: Some("42".into()),
            download_url: "https://misty-launcher.online/download/setup".into(),
            ..Releases::default()
        };
        let msg = release_card(
            &settings,
            REPO,
            &release(2, "0.3.4", false),
            &extras(),
            true,
        );
        let text = msg.payload().to_string();
        // The mention comes before the card, like on the Misty bot.
        assert_eq!(msg.payload()["components"][0]["type"], 10);
        assert_eq!(msg.payload()["components"][1]["accent_color"], RELEASE_BLUE);
        assert_eq!(msg.payload()["allowed_mentions"]["roles"][0], "42");
        assert!(text.contains("<@&42>") && text.contains("### What's Changed"));
        assert!(text.contains("[#15](https://github.com/Misty-MC/Misty/pull/15)"));
        assert!(!text.contains("Full Changelog"));
        // Only the file people download, with its system and a direct link.
        assert!(text.contains(
            "🪟 [Misty-Setup-0.3.4.exe](https://github.com/Misty-MC/Misty/releases/download/0.3.4/Misty-Setup-0.3.4.exe) · 9.0\u{a0}MB"
        ));
        assert!(!text.contains("blockmap") && !text.contains("latest.yml"));
        assert_eq!(
            buttons(&msg),
            vec![
                (
                    "Download".to_owned(),
                    "https://misty-launcher.online/download/setup".to_owned()
                ),
                (
                    "Release notes".to_owned(),
                    "https://github.com/Misty-MC/Misty/releases/tag/0.3.4".to_owned()
                ),
                (
                    "Changelog".to_owned(),
                    "https://github.com/Misty-MC/Misty/compare/0.3.3...0.3.4".to_owned()
                ),
            ]
        );
        // The banner: version, title, day, author and changes.
        let look = msg.fingerprint();
        assert!(look.contains("Winter update · Nov 8, 2026 · by EnderMythex"));
        assert!(look.contains("12 commits since 0.3.3") && look.contains("+1,204"));
        assert!(look.contains("18 files changed"));

        let quiet = release_card(
            &settings,
            REPO,
            &release(2, "0.3.4", true),
            &extras(),
            false,
        );
        assert!(!quiet.payload().to_string().contains("<@&42>"));
        assert_eq!(quiet.payload()["components"][0]["accent_color"], ui::AMBER);

        // No address set: "Download" is the only file; the changelog comes
        // from the previous version when the notes have none.
        let mut plain = release(2, "0.3.4", false);
        plain.body = None;
        let msg = release_card(&Releases::default(), REPO, &plain, &extras(), false);
        let links = buttons(&msg);
        assert!(
            links[0]
                .1
                .ends_with("/download/0.3.4/Misty-Setup-0.3.4.exe")
        );
        assert_eq!(
            links[2].1,
            "https://github.com/Misty-MC/Misty/compare/0.3.3...0.3.4"
        );
        // Two files: no "Download", the list has the links.
        plain.assets.push(asset("Misty-0.3.4.AppImage", 10_485_760));
        let msg = release_card(
            &Releases::default(),
            REPO,
            &plain,
            &ReleaseExtras::default(),
            false,
        );
        assert_eq!(buttons(&msg)[0].0, "Release notes");
        assert!(msg.payload().to_string().contains("🐧"));
    }

    #[test]
    fn release_details() {
        let list = vec![
            release(4, "0.4.0-beta", true),
            release(3, "0.3.4", false),
            release(2, "0.3.4-rc1", true),
            release(1, "0.3.3", false),
        ];
        assert_eq!(previous_release(&list, &list[1]).unwrap().tag_name, "0.3.3");
        assert_eq!(previous_release(&list, &list[0]).unwrap().tag_name, "0.3.4");
        assert!(previous_release(&list, &list[3]).is_none());
        let mut named = release(1, "1.4.1", false);
        assert_eq!(
            release_title(&named, "Misty").as_deref(),
            Some("Winter update")
        );
        named.name = Some("Misty v1.4.1".into());
        assert_eq!(release_title(&named, "Misty"), None);
        named.name = Some("1.4.1".into());
        assert_eq!(release_title(&named, "Misty"), None);
        named.name = Some("Version 1.4.1".into());
        assert_eq!(release_title(&named, "Misty"), None);
        named.tag_name = "v2.0.0".into();
        named.name = Some("2.0.0 (Big one)".into());
        assert_eq!(release_title(&named, "Misty").as_deref(), Some("Big one"));
        assert_eq!(release_day(Some("2026-11-08T10:00:00Z")), "Nov 8, 2026");
        assert_eq!(
            logo_address("https://avatars.githubusercontent.com/u/102812268?v=4").as_deref(),
            Some("https://avatars.githubusercontent.com/u/102812268?v=4&s=240")
        );
        assert!(logo_address("https://evil.example/u/1").is_none());
        assert!(logo_address("https://avatars.githubusercontent.com@evil.example/").is_none());
        let first = ReleaseExtras {
            first: true,
            ..ReleaseExtras::default()
        };
        assert_eq!(
            release_chips(&named, &first),
            vec![Chip::Accent("First release".into())]
        );
        let download = download_card(&Releases::default(), REPO, Some(&list[1]));
        assert!(download.payload().to_string().contains("**Downloads** 0"));
        assert!(
            download_card(&Releases::default(), REPO, None)
                .payload()
                .to_string()
                .contains("cannot be reached")
        );
    }

    fn commit(sha: &str, message: &str) -> Commit {
        Commit {
            sha: sha.into(),
            commit: github::CommitDetail {
                message: message.into(),
                author: Some(github::GitSignature {
                    name: Some("Jane Doe".into()),
                    date: Some("2026-12-27T10:00:00Z".into()),
                }),
            },
            author: None,
        }
    }

    #[test]
    fn push_cards_list_commits_and_lines() {
        let fresh = vec![
            commit("2222222bbbb", "Second `code`\n\ndetail"),
            commit("1111111aaaa", "First"),
        ];
        let mut activity = push_activity(REPO, "main", "0000000", &fresh);
        activity.stats = Some(Diffstat {
            additions: 14,
            deletions: 5,
            files: 3,
            commits: None,
        });
        let text = card(&activity, false).payload().to_string();
        assert!(text.contains("**2** commits") && text.contains("2222222"));
        assert!(!text.contains("detail") && !text.contains("`code`"));
        assert!(!text.contains("+14"));
        // A git name without account is not a link.
        assert!(text.contains("**Jane Doe** pushed"));
        assert_eq!(activity.actor.avatar_url, "https://github.com/Misty-MC.png");
        let with_stats = card(&activity, true).payload().to_string();
        assert!(with_stats.contains("🟩🟩🟩🟩🟥 **+14** **−5** · 3 files changed"));
    }

    #[test]
    fn commit_threads() {
        let fresh = [commit(
            "4fd7d0d1234",
            "Merge pull request #15 from Misty-MC/release\n\nBump version\n\nCo-authored-by: Octo Cat <octo@example.com>",
        )];
        let changes = CommitChanges {
            stats: Some(github::LineStats {
                additions: 14,
                deletions: 5,
            }),
            files: vec![FileChange {
                filename: "src/main.rs".into(),
                status: "modified".into(),
                additions: 14,
                deletions: 5,
            }],
        };
        let thread = CommitThread {
            name: thread_name(&fresh[0]),
            commits: vec![commit_view(REPO, &fresh[0], Some(changes))],
            more: 12,
            compare_url: "https://github.com/Misty-MC/Misty/compare/a...b".into(),
        };
        // A merge is named after the pull request.
        assert_eq!(thread.name, "#15 Bump version");
        assert_eq!(merged_pull("Merge pull request #7 from a/b"), Some(7));
        assert_eq!(merged_pull("Merge branch 'main'"), None);
        let plain = commit("abcdef1234", "Fix the update check\n\nIt was late.");
        assert_eq!(thread_name(&plain), "Fix the update check");
        let messages = thread_messages(REPO, &thread, true, PUSH);
        assert_eq!(messages.len(), 2);
        let first = messages[0].payload().to_string();
        assert!(first.contains(
            "### Merge pull request [#15](https://github.com/Misty-MC/Misty/issues/15) from Misty-MC/release"
        ));
        assert!(first.contains(
            "[`4fd7d0d`](https://github.com/Misty-MC/Misty/commit/4fd7d0d1234) · **Jane Doe** · <t:"
        ));
        assert!(first.contains("Bump version"));
        assert!(first.contains("-# Co-authored by **Octo Cat**"));
        assert!(!first.contains("octo@example.com"));
        assert!(first.contains("**+14** **−5** · 1 file changed"));
        assert!(first.contains("```diff\\n~ src/main.rs  +14 -5\\n```"));
        assert!(
            messages[1]
                .payload()
                .to_string()
                .contains("+ 12 more commits")
        );
        // Without line counts: the message only.
        let quiet = thread_messages(REPO, &thread, false, PUSH)[0]
            .payload()
            .to_string();
        assert!(!quiet.contains("```diff") && !quiet.contains("+14"));
        assert!(quiet.contains("Bump version"));
    }
}
