//! Copies a GitHub repository into an empty one, and audits a repository for identity text.
//!
//! Every GitHub call goes through the [`GitHub`] trait so tests can inject a fake `gh`.
//! The identity rules come from a file the human supplies and never commits.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{json, Value};

/// The pause after every write, so the copy writes about once per second.
pub const WRITE_PAUSE: Duration = Duration::from_secs(1);
/// The wait after a throttled response that carries no `Retry-After` header.
pub const DEFAULT_RETRY_WAIT: Duration = Duration::from_secs(60);
/// How many times a throttled request is retried before the copy gives up.
pub const MAX_RETRIES: u32 = 5;

const PAGE_SIZE: usize = 100;

pub const USAGE: &str = "Usage:\n  cargo xtask recreate-repo --source OWNER/REPO --target OWNER/REPO --rules FILE [--dry-run]\n  cargo xtask recreate-repo --audit --rules FILE --target OWNER/REPO";

/// One HTTP response from the GitHub API.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    pub retry_after: Option<u64>,
    pub body: Value,
}

/// The GitHub operations the task needs; [`GhCli`] runs them with the `gh` CLI.
pub trait GitHub {
    /// One REST call: `path` is relative to the API root, with its query string.
    fn api(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Response, Error>;
    /// Pushes `main` and every tag of `source` to `target`.
    fn push_history(&mut self, source: &str, target: &str) -> Result<(), Error>;
    /// Every commit of `repository` as text: author, committer, message and patch.
    fn history(&mut self, repository: &str) -> Result<String, Error>;
}

pub trait Sleeper {
    fn sleep(&mut self, duration: Duration);
}

pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[derive(Debug)]
pub enum Error {
    Usage(String),
    Rules(String),
    TargetNotEmpty {
        target: String,
        reason: String,
    },
    Command(String),
    Api {
        method: String,
        path: String,
        status: u16,
        message: String,
    },
    UnexpectedNumber {
        expected: u64,
        created: u64,
    },
}

impl Error {
    /// 2 for a usage error or a refused target, 1 for any other failure.
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Usage(_) | Error::TargetNotEmpty { .. } => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage(message) => write!(formatter, "{message}\n\n{USAGE}"),
            Error::Rules(message) => write!(formatter, "rules file: {message}"),
            Error::TargetNotEmpty { target, reason } => {
                write!(formatter, "{target} is not empty: {reason}")
            }
            Error::Command(message) => write!(formatter, "{message}"),
            Error::Api {
                method,
                path,
                status,
                message,
            } => write!(formatter, "{method} {path} failed with {status}: {message}"),
            Error::UnexpectedNumber { expected, created } => write!(
                formatter,
                "expected to create #{expected} but GitHub created #{created}"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Rewrite rules and audit patterns, read from a file that is never committed.
///
/// Each line is `FROM => TO` (rewrite `FROM` to `TO`; `FROM` is also audited) or a bare
/// pattern that is only audited. Blank lines and lines starting with `#` are ignored.
/// Rewrites are literal and case-sensitive; audit matches ignore ASCII case.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    rewrites: Vec<(String, String)>,
    patterns: Vec<Pattern>,
}

#[derive(Debug, Clone)]
struct Pattern {
    lowercase: String,
    line: usize,
}

impl Rules {
    pub fn parse(text: &str) -> Result<Rules, Error> {
        let mut rules = Rules::default();
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let pattern = match line.split_once("=>") {
                Some((from, to)) => {
                    let from = from.trim();
                    rules
                        .rewrites
                        .push((from.to_string(), to.trim().to_string()));
                    from
                }
                None => line,
            };
            if pattern.is_empty() {
                return Err(Error::Rules(format!(
                    "line {line_number} has an empty pattern"
                )));
            }
            rules.patterns.push(Pattern {
                lowercase: pattern.to_ascii_lowercase(),
                line: line_number,
            });
        }
        Ok(rules)
    }

