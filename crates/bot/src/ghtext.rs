//! GitHub text made for Discord: release notes (headings Discord can show,
//! short links to pull requests, issues, commits and people, the "Full
//! Changelog" line taken out), commit messages split into title, body and
//! trailers, line counts and the list of changed files.

use std::fmt::Write;

use crate::{github::FileChange, ui};

/// Zero-width space: breaks Discord's mention syntax (`<@123>`) in text
/// copied from GitHub, without changing what it shows.
const ZWSP: char = '\u{200b}';

// ------------------------------------------------------------ release notes

/// Release notes ready for Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    pub text: String,
    /// The notes were too long: the end is only on GitHub.
    pub cut: bool,
    /// Address of the "Full Changelog" line, taken out of the text.
    pub changelog: Option<String>,
}

/// GitHub release notes (Markdown, sometimes HTML) for Discord, at most
/// `max` characters: headings Discord shows, lists with `-`, links for
/// `#12`, `@name` and GitHub addresses, no HTML comments or tags.
pub fn release_notes(body: &str, repo: &str, max: usize) -> Notes {
    let body = strip_comments(&body.replace("\r\n", "\n"));
    let mut lines = Lines::default();
    let mut changelog = None;
    for raw in body.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if lines.in_code() || fence_mark(trimmed).is_some() {
            lines.code(line);
            continue;
        }
        if let Some(url) = changelog_link(trimmed) {
            changelog = Some(url);
            continue;
        }
        for part in html_to_markdown(line).split('\n') {
            if let Some(converted) = markdown_line(part, repo) {
                lines.push(converted);
            }
        }
    }
    let (text, cut) = cut_lines(&lines.finish(), max);
    Notes {
        text,
        cut,
        changelog,
    }
}

/// Lines being built: one blank line at most between blocks, code blocks
/// copied as they are (Discord only knows the ``` fence).
#[derive(Default)]
struct Lines {
    list: Vec<String>,
    fence: Option<&'static str>,
}

impl Lines {
    fn in_code(&self) -> bool {
        self.fence.is_some()
    }

    /// A line of a code block, its opening or its closing fence.
    fn code(&mut self, line: &str) {
        let trimmed = line.trim_start();
        match self.fence {
            Some(mark) if trimmed.starts_with(mark) => {
                self.fence = None;
                self.list.push(line.replacen(mark, "```", 1));
            }
            Some(_) => self.list.push(line.to_owned()),
            None => {
                let mark = fence_mark(trimmed).unwrap_or("```");
                self.fence = Some(mark);
                self.list.push(line.replacen(mark, "```", 1));
            }
        }
    }

    fn push(&mut self, line: String) {
        let blank = line.trim().is_empty();
        let last_blank = self.list.last().is_none_or(|l| l.trim().is_empty());
        if !(blank && last_blank) {
            self.list.push(if blank { String::new() } else { line });
        }
    }

    fn finish(mut self) -> Vec<String> {
        if self.fence.is_some() {
            self.list.push("```".into());
        }
        while self.list.last().is_some_and(|l| l.is_empty()) {
            self.list.pop();
        }
        self.list
    }
}

fn fence_mark(trimmed: &str) -> Option<&'static str> {
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

/// `**Full Changelog**: https://github.com/o/r/compare/a...b` -> its address.
fn changelog_link(trimmed: &str) -> Option<String> {
    let lower = trimmed.to_lowercase();
    let unstarred = lower.trim_start_matches('*');
    if !unstarred.starts_with("full changelog") {
        return None;
    }
    let start = trimmed.find("https://github.com/")?;
    let url: String = trimmed[start..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, ')' | ']' | '*'))
        .collect();
    Some(url)
}