    pub fn load(path: &Path) -> Result<Rules, Error> {
        let text = fs::read_to_string(path)
            .map_err(|error| Error::Rules(format!("cannot read {}: {error}", path.display())))?;
        Rules::parse(&text)
    }

    pub fn rewrite(&self, text: &str) -> String {
        self.rewrites
            .iter()
            .fold(text.to_string(), |text, (from, to)| text.replace(from, to))
    }

    /// The rule-file line numbers of the patterns `text` contains.
    pub fn matches(&self, text: &str) -> Vec<usize> {
        let lowercase = text.to_ascii_lowercase();
        self.patterns
            .iter()
            .filter(|pattern| lowercase.contains(&pattern.lowercase))
            .map(|pattern| pattern.line)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Copy {
        source: String,
        target: String,
        rules: PathBuf,
        dry_run: bool,
    },
    Audit {
        target: String,
        rules: PathBuf,
    },
}

pub fn parse_arguments(arguments: &[&str]) -> Result<Task, Error> {
    let mut source = None;
    let mut target = None;
    let mut rules = None;
    let mut dry_run = false;
    let mut audit = false;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        let mut value = |name: &str| {
            remaining
                .next()
                .map(|value| value.to_string())
                .ok_or_else(|| Error::Usage(format!("{name} needs a value")))
        };
        match *argument {
            "--source" => source = Some(repository_name(&value("--source")?)?),
            "--target" => target = Some(repository_name(&value("--target")?)?),
            "--rules" => rules = Some(PathBuf::from(value("--rules")?)),
            "--dry-run" => dry_run = true,
            "--audit" => audit = true,
            other => return Err(Error::Usage(format!("Unknown argument: {other}"))),
        }
    }
    let target = target.ok_or_else(|| Error::Usage("--target is required".into()))?;
    let rules = rules.ok_or_else(|| Error::Usage("--rules is required".into()))?;
    if audit {
        if source.is_some() || dry_run {
            return Err(Error::Usage(
                "--audit takes only --rules and --target".into(),
            ));
        }
        return Ok(Task::Audit { target, rules });
    }
    let source = source.ok_or_else(|| Error::Usage("--source is required".into()))?;
    if source == target {
        return Err(Error::Usage("--source and --target must differ".into()));
    }
    Ok(Task::Copy {
        source,
        target,
        rules,
        dry_run,
    })
}

fn repository_name(text: &str) -> Result<String, Error> {
    let valid_part = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    };
    match text.split_once('/') {
        Some((owner, name)) if valid_part(owner) && valid_part(name) => Ok(text.to_string()),
        _ => Err(Error::Usage(format!("Not an OWNER/REPO name: {text}"))),
    }
}

/// Runs the task and returns its exit code: 0 on success, 1 on failure or audit hits,
/// 2 on a usage error or a non-empty target.
pub fn run(
    arguments: &[&str],
    github: &mut dyn GitHub,
    sleeper: &mut dyn Sleeper,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let result = parse_arguments(arguments).and_then(|task| match task {
        Task::Copy {
            source,
            target,
            rules,
            dry_run,
        } => {
            let rules = Rules::load(&rules)?;
            copy(&source, &target, &rules, dry_run, github, sleeper, out).map(|()| 0)
        }
        Task::Audit { target, rules } => {
            let rules = Rules::load(&rules)?;
            let hits = audit(&target, &rules, github, sleeper)?;
            for hit in &hits {
                write_line(out, &format!("hit: {hit}"))?;
            }
            write_line(out, &format!("{} hit(s) in {target}", hits.len()))?;
            Ok(u8::from(!hits.is_empty()))
        }
    });
    result.unwrap_or_else(|error| {
        let _ = writeln!(err, "{error}");
        error.exit_code()
    })
}

fn write_line(out: &mut dyn Write, line: &str) -> Result<(), Error> {
    writeln!(out, "{line}").map_err(|error| Error::Command(format!("cannot write output: {error}")))
}