/// Without `<!-- comments -->` (templates often leave some).
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find("-->") {
            Some(end) => &rest[start + end + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// The few HTML tags release notes use, as Markdown: line breaks, bold,
/// italics, code, headings; layout tags and pictures are dropped. Anything
/// else in `<...>` (an address, a mention) stays.
fn html_to_markdown(line: &str) -> String {
    if !line.contains('<') {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find('>') else {
            out.push_str(tail);
            return out;
        };
        match html_tag(&tail[1..end]) {
            Some(replacement) => out.push_str(replacement),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn html_tag(inside: &str) -> Option<&'static str> {
    let inside = inside.trim().trim_end_matches('/').trim_end();
    let closing = inside.starts_with('/');
    let inside = inside.trim_start_matches('/');
    let name_len = inside
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(inside.len());
    let (name, after) = inside.split_at(name_len);
    if !(after.is_empty() || after.starts_with(char::is_whitespace)) {
        return None;
    }
    Some(match name.to_ascii_lowercase().as_str() {
        "br" => "\n",
        "b" | "strong" | "summary" => "**",
        "i" | "em" => "*",
        "code" | "kbd" => "`",
        "h1" | "h2" if !closing => "## ",
        "h3" | "h4" | "h5" | "h6" if !closing => "### ",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "details" | "p" | "div" | "span" | "img"
        | "picture" | "source" | "video" | "sub" | "sup" | "center" | "hr" | "a" | "u" | "ins"
        | "ul" | "ol" | "li" | "table" | "thead" | "tbody" | "tr" | "td" | "th" => "",
        _ => return None,
    })
}

/// One line of notes for Discord; `None` drops it.
fn markdown_line(line: &str, repo: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    let trimmed = trimmed.trim_end();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    // What is left of a tag on its own line (`<summary>` alone).
    if matches!(trimmed, "**" | "*" | "`" | "__") {
        return None;
    }
    // Discord draws no horizontal rule.
    if is_rule(trimmed) {
        return Some(String::new());
    }
    if let Some((level, text)) = heading(trimmed) {
        let text = linkify(text, repo);
        return Some(if level <= 2 {
            format!("### {text}")
        } else {
            format!("**{text}**")
        });
    }
    let (marker, rest) = match trimmed.get(..2) {
        Some("* " | "+ " | "- ") => ("- ", &trimmed[2..]),
        _ => ("", trimmed),
    };
    let rest = if marker.is_empty() {
        rest.to_owned()
    } else {
        checkbox(rest)
    };
    Some(format!("{indent}{marker}{}", linkify(&rest, repo)))
}

fn is_rule(trimmed: &str) -> bool {
    let compact: String = trimmed.chars().filter(|c| *c != ' ').collect();
    compact.len() >= 3
        && ['-', '*', '_']
            .iter()
            .any(|mark| compact.chars().all(|c| c == *mark))
}

/// `## Title ##` -> (2, "Title").
fn heading(trimmed: &str) -> Option<(usize, &str)> {
    let level = trimmed.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &trimmed[level..];
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim_end();
    (!text.is_empty()).then_some((level, text))
}

/// `[ ] task` -> `☐ task`, `[x] task` -> `☑ task`.
fn checkbox(item: &str) -> String {
    if let Some(rest) = item.strip_prefix("[ ] ") {
        format!("☐ {rest}")
    } else if let Some(rest) = item
        .strip_prefix("[x] ")
        .or_else(|| item.strip_prefix("[X] "))
    {
        format!("☑ {rest}")
    } else {
        item.to_owned()
    }
}

/// Keeps whole lines up to `max` characters, closes a code block left open
/// and does not end on a heading. `true` when something was left out.
fn cut_lines(lines: &[String], max: usize) -> (String, bool) {
    let total: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    if total <= max + 1 {
        return (lines.join("\n"), false);
    }
    let budget = max.saturating_sub(4);
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0;
    let mut fence = false;
    for line in lines {
        let len = line.chars().count() + 1;
        if used + len > budget {
            if kept.is_empty() {
                kept.push(ui::truncate(line, budget));
            }
            break;
        }
        used += len;
        if fence_mark(line.trim_start()).is_some() {
            fence = !fence;
        }
        kept.push(line.clone());
    }
    if fence {
        kept.push("```".into());
    } else {
        while kept
            .last()
            .is_some_and(|l| l.is_empty() || l.starts_with("### ") || is_bold_line(l))
            && kept.len() > 1
        {
            kept.pop();
        }
    }
    (kept.join("\n"), true)
}

fn is_bold_line(line: &str) -> bool {
    line.len() > 4 && line.starts_with("**") && line.ends_with("**")
}

// ------------------------------------------------------------------- links

/// Short links for what GitHub links by itself: `#12`, `@name`, and the
/// addresses of pull requests, issues, commits, comparisons and releases.
/// Code and existing links are left alone; Discord mentions (`<@123>`) are
/// shown as text.
pub fn linkify(text: &str, repo: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let boundary = i == 0
            || chars[i - 1].is_whitespace()
            || matches!(chars[i - 1], '(' | ',' | ';' | '*' | '_' | '~' | '"' | '\'');
        match c {
            '`' => {
                let run = chars[i..].iter().take_while(|c| **c == '`').count();
                let end = find_run(&chars, i + run, run).map_or(i + run, |end| end + run);
                out.extend(&chars[i..end]);
                i = end;
                continue;
            }
            '[' | '!' => {
                if let Some((text, url, end)) = parse_link(&chars, i) {
                    if c == '!' {
                        let alt = if text.trim().is_empty() {
                            "Image"
                        } else {
                            text.trim()
                        };
                        let _ = write!(out, "[{alt}]({url})");
                    } else {
                        out.extend(&chars[i..end]);
                    }
                    i = end;
                    continue;
                }
            }
            '<' => {
                if matches!(chars.get(i + 1), Some('@' | '#')) {
                    out.push('<');
                    out.push(ZWSP);
                    i += 1;
                    continue;
                }
                if starts_with(&chars, i + 1, "http")
                    && let Some(close) = chars[i..].iter().position(|c| *c == '>')
                {
                    out.extend(&chars[i..=i + close]);
                    i += close + 1;
                    continue;
                }
            }
            'h' if boundary
                && (starts_with(&chars, i, "https://") || starts_with(&chars, i, "http://")) =>
            {
                let end = chars[i..]
                    .iter()
                    .position(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
                    .map_or(chars.len(), |p| i + p);
                let mut url: String = chars[i..end].iter().collect();
                let mut tail = String::new();
                while let Some(last) = url.chars().last() {
                    let unbalanced =
                        last == ')' && url.matches('(').count() < url.matches(')').count();
                    if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' | '\'')
                        || unbalanced
                    {
                        tail.insert(0, last);
                        url.pop();
                    } else {
                        break;
                    }
                }
                out.push_str(&github_link(&url, repo).unwrap_or(url));
                out.push_str(&tail);
                i = end;
                continue;
            }
            '@' if boundary => {
                let name: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric() || **c == '-')
                    .take(40)
                    .collect();
                let next = chars.get(i + 1 + name.len()).copied();
                let after_next = chars.get(i + 2 + name.len()).copied();
                let valid = (1..=39).contains(&name.len())
                    && !name.starts_with('-')
                    && !name.ends_with('-')
                    && !matches!(next, Some('/' | '[' | '@' | '_'))
                    && !(next == Some('.')
                        && after_next.is_some_and(|c| c.is_ascii_alphanumeric()))
                    && !matches!(name.to_ascii_lowercase().as_str(), "everyone" | "here");
                if valid {
                    let _ = write!(out, "[@{name}](https://github.com/{name})");
                    i += 1 + name.len();
                    continue;
                }
            }
            '#' if boundary && !repo.is_empty() => {
                let digits: String = chars[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .take(9)
                    .collect();
                let next = chars.get(i + 1 + digits.len());
                if (1..=8).contains(&digits.len())
                    && !digits.starts_with('0')
                    && !next.is_some_and(|c| c.is_alphanumeric() || *c == '_')
                {
                    let _ = write!(
                        out,
                        "[#{digits}](https://github.com/{repo}/issues/{digits})"
                    );
                    i += 1 + digits.len();
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    out
}

fn starts_with(chars: &[char], at: usize, prefix: &str) -> bool {
    (at..)
        .zip(prefix.chars())
        .all(|(index, expected)| chars.get(index) == Some(&expected))
}

/// Start of the next run of exactly `run` backticks from `from`.
fn find_run(chars: &[char], from: usize, run: usize) -> Option<usize> {
    let mut index = from;
    while index < chars.len() {
        if chars[index] == '`' {
            let len = chars[index..].iter().take_while(|c| **c == '`').count();
            if len == run {
                return Some(index);
            }
            index += len;
        } else {
            index += 1;
        }
    }
    None
}

/// `[text](url)` or `![alt](url)` at `i`: (text, url, index after it).
fn parse_link(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let open = if chars[i] == '!' { i + 1 } else { i };
    if chars.get(open) != Some(&'[') {
        return None;
    }
    let mut depth = 0;
    let mut close = open;
    loop {
        match chars.get(close)? {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        close += 1;
    }
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = (close + 2..chars.len()).find(|&k| chars[k] == ')')?;
    let text: String = chars[open + 1..close].iter().collect();
    let url: String = chars[close + 2..end]
        .iter()
        .take_while(|c| !c.is_whitespace())
        .collect();
    Some((text, url, end + 1))
}

/// `https://github.com/owner/name/pull/12` -> `[#12](…)`, with the
/// repository's name when it is another one; `None` for other addresses.
fn github_link(url: &str, repo: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    if url.contains(['(', ')', '[', ']']) {
        return None;
    }
    let mut parts = rest.split('/');
    let (owner, name, kind, id) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let id = id.split(['#', '?']).next().unwrap_or(id);
    let full = format!("{owner}/{name}");
    let other = if full.eq_ignore_ascii_case(repo) {
        ""
    } else {
        full.as_str()
    };
    let text = match kind {
        "pull" | "issues" if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{other}#{id}")
        }
        "commit" if id.len() >= 7 && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
            let at = if other.is_empty() { "" } else { "@" };
            format!("`{other}{at}{}`", &id[..7])
        }
        "compare" if !id.is_empty() => id.to_owned(),
        "releases" if id == "tag" => parts.next().filter(|tag| !tag.is_empty())?.to_owned(),
        _ => return None,
    };
    Some(format!("[{text}]({url})"))
}

// ----------------------------------------------------------------- commits

/// A commit message: its first line, the rest, and the trailers of its
/// last paragraph (`Co-authored-by: …`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommitText {
    pub title: String,
    pub body: String,
    pub trailers: Vec<(String, String)>,
}

pub fn commit_text(message: &str) -> CommitText {
    let message = message.replace("\r\n", "\n");
    let (title, rest) = message.split_once('\n').unwrap_or((&message, ""));
    let rest = rest.trim_matches('\n').trim_end();
    let paragraphs: Vec<&str> = rest.split("\n\n").collect();
    let last = paragraphs.last().copied().unwrap_or("");
    let trailers: Vec<(String, String)> = last.lines().filter_map(trailer).collect();
    let all_trailers = !last.trim().is_empty() && trailers.len() == last.lines().count();
    let body = if all_trailers {
        paragraphs[..paragraphs.len() - 1].join("\n\n")
    } else {
        rest.to_owned()
    };
    CommitText {
        title: title.trim().to_owned(),
        body: body.trim_matches('\n').to_owned(),
        trailers: if all_trailers { trailers } else { Vec::new() },
    }
}

/// `Signed-off-by: Name <mail>` -> ("Signed-off-by", "Name <mail>").
fn trailer(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once(':')?;
    let value = value.trim();
    let valid = !key.is_empty()
        && key.len() <= 40
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !value.is_empty()
        // `https://…` alone is an address, not a trailer.
        && !value.starts_with("//");
    valid.then(|| (key.to_owned(), value.to_owned()))
}

/// A commit's first line for Discord, linked like on GitHub.
pub fn commit_title(title: &str, repo: &str) -> String {
    linkify(&defuse_inline(&ui::truncate(title.trim(), 200)), repo)
}

/// A commit's body for Discord, at most `max` characters: its Markdown
/// (lists, code) kept, links written by the author shown as plain
/// addresses, no mentions or headings; `#12`, `@name` and GitHub
/// addresses linked like on GitHub. `true` when it was cut.
pub fn commit_body(body: &str, repo: &str, max: usize) -> (String, bool) {
    let mut lines = Lines::default();
    // The line being rebuilt: git wraps messages at 72 characters, which
    // would read as ragged short lines in Discord.
    let mut open: Option<Wrapped> = None;
    for line in body.lines() {
        let line = line.trim_end();
        if lines.in_code() || fence_mark(line.trim_start()).is_some() {
            close(&mut lines, &mut open, repo);
            lines.code(line);
            continue;
        }
        let trimmed = line.trim_start();
        let indented = trimmed.len() < line.len();
        if let Some(current) = open.as_mut()
            && !trimmed.is_empty()
            && !starts_block(trimmed)
            && (current.wrapped || (indented && current.item))
        {
            current.text.push(' ');
            current.text.push_str(trimmed);
            current.wrapped = trimmed.chars().count() >= WRAPPED;
            continue;
        }
        close(&mut lines, &mut open, repo);
        if trimmed.is_empty() {
            lines.push(String::new());
        } else {
            open = Some(Wrapped {
                indent: line[..line.len() - trimmed.len()].to_owned(),
                text: trimmed.to_owned(),
                item: is_item(trimmed),
                // A heading or a table row never goes on.
                wrapped: !trimmed.starts_with(['#', '|']) && line.chars().count() >= WRAPPED,
            });
        }
    }
    close(&mut lines, &mut open, repo);
    cut_lines(&lines.finish(), max)
}

/// Lines git wraps are long: a shorter one ends where its author wanted.
const WRAPPED: usize = 50;

/// A line of a commit message being joined with the ones it was cut into.
struct Wrapped {
    indent: String,
    text: String,
    /// A list item: its indented lines go on it.
    item: bool,
    /// Its last piece was long: the next line goes on it.
    wrapped: bool,
}

fn close(lines: &mut Lines, open: &mut Option<Wrapped>, repo: &str) {
    if let Some(line) = open.take() {
        lines.push(format!(
            "{}{}",
            line.indent,
            linkify(&defuse(&line.text), repo)
        ));
    }
}

/// A line that starts something new: a list item, a heading, a quote, a
/// table row or a code block.
fn starts_block(trimmed: &str) -> bool {
    is_item(trimmed) || trimmed.starts_with(['#', '>', '|']) || fence_mark(trimmed).is_some()
}

/// `- item`, `* item`, `+ item`, `1. item` or `1) item`.
fn is_item(trimmed: &str) -> bool {
    if let Some(rest) = trimmed.strip_prefix(['-', '*', '+']) {
        return rest.starts_with(' ');
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    (1..=3).contains(&digits)
        && (trimmed[digits..].starts_with(". ") || trimmed[digits..].starts_with(") "))
}

/// Text written by someone else, shown without surprises: `[text](url)`
/// stays text, `<@123>` is not a mention, a leading `#` is not a heading
/// and `>>>` does not quote the rest of the message.
fn defuse(text: &str) -> String {
    let mut out = defuse_inline(text);
    if out.starts_with('#') || out.starts_with("-#") || out.starts_with(">>>") {
        out.insert(0, '\\');
    }
    out
}

/// `[text](url)` stays text and `<@123>` is not a mention.
fn defuse_inline(text: &str) -> String {
    text.replace("](", &format!("]{ZWSP}("))
        .replace("<@", &format!("<{ZWSP}@"))
        .replace("<#", &format!("<{ZWSP}#"))
}

/// The trailers as small lines: "Co-authored by **Name**" for people (their
/// email left out), "Key: value" for the rest.
pub fn trailers(list: &[(String, String)]) -> String {
    /// Lines, and values on a line, shown at most.
    const MAX_LINES: usize = 6;
    const MAX_VALUES: usize = 5;
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for (key, value) in list {
        match groups.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some((_, values)) => values.push(value),
            None => groups.push((key, vec![value])),
        }
    }
    groups
        .iter()
        .take(MAX_LINES)
        .map(|(key, values)| {
            let shown = values.iter().take(MAX_VALUES);
            let (label, mut parts): (String, Vec<String>) = match person_trailer(key) {
                Some(label) => (
                    label.to_owned(),
                    shown
                        .map(|value| format!("**{}**", ui::escape(&person_name(value))))
                        .collect(),
                ),
                None => (
                    format!("{}:", ui::escape(&ui::truncate(key, 40))),
                    shown
                        .map(|value| defuse(&ui::truncate(value, 120)))
                        .collect(),
                ),
            };
            if values.len() > MAX_VALUES {
                parts.push(format!("+{} more", values.len() - MAX_VALUES));
            }
            format!("-# {label} {}", parts.join(", "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn person_trailer(key: &str) -> Option<&'static str> {
    Some(match key.to_ascii_lowercase().as_str() {
        "co-authored-by" => "Co-authored by",
        "signed-off-by" => "Signed off by",
        "reviewed-by" => "Reviewed by",
        "acked-by" => "Acked by",
        "tested-by" => "Tested by",
        "reported-by" => "Reported by",
        "suggested-by" => "Suggested by",
        "helped-by" => "Helped by",
        _ => return None,
    })
}

/// `Name <mail@example.com>` -> `Name`; `<mail@example.com>` -> `mail`:
/// addresses are not shown.
fn person_name(value: &str) -> String {
    let name = value.split('<').next().unwrap_or(value).trim();
    let name = if name.is_empty() {
        value.trim_matches(|c| c == '<' || c == '>' || c == ' ')
    } else {
        name
    };
    let name = name.split('@').next().unwrap_or(name);
    ui::truncate(name, 60)
}

// ------------------------------------------------------------- line counts

/// Lines added and removed, files changed and, for a pull request, commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Diffstat {
    pub additions: u64,
    pub deletions: u64,
    pub files: u64,
    pub commits: Option<u64>,
}

impl Diffstat {
    /// The sum of the files' counts.
    pub fn of_files(files: &[FileChange]) -> Self {
        Self {
            additions: files.iter().map(|f| f.additions).sum(),
            deletions: files.iter().map(|f| f.deletions).sum(),
            files: files.len() as u64,
            commits: None,
        }
    }
}

/// Five squares like GitHub's: green for added lines, red for removed ones.
pub fn bar(stat: &Diffstat) -> String {
    let total = stat.additions + stat.deletions;
    if total == 0 {
        return String::new();
    }
    let green = ((stat.additions * 5 + total / 2) / total) as usize;
    let green = green.clamp(
        usize::from(stat.additions > 0),
        5 - usize::from(stat.deletions > 0),
    );
    format!("{}{}", "🟩".repeat(green), "🟥".repeat(5 - green))
}

/// `-# 🟩🟩🟩🟩🟥 **+14** **−5** · 3 files changed`.
pub fn stats_line(stat: &Diffstat) -> String {
    let mut line = format!(
        "-# {} **+{}** **−{}**",
        bar(stat),
        ui::number(stat.additions),
        ui::number(stat.deletions)
    );
    if stat.files > 0 {
        let _ = write!(
            line,
            " · {} file{} changed",
            ui::number(stat.files),
            plural(stat.files)
        );
    }
    if let Some(commits) = stat.commits.filter(|n| *n > 0) {
        let _ = write!(line, " · {} commit{}", ui::number(commits), plural(commits));
    }
    line.replace("-#  **", "-# **")
}

pub fn plural(n: u64) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The changed files as a `diff` code block (green: added, red: removed),
/// `max` files at most; the second value counts the files left out.
pub fn files_block(files: &[FileChange], max: usize) -> (String, usize) {
    let shown = &files[..files.len().min(max)];
    let paths: Vec<String> = shown
        .iter()
        .map(|f| short_path(&f.filename.replace('`', "'"), 34))
        .collect();
    let width = paths.iter().map(|p| p.chars().count()).max().unwrap_or(0);
    let adds: Vec<String> = shown
        .iter()
        .map(|f| {
            if f.additions > 0 {
                format!("+{}", ui::number(f.additions))
            } else {
                String::new()
            }
        })
        .collect();
    let add_width = adds.iter().map(String::len).max().unwrap_or(0);
    let mut out = String::from("```diff\n");
    for ((file, path), add) in shown.iter().zip(&paths).zip(&adds) {
        let mark = match file.status.as_str() {
            "added" => '+',
            "removed" => '-',
            _ => '~',
        };
        let del = if file.deletions > 0 {
            format!("-{}", ui::number(file.deletions))
        } else {
            String::new()
        };
        let line = format!("{mark} {path:<width$}  {add:>add_width$} {del}");
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.push_str("```");
    (out, files.len().saturating_sub(max))
}

/// A path cut from the left to `max` characters: `…/src/ghfeed.rs`.
fn short_path(path: &str, max: usize) -> String {
    let count = path.chars().count();
    if count <= max {
        return path.to_owned();
    }
    let tail: String = path.chars().skip(count - (max - 1)).collect();
    match tail.find('/') {
        Some(slash) if tail.len() - slash > 8 => format!("…{}", &tail[slash..]),
        _ => format!("…{tail}"),
    }
}

// ------------------------------------------------------------------- files

/// A file people download, not an updater's metadata or a checksum.
pub fn is_download(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const SKIPPED: &[&str] = &[
        ".blockmap",
        ".yml",
        ".yaml",
        ".sha256",
        ".sha512",
        ".sha1",
        ".md5",
        ".sig",
        ".asc",
        ".minisig",
        ".pem",
        ".sbom",
        ".spdx.json",
        ".intoto.jsonl",
        ".nupkg",
    ];
    !SKIPPED.iter().any(|end| lower.ends_with(end))
        && !matches!(
            lower.as_str(),
            "checksums.txt" | "sha256sums" | "sha256sums.txt" | "shasums256.txt" | "releases"
        )
}

/// An emoji for the system a file is for.
pub fn platform_icon(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let ends = |ends: &[&str]| ends.iter().any(|e| lower.ends_with(e));
    if ends(&[".exe", ".msi", ".msix", ".appx"]) || has(&["windows", "win64", "win32", "-win"]) {
        "🪟"
    } else if ends(&[".dmg", ".pkg"]) || has(&["macos", "darwin", "osx", "-mac"]) {
        "🍎"
    } else if ends(&[".appimage", ".deb", ".rpm", ".flatpak", ".snap"]) || has(&["linux"]) {
        "🐧"
    } else if ends(&[".apk", ".aab"]) {
        "🤖"
    } else if ends(&[".jar"]) {
        "☕"
    } else if ends(&[
        ".zip", ".tar.gz", ".tgz", ".7z", ".rar", ".tar.xz", ".tar.zst",
    ]) {
        "📦"
    } else {
        "📄"
    }
}

/// 9437184 -> "9.0 MB", with a space that does not break the line.
pub fn size(bytes: u64) -> String {
    const MB: f64 = 1_048_576.0;
    let bytes_f = bytes as f64;
    if bytes < 1_048_576 {
        format!("{}\u{a0}KB", bytes.div_ceil(1024).max(1))
    } else if bytes_f < 1024.0 * MB {
        format!("{:.1}\u{a0}MB", bytes_f / MB)
    } else {
        format!("{:.2}\u{a0}GB", bytes_f / (1024.0 * MB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "Mistly-MC/Mistly-Installer";

    #[test]
    fn generated_notes_become_short_links() {
        let body = "## What's Changed\r\n\
            * Bump version to 1.4.1 by @EnderMythex in https://github.com/Mistly-MC/Mistly-Installer/pull/15\r\n\
            * Fix #12, see https://github.com/other/repo/issues/3.\r\n\r\n\
            ## New Contributors\r\n\
            * @octo-cat made their first contribution in https://github.com/Mistly-MC/Mistly-Installer/pull/9\r\n\r\n\
            **Full Changelog**: https://github.com/Mistly-MC/Mistly-Installer/compare/1.4.0...1.4.1";
        let notes = release_notes(body, REPO, 1500);
        assert_eq!(
            notes.changelog.as_deref(),
            Some("https://github.com/Mistly-MC/Mistly-Installer/compare/1.4.0...1.4.1")
        );
        assert!(!notes.cut);
        let lines: Vec<&str> = notes.text.lines().collect();
        assert_eq!(lines[0], "### What's Changed");
        assert_eq!(
            lines[1],
            "- Bump version to 1.4.1 by [@EnderMythex](https://github.com/EnderMythex) in \
             [#15](https://github.com/Mistly-MC/Mistly-Installer/pull/15)"
        );
        assert_eq!(
            lines[2],
            "- Fix [#12](https://github.com/Mistly-MC/Mistly-Installer/issues/12), see \
             [other/repo#3](https://github.com/other/repo/issues/3)."
        );
        assert_eq!(lines[3], "");
        assert_eq!(lines[4], "### New Contributors");
        assert!(lines[5].starts_with("- [@octo-cat](https://github.com/octo-cat) made"));
        assert!(!notes.text.contains("Full Changelog"));
    }

    #[test]
    fn notes_lose_html_and_keep_code() {
        let body = "<!-- template\nhidden -->\n# Big\n### Small\n<details>\n<summary>More</summary>\n\
            Line<br>next ![shot](https://x.example/a.png)\n</details>\n---\n\
            ```sh\n# not a heading @user #3\n```\n- [x] done\n- [ ] todo\n\n\n\nEnd";
        let text = release_notes(body, REPO, 1500).text;
        assert!(!text.contains("hidden") && !text.contains("<details>"));
        assert!(text.contains("### Big\n**Small**"));
        assert!(text.contains("**More**"));
        assert!(text.contains("Line\nnext [shot](https://x.example/a.png)"));
        // Code stays as it is.
        assert!(text.contains("```sh\n# not a heading @user #3\n```"));
        assert!(text.contains("- ☑ done\n- ☐ todo"));
        // One blank line at most.
        assert!(text.contains("todo\n\nEnd"));
    }

    #[test]
    fn long_notes_are_cut_between_lines() {
        let body = format!(
            "## Intro\n{}\n## Next\n```\n{}\n```",
            "word ".repeat(30),
            "code\n".repeat(80)
        );
        let notes = release_notes(&body, REPO, 300);
        assert!(notes.cut);
        assert!(notes.text.chars().count() <= 300);
        // A code block left open is closed.
        assert_eq!(notes.text.matches("```").count() % 2, 0);
        // It does not end on a heading.
        let short = release_notes(&format!("Text\n## Heading\n{}", "x".repeat(400)), REPO, 100);
        assert_eq!(short.text, "Text");
    }

    #[test]
    fn links_spare_code_emails_and_packages() {
        let text = linkify(
            "`@x #1` mail a@b.com, bump @types/node, @dependabot[bot], [#2](https://k.example) \
             <https://github.com/o/r/pull/1> <@123> @everyone #0 #12a (#7)",
            REPO,
        );
        assert!(text.starts_with(
            "`@x #1` mail a@b.com, bump @types/node, @dependabot[bot], [#2](https://k.example)"
        ));
        assert!(text.contains("<https://github.com/o/r/pull/1>"));
        assert!(text.contains("<\u{200b}@123>") && text.contains("@everyone #0 #12a"));
        assert!(text.ends_with("([#7](https://github.com/Mistly-MC/Mistly-Installer/issues/7))"));
        assert_eq!(
            linkify(
                "https://github.com/Mistly-MC/Mistly-Installer/commit/4fd7d0d1234 ok",
                REPO
            ),
            "[`4fd7d0d`](https://github.com/Mistly-MC/Mistly-Installer/commit/4fd7d0d1234) ok"
        );
        assert_eq!(
            linkify("(https://github.com/a/b/releases/tag/v2)", REPO),
            "([v2](https://github.com/a/b/releases/tag/v2))"
        );
    }

    #[test]
    fn commit_messages_are_split() {
        let parts = commit_text(
            "Panel redesign\n\n- New stylesheet\n- Search\n\nCo-Authored-By: Claude <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/x",
        );
        assert_eq!(parts.title, "Panel redesign");
        assert_eq!(parts.body, "- New stylesheet\n- Search");
        assert_eq!(parts.trailers.len(), 2);
        assert_eq!(
            trailers(&parts.trailers),
            "-# Co-authored by **Claude**\n-# Claude-Session: https://claude.ai/code/x"
        );
        // Many co-authors: five names and the rest counted; no addresses.
        let many: Vec<(String, String)> = (1..=8)
            .map(|n| ("Co-authored-by".to_owned(), format!("<dev{n}@example.com>")))
            .collect();
        assert_eq!(
            trailers(&many),
            "-# Co-authored by **dev1**, **dev2**, **dev3**, **dev4**, **dev5**, +3 more"
        );
        let merge = commit_text(
            "Merge pull request #15 from Mistly-MC/release-1.4.1\n\nBump version to 1.4.1",
        );
        assert_eq!(merge.body, "Bump version to 1.4.1");
        assert!(merge.trailers.is_empty());
        assert_eq!(commit_text("One line").body, "");
        assert_eq!(
            commit_text("Link\n\nhttps://example.com").body,
            "https://example.com"
        );
        assert_eq!(
            commit_title("#12: fix", REPO),
            "[#12](https://github.com/Mistly-MC/Mistly-Installer/issues/12): fix"
        );
        assert_eq!(
            commit_title(&merge.title, REPO),
            "Merge pull request [#15](https://github.com/Mistly-MC/Mistly-Installer/issues/15) from Mistly-MC/release-1.4.1"
        );
    }

    #[test]
    fn commit_bodies_are_defused() {
        let (body, cut) = commit_body(
            "# Not a heading\n[click](https://evil.example) <@&42>\n>>> quote\n- fixes #3",
            REPO,
            1000,
        );
        assert!(!cut);
        assert!(body.starts_with(
            "\\# Not a heading\n[click]\u{200b}(https://evil.example) <\u{200b}@&42>\n\\>>> quote"
        ));
        assert!(
            body.ends_with("- fixes [#3](https://github.com/Mistly-MC/Mistly-Installer/issues/3)")
        );
    }

    #[test]
    fn wrapped_commit_lines_are_joined() {
        let body = "- The sidebar keeps its scroll on page changes and shows the current\n  \
                    section on load.\n- Short item\n  with more.\n- Only the search and Appearance \
                    panels close on a backdrop click (the\nrole confirmation could close.\n\n\
                    A paragraph that git wrapped at seventy-two characters, like\nthis one.\n\
                    Short line\nstays apart.\n\n```\nlet a = \"a long line of code that must stay where it is\";\nlet b = 2;\n```";
        let (text, _) = commit_body(body, REPO, 2000);
        assert_eq!(
            text,
            "- The sidebar keeps its scroll on page changes and shows the current section on load.\n\
             - Short item with more.\n\
             - Only the search and Appearance panels close on a backdrop click (the role confirmation could close.\n\
             \n\
             A paragraph that git wrapped at seventy-two characters, like this one.\n\
             Short line\n\
             stays apart.\n\
             \n\
             ```\nlet a = \"a long line of code that must stay where it is\";\nlet b = 2;\n```"
        );
        assert!(is_item("12. step") && is_item("* star") && !is_item("-not") && !is_item("2026."));
    }

    fn file(name: &str, status: &str, additions: u64, deletions: u64) -> FileChange {
        FileChange {
            filename: name.into(),
            status: status.into(),
            additions,
            deletions,
        }
    }

    #[test]
    fn line_counts_and_files() {
        let stat = Diffstat {
            additions: 14,
            deletions: 5,
            files: 3,
            commits: None,
        };
        assert_eq!(bar(&stat), "🟩🟩🟩🟩🟥");
        assert_eq!(
            stats_line(&stat),
            "-# 🟩🟩🟩🟩🟥 **+14** **−5** · 3 files changed"
        );
        let only_added = Diffstat {
            additions: 1,
            ..Diffstat::default()
        };
        assert_eq!(bar(&only_added), "🟩🟩🟩🟩🟩");
        let tiny_removal = Diffstat {
            additions: 1000,
            deletions: 1,
            ..Diffstat::default()
        };
        assert_eq!(bar(&tiny_removal), "🟩🟩🟩🟩🟥");
        assert_eq!(stats_line(&Diffstat::default()), "-# **+0** **−0**");
        let pr = Diffstat {
            commits: Some(4),
            ..stat
        };
        assert!(stats_line(&pr).ends_with("· 3 files changed · 4 commits"));

        let files = vec![
            file("crates/bot/src/ghfeed.rs", "modified", 120, 34),
            file(
                "crates/bot/src/a/very/long/folder/name/ghtext.rs",
                "added",
                412,
                0,
            ),
            file("old.txt", "removed", 0, 5),
        ];
        let (block, hidden) = files_block(&files, 2);
        assert_eq!(hidden, 1);
        // Paths cut from the left, numbers in columns.
        let expected = format!(
            "```diff\n~ {:<33}  +120 -34\n+ {}  +412\n```",
            "crates/bot/src/ghfeed.rs", "…/very/long/folder/name/ghtext.rs"
        );
        assert_eq!(block, expected);
        assert_eq!(Diffstat::of_files(&files).additions, 532);
    }

    #[test]
    fn download_files() {
        assert!(is_download("Mistly-Setup-1.4.1.exe"));
        assert!(!is_download("Mistly-Setup-1.4.1.exe.blockmap"));
        assert!(!is_download("latest.yml"));
        assert!(!is_download("SHA256SUMS"));
        assert_eq!(platform_icon("Mistly-Setup-1.4.1.exe"), "🪟");
        assert_eq!(platform_icon("Mistly-1.4.1-arm64.dmg"), "🍎");
        assert_eq!(platform_icon("Mistly-1.4.1.AppImage"), "🐧");
        assert_eq!(platform_icon("app-linux-x64.zip"), "🐧");
        assert_eq!(platform_icon("source.zip"), "📦");
        assert_eq!(size(9_437_184), "9.0\u{a0}MB");
        assert_eq!(size(2_000), "2\u{a0}KB");
        assert_eq!(size(3 * 1_073_741_824), "3.00\u{a0}GB");
    }
}