/// Wraps a [`GitHub`] with pagination, throttling, retries and a read-only guard.
struct Client<'a> {
    github: &'a mut dyn GitHub,
    sleeper: &'a mut dyn Sleeper,
    read_only: bool,
}

impl Client<'_> {
    fn request(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, Error> {
        let writes = method != "GET";
        if writes && self.read_only {
            return Err(Error::Command(format!(
                "refusing {method} {path}: this run is read-only"
            )));
        }
        let mut retries = 0;
        loop {
            let response = self.github.api(method, path, body)?;
            if writes {
                self.sleeper.sleep(WRITE_PAUSE);
            }
            if is_throttled(&response) && retries < MAX_RETRIES {
                retries += 1;
                let wait = response
                    .retry_after
                    .map_or(DEFAULT_RETRY_WAIT, Duration::from_secs);
                self.sleeper.sleep(wait);
                continue;
            }
            return Ok(response);
        }
    }

    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Error> {
        let response = self.request(method, path, body)?;
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        Err(Error::Api {
            method: method.into(),
            path: path.into(),
            status: response.status,
            message: response.body["message"].as_str().unwrap_or("").to_string(),
        })
    }

    fn get(&mut self, path: &str) -> Result<Value, Error> {
        self.call("GET", path, None)
    }

    /// Every item of a paginated list.
    fn list(&mut self, path: &str) -> Result<Vec<Value>, Error> {
        let separator = if path.contains('?') { '&' } else { '?' };
        let mut items = Vec::new();
        for page in 1.. {
            let value = self.get(&format!(
                "{path}{separator}per_page={PAGE_SIZE}&page={page}"
            ))?;
            let Value::Array(batch) = value else {
                return Err(Error::Command(format!("GET {path} did not return a list")));
            };
            let last = batch.len() < PAGE_SIZE;
            items.extend(batch);
            if last {
                break;
            }
        }
        Ok(items)
    }
}

fn is_throttled(response: &Response) -> bool {
    match response.status {
        429 => true,
        403 => {
            response.retry_after.is_some()
                || response.body["message"]
                    .as_str()
                    .is_some_and(|message| message.to_ascii_lowercase().contains("rate limit"))
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    DisableActions,
    Label {
        name: String,
        color: String,
        description: String,
        exists: bool,
    },
    Issue {
        number: u64,
        pull_request: bool,
        title: String,
        body: String,
        labels: Vec<String>,
        state_reason: Option<String>,
        comments: Vec<String>,
    },
    Placeholder {
        number: u64,
    },
    PushHistory,
    Release {
        tag: String,
        name: String,
        body: String,
        draft: bool,
        prerelease: bool,
    },
}

impl fmt::Display for Step {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::DisableActions => write!(formatter, "disable Actions on the target"),
            Step::Label { name, exists, .. } => {
                let verb = if *exists { "update" } else { "create" };
                write!(formatter, "label {name} ({verb})")
            }
            Step::Issue {
                number,
                pull_request,
                title,
                state_reason,
                comments,
                ..
            } => {
                let kind = if *pull_request {
                    "pull-request"
                } else {
                    "issue"
                };
                let state = state_reason
                    .as_deref()
                    .map_or("open".to_string(), |reason| format!("closed: {reason}"));
                write!(
                    formatter,
                    "{kind} #{number} {title} ({state}, {} comment(s))",
                    comments.len()
                )
            }
            Step::Placeholder { number } => {
                write!(formatter, "placeholder #{number} (closed: not_planned)")
            }
            Step::PushHistory => write!(formatter, "push main and tags"),
            Step::Release { tag, .. } => write!(formatter, "release {tag}"),
        }
    }
}

fn copy(
    source: &str,
    target: &str,
    rules: &Rules,
    dry_run: bool,
    github: &mut dyn GitHub,
    sleeper: &mut dyn Sleeper,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let mut client = Client {
        github,
        sleeper,
        read_only: true,
    };
    ensure_empty(&mut client, target)?;
    let steps = plan(&mut client, source, target, rules)?;
    for step in &steps {
        write_line(out, &step.to_string())?;
    }
    if dry_run {
        return write_line(
            out,
            &format!("dry run: {} step(s), nothing written", steps.len()),
        );
    }
    client.read_only = false;
    for step in &steps {
        execute(&mut client, source, target, step)?;
    }
    write_line(out, &format!("copied {source} into {target}"))
}

fn ensure_empty(client: &mut Client, target: &str) -> Result<(), Error> {
    let refuse = |reason: &str| Error::TargetNotEmpty {
        target: target.to_string(),
        reason: reason.to_string(),
    };
    let has_items = |value: &Value| value.as_array().is_some_and(|items| !items.is_empty());
    if has_items(&client.get(&format!("repos/{target}/issues?state=all&per_page=1"))?) {
        return Err(refuse("it has issues or pull requests"));
    }
    if has_items(&client.get(&format!("repos/{target}/releases?per_page=1"))?) {
        return Err(refuse("it has releases"));
    }
    let commits = client.request("GET", &format!("repos/{target}/commits?per_page=1"), None)?;
    match commits.status {
        409 => Ok(()),
        200..=299 if !has_items(&commits.body) => Ok(()),
        200..=299 => Err(refuse("it has commits")),
        status => Err(Error::Api {
            method: "GET".into(),
            path: format!("repos/{target}/commits"),
            status,
            message: commits.body["message"].as_str().unwrap_or("").to_string(),
        }),
    }
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or("").to_string()
}

fn plan(
    client: &mut Client,
    source: &str,
    target: &str,
    rules: &Rules,
) -> Result<Vec<Step>, Error> {
    let existing: BTreeSet<String> = client
        .list(&format!("repos/{target}/labels"))?
        .iter()
        .map(|label| text(label, "name"))
        .collect();
    let mut steps = vec![Step::DisableActions];
    steps.extend(
        client
            .list(&format!("repos/{source}/labels"))?
            .iter()
            .map(|label| {
                let name = rules.rewrite(&text(label, "name"));
                Step::Label {
                    exists: existing.contains(&name),
                    name,
                    color: text(label, "color"),
                    description: rules.rewrite(&text(label, "description")),
                }
            }),
    );

    let mut items = client.list(&format!("repos/{source}/issues?state=all&direction=asc"))?;
    items.sort_by_key(|item| item["number"].as_u64().unwrap_or(0));
    let mut next = 1;
    for item in &items {
        let number = item["number"]
            .as_u64()
            .ok_or_else(|| Error::Command(format!("an item of {source} has no number")))?;
        steps.extend((next..number).map(|number| Step::Placeholder { number }));
        next = number + 1;
        steps.push(issue_step(client, source, rules, item, number)?);
    }

    steps.push(Step::PushHistory);
    let mut releases = client.list(&format!("repos/{source}/releases"))?;
    releases.reverse();
    steps.extend(releases.iter().map(|release| Step::Release {
        tag: text(release, "tag_name"),
        name: rules.rewrite(&text(release, "name")),
        body: rules.rewrite(&text(release, "body")),
        draft: release["draft"].as_bool().unwrap_or(false),
        prerelease: release["prerelease"].as_bool().unwrap_or(false),
    }));
    Ok(steps)
}

fn issue_step(
    client: &mut Client,
    source: &str,
    rules: &Rules,
    item: &Value,
    number: u64,
) -> Result<Step, Error> {
    let pull_request = item
        .get("pull_request")
        .is_some_and(|value| !value.is_null());
    let mut dated: Vec<(String, String)> = Vec::new();
    if item["comments"].as_u64().unwrap_or(0) > 0 {
        for comment in client.list(&format!("repos/{source}/issues/{number}/comments"))? {
            dated.push((text(&comment, "created_at"), text(&comment, "body")));
        }
    }
    if pull_request {
        for review in client.list(&format!("repos/{source}/pulls/{number}/reviews"))? {
            let body = text(&review, "body");
            if body.trim().is_empty() {
                continue;
            }
            let state = text(&review, "state")
                .to_ascii_lowercase()
                .replace('_', " ");
            dated.push((
                text(&review, "submitted_at"),
                format!("_Review ({state}):_\n\n{body}"),
            ));
        }
        for comment in client.list(&format!("repos/{source}/pulls/{number}/comments"))? {
            let line = comment["line"]
                .as_u64()
                .or_else(|| comment["original_line"].as_u64())
                .map_or(String::new(), |line| format!(" line {line}"));
            dated.push((
                text(&comment, "created_at"),
                format!(
                    "_Inline review comment on `{}`{line}:_\n\n{}",
                    text(&comment, "path"),
                    text(&comment, "body")
                ),
            ));
        }
    }
    dated.sort_by(|left, right| left.0.cmp(&right.0));
    let comments = dated
        .into_iter()
        .map(|(_, body)| rules.rewrite(&body))
        .collect();
    let state_reason = (item["state"] == "closed").then(|| match item["state_reason"].as_str() {
        Some(reason) if reason != "reopened" => reason.to_string(),
        _ if pull_request && !item["pull_request"]["merged_at"].is_null() => {
            "completed".to_string()
        }
        _ if pull_request => "not_planned".to_string(),
        _ => "completed".to_string(),
    });
    let kind = if pull_request {
        "pull request"
    } else {
        "issue"
    };
    Ok(Step::Issue {
        number,
        pull_request,
        title: rules.rewrite(&text(item, "title")),
        body: format!(
            "_Migrated from {kind} #{number} of the original repository._\n\n{}",
            rules.rewrite(&text(item, "body"))
        ),
        labels: item["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|label| rules.rewrite(&text(label, "name")))
            .collect(),
        state_reason,
        comments,
    })
}

fn execute(client: &mut Client, source: &str, target: &str, step: &Step) -> Result<(), Error> {
    match step {
        Step::DisableActions => {
            let body = json!({"enabled": false});
            let path = format!("repos/{target}/actions/permissions");
            client.call("PUT", &path, Some(&body))?;
        }
        Step::Label {
            name,
            color,
            description,
            exists,
        } => {
            let body = json!({"name": name, "color": color, "description": description});
            if *exists {
                let path = format!("repos/{target}/labels/{}", percent_encode(name));
                client.call("PATCH", &path, Some(&body))?;
            } else {
                client.call("POST", &format!("repos/{target}/labels"), Some(&body))?;
            }
        }
        Step::Issue {
            number,
            title,
            body,
            labels,
            state_reason,
            comments,
            ..
        } => {
            let issue = json!({"title": title, "body": body, "labels": labels});
            create_issue(client, target, *number, &issue)?;
            for comment in comments {
                let path = format!("repos/{target}/issues/{number}/comments");
                client.call("POST", &path, Some(&json!({"body": comment})))?;
            }
            if let Some(reason) = state_reason {
                close_issue(client, target, *number, reason)?;
            }
        }
        Step::Placeholder { number } => {
            let issue = json!({
                "title": "Placeholder",
                "body": format!("_Number #{number} was not used by an issue or pull request in the original repository._"),
            });
            create_issue(client, target, *number, &issue)?;
            close_issue(client, target, *number, "not_planned")?;
        }
        Step::PushHistory => client.github.push_history(source, target)?,
        Step::Release {
            tag,
            name,
            body,
            draft,
            prerelease,
        } => {
            let release = json!({
                "tag_name": tag,
                "name": name,
                "body": body,
                "draft": draft,
                "prerelease": prerelease,
            });
            client.call("POST", &format!("repos/{target}/releases"), Some(&release))?;
        }
    }
    Ok(())
}

fn create_issue(
    client: &mut Client,
    target: &str,
    expected: u64,
    issue: &Value,
) -> Result<(), Error> {
    let created = client.call("POST", &format!("repos/{target}/issues"), Some(issue))?;
    let created = created["number"].as_u64().unwrap_or(0);
    if created != expected {
        return Err(Error::UnexpectedNumber { expected, created });
    }
    Ok(())
}

fn close_issue(client: &mut Client, target: &str, number: u64, reason: &str) -> Result<(), Error> {
    let body = json!({"state": "closed", "state_reason": reason});
    client.call(
        "PATCH",
        &format!("repos/{target}/issues/{number}"),
        Some(&body),
    )?;
    Ok(())
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Where a rule-file pattern was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub location: String,
    pub rule_line: usize,
}

impl fmt::Display for Hit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} matches rule line {}",
            self.location, self.rule_line
        )
    }
}

/// Checks history and tags, commit authors, labels, issues, comments, reviews and releases
/// of `target`, including the account that wrote each.
pub fn audit(
    target: &str,
    rules: &Rules,
    github: &mut dyn GitHub,
    sleeper: &mut dyn Sleeper,
) -> Result<Vec<Hit>, Error> {
    let mut client = Client {
        github,
        sleeper,
        read_only: true,
    };
    let mut hits = Vec::new();
    let mut check = |location: String, text: &str| {
        hits.extend(rules.matches(text).into_iter().map(|rule_line| Hit {
            location: location.clone(),
            rule_line,
        }));
    };
    let history = client.github.history(target)?;
    for (index, line) in history.lines().enumerate() {
        check(format!("history line {}", index + 1), line);
    }
    for label in client.list(&format!("repos/{target}/labels"))? {
        let content = [text(&label, "name"), text(&label, "description")].join("\n");
        check(format!("label {}", text(&label, "name")), &content);
    }
    let mut pull_requests = Vec::new();
    for item in client.list(&format!("repos/{target}/issues?state=all"))? {
        let number = item["number"].as_u64().unwrap_or(0);
        if item
            .get("pull_request")
            .is_some_and(|value| !value.is_null())
        {
            pull_requests.push(number);
        }
        let labels: Vec<String> = item["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|label| text(label, "name"))
            .collect();
        let content = [
            text(&item, "title"),
            text(&item, "body"),
            labels.join("\n"),
            login(&item, "user"),
        ]
        .join("\n");
        check(format!("issue #{number}"), &content);
    }
    for kind in ["issues", "pulls"] {
        for comment in client.list(&format!("repos/{target}/{kind}/comments"))? {
            let content = [text(&comment, "body"), login(&comment, "user")].join("\n");
            check(
                format!("comment {}", comment["id"].as_u64().unwrap_or(0)),
                &content,
            );
        }
    }
    for number in pull_requests {
        for review in client.list(&format!("repos/{target}/pulls/{number}/reviews"))? {
            let content = [text(&review, "body"), login(&review, "user")].join("\n");
            check(
                format!("review {}", review["id"].as_u64().unwrap_or(0)),
                &content,
            );
        }
    }
    for release in client.list(&format!("repos/{target}/releases"))? {
        let content = [
            text(&release, "tag_name"),
            text(&release, "name"),
            text(&release, "body"),
            login(&release, "author"),
        ]
        .join("\n");
        check(format!("release {}", text(&release, "tag_name")), &content);
    }
    Ok(hits)
}

fn login(value: &Value, key: &str) -> String {
    text(&value[key], "login")
}

/// Parses the output of `gh api --include`: a status line, headers, a blank line, the body.
pub fn parse_include_output(output: &str) -> Option<Response> {
    let output = output.replace("\r\n", "\n");
    let (head, body) = output.split_once("\n\n").unwrap_or((&output, ""));
    let mut lines = head.lines();
    let status = lines
        .next()?
        .strip_prefix("HTTP/")?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    let retry_after = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("retry-after")
            .then(|| value.trim().parse().ok())
            .flatten()
    });
    let body = body.trim();
    let body = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(body).unwrap_or_else(|_| json!({"message": body}))
    };
    Some(Response {
        status,
        retry_after,
        body,
    })
}

/// The real [`GitHub`]: runs `gh` and `git`, authenticated by `gh`.
pub struct GhCli;

impl GhCli {
    fn bare_clone(repository: &str) -> Result<ScratchFolder, Error> {
        let folder = ScratchFolder::new(repository)?;
        let path = folder.path.to_string_lossy().into_owned();
        run_program("gh", &["repo", "clone", repository, &path, "--", "--bare"])?;
        Ok(folder)
    }
}

impl GitHub for GhCli {
    fn api(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Response, Error> {
        let mut command = Command::new("gh");
        command.args(["api", "--include", "--method", method, path]);
        if body.is_some() {
            command.args(["--input", "-"]);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| Error::Command(format!("cannot start gh: {error}")))?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        if let Some(body) = body {
            stdin
                .write_all(body.to_string().as_bytes())
                .map_err(|error| Error::Command(format!("cannot write to gh: {error}")))?;
        }
        drop(stdin);
        let output = child
            .wait_with_output()
            .map_err(|error| Error::Command(format!("gh did not finish: {error}")))?;
        parse_include_output(&String::from_utf8_lossy(&output.stdout)).ok_or_else(|| {
            Error::Command(format!(
                "gh api {method} {path} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        })
    }

    fn push_history(&mut self, source: &str, target: &str) -> Result<(), Error> {
        let folder = GhCli::bare_clone(source)?;
        let path = folder.path.to_string_lossy().into_owned();
        let remote = format!("https://github.com/{target}.git");
        run_program(
            "git",
            &[
                "-C",
                &path,
                "push",
                &remote,
                "refs/heads/main:refs/heads/main",
            ],
        )?;
        run_program("git", &["-C", &path, "push", &remote, "--tags"])?;
        Ok(())
    }

    fn history(&mut self, repository: &str) -> Result<String, Error> {
        let folder = GhCli::bare_clone(repository)?;
        local_history(&folder.path)
    }
}

/// Every commit of the clone in `folder` (author, committer, message, patch), then every
/// annotated tag (tagger and message).
pub fn local_history(folder: &Path) -> Result<String, Error> {
    let path = folder.to_string_lossy().into_owned();
    let commits = run_program(
        "git",
        &[
            "-C",
            &path,
            "log",
            "--all",
            "--patch",
            "--format=commit %H%nauthor %an <%ae>%ncommitter %cn <%ce>%n%B",
        ],
    )?;
    let tags = run_program(
        "git",
        &[
            "-C",
            &path,
            "for-each-ref",
            "refs/tags",
            "--format=tag %(refname:short)%0atagger %(taggername) %(taggeremail)%0a%(contents)",
        ],
    )?;
    Ok(format!("{commits}\n{tags}"))
}

fn run_program(program: &str, arguments: &[&str]) -> Result<String, Error> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| Error::Command(format!("cannot start {program}: {error}")))?;
    if !output.status.success() {
        return Err(Error::Command(format!(
            "{program} {} failed: {}",
            arguments.first().unwrap_or(&""),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A temporary folder that is removed when dropped.
struct ScratchFolder {
    path: PathBuf,
}

impl ScratchFolder {
    fn new(repository: &str) -> Result<ScratchFolder, Error> {
        let name = format!(
            "xtask-recreate-{}-{}",
            std::process::id(),
            repository.replace('/', "-")
        );
        let path = std::env::temp_dir().join(name);
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|error| scratch_error(&path, error))?;
        }
        Ok(ScratchFolder { path })
    }
}

fn scratch_error(path: &Path, error: io::Error) -> Error {
    Error::Command(format!("cannot clear {}: {error}", path.display()))
}

impl Drop for ScratchFolder {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.path) {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("cannot remove {}: {error}", self.path.display());
            }
        }
    }
}
