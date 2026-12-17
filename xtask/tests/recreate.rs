//! Checks `cargo xtask recreate-repo` against a fake `gh`, and the order of its runbook.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use support::read;
use xtask::recreate::{self, Error, GitHub, Response, Rules, Sleeper};

const SOURCE: &str = "source-owner/source-repo";
const TARGET: &str = "target-owner/target-repo";

/// A `gh` that answers reads from canned data and records every call.
#[derive(Default)]
struct FakeGitHub {
    reads: BTreeMap<String, Value>,
    calls: Vec<(String, String, Option<Value>)>,
    throttled: BTreeMap<String, u32>,
    next_number: u64,
    history: String,
    pushes: Vec<(String, String)>,
    calls_before_push: Vec<usize>,
}

impl FakeGitHub {
    fn with(mut self, path: &str, value: Value) -> Self {
        self.reads.insert(path.to_string(), value);
        self
    }

    fn writes(&self) -> Vec<&(String, String, Option<Value>)> {
        self.calls
            .iter()
            .filter(|(method, _, _)| method != "GET")
            .collect()
    }
}

fn page_of(path: &str) -> u32 {
    path.split(['?', '&'])
        .find_map(|part| part.strip_prefix("page="))
        .map_or(1, |page| page.parse().unwrap())
}

impl GitHub for FakeGitHub {
    fn api(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Response, Error> {
        self.calls
            .push((method.to_string(), path.to_string(), body.cloned()));
        let resource = path.split('?').next().unwrap().to_string();
        if let Some(remaining) = self
            .throttled
            .get_mut(&resource)
            .filter(|_| method != "GET")
        {
            if *remaining > 0 {
                *remaining -= 1;
                return Ok(Response {
                    status: 429,
                    retry_after: Some(7),
                    body: json!({"message": "rate limited"}),
                });
            }
        }
        if method == "GET" {
            let value = match self.reads.get(&resource) {
                Some(Value::Array(_)) if page_of(path) > 1 => json!([]),
                Some(value) => value.clone(),
                None => json!([]),
            };
            let status = if resource.ends_with("/commits") && value == json!([]) {
                409
            } else {
                200
            };
            return Ok(Response {
                status,
                retry_after: None,
                body: value,
            });
        }
        let body = if method == "POST" && resource.ends_with("/issues") {
            self.next_number += 1;
            json!({"number": self.next_number})
        } else {
            json!({})
        };
        Ok(Response {
            status: 201,
            retry_after: None,
            body,
        })
    }

    fn push_history(&mut self, source: &str, target: &str) -> Result<(), Error> {
        self.calls_before_push.push(self.calls.len());
        self.pushes.push((source.to_string(), target.to_string()));
        Ok(())
    }

    fn history(&mut self, _repository: &str) -> Result<String, Error> {
        Ok(self.history.clone())
    }
}

#[derive(Default)]
struct FakeSleeper {
    slept: Vec<Duration>,
}

impl Sleeper for FakeSleeper {
    fn sleep(&mut self, duration: Duration) {
        self.slept.push(duration);
    }
}

fn issue(number: u64, title: &str, body: &str) -> Value {
    json!({
        "number": number,
        "title": title,
        "body": body,
        "state": "open",
        "state_reason": null,
        "labels": [],
        "comments": 0,
    })
}

fn source_repository() -> FakeGitHub {
    let mut closed = issue(1, "First bug by Sample Person", "Reported by Sample Person");
    closed["state"] = json!("closed");
    closed["state_reason"] = json!("completed");
    closed["labels"] = json!([{"name": "bug"}]);
    closed["comments"] = json!(1);
    let mut pull = issue(2, "Bump a dependency", "Dependabot update");
    pull["pull_request"] = json!({"merged_at": "2026-01-01T00:00:00Z"});
    pull["state"] = json!("closed");
    pull["user"] = json!({"login": "dependabot[bot]"});
    let fourth = issue(4, "Later issue", "Nothing to rewrite");
    FakeGitHub::default()
        .with(
            &format!("repos/{SOURCE}/issues"),
            json!([fourth, pull, closed]),
        )
        .with(
            &format!("repos/{SOURCE}/issues/1/comments"),
            json!([{"body": "Thanks, sample.person"}]),
        )
        .with(
            &format!("repos/{SOURCE}/pulls/2/reviews"),
            json!([
                {"state": "APPROVED", "body": "Looks good, sample.person", "submitted_at": "2026-01-02T00:00:00Z"},
                {"state": "COMMENTED", "body": "", "submitted_at": "2026-01-03T00:00:00Z"},
            ]),
        )
        .with(
            &format!("repos/{SOURCE}/pulls/2/comments"),
            json!([{"path": "src/main.rs", "line": 3, "body": "Nit from Sample Person", "created_at": "2026-01-01T12:00:00Z"}]),
        )
        .with(
            &format!("repos/{SOURCE}/labels"),
            json!([{"name": "bug", "color": "d73a4a", "description": "Broken"}]),
        )
        .with(
            &format!("repos/{SOURCE}/releases"),
            json!([
                {"tag_name": "v0.2.0", "name": "v0.2.0", "body": "By Sample Person", "draft": false, "prerelease": false},
                {"tag_name": "v0.1.0", "name": "v0.1.0", "body": "First", "draft": false, "prerelease": true},
            ]),
        )
        .with(&format!("repos/{TARGET}/issues"), json!([]))
        .with(&format!("repos/{TARGET}/releases"), json!([]))
        .with(&format!("repos/{TARGET}/commits"), json!([]))
        .with(&format!("repos/{TARGET}/labels"), json!([{"name": "bug"}]))
}

const RULES: &str = "# identity rules\nSample Person => the maintainer\nsample.person => maintainer\nsecret-handle\n";

struct RulesFile {
    _folder: tempfile::TempDir,
    path: PathBuf,
}

fn rules_file(text: &str) -> RulesFile {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("rules.txt");
    fs::write(&path, text).unwrap();
    RulesFile {
        _folder: folder,
        path,
    }
}

struct Outcome {
    code: u8,
    out: String,
    err: String,
}

fn run(arguments: &[&str], github: &mut FakeGitHub, sleeper: &mut FakeSleeper) -> Outcome {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = recreate::run(arguments, github, sleeper, &mut out, &mut err);
    Outcome {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn copy(github: &mut FakeGitHub, dry_run: bool) -> (Outcome, FakeSleeper) {
    let rules = rules_file(RULES);
    let path = rules.path.to_str().unwrap();
    let mut arguments = vec!["--source", SOURCE, "--target", TARGET, "--rules", path];
    if dry_run {
        arguments.push("--dry-run");
    }
    let mut sleeper = FakeSleeper::default();
    let outcome = run(&arguments, github, &mut sleeper);
    (outcome, sleeper)
}

#[test]
fn the_dry_run_lists_creations_in_number_order_and_writes_nothing() {
    let mut github = source_repository();
    let (outcome, _) = copy(&mut github, true);
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(github.writes().is_empty(), "{:?}", github.writes());
    assert!(github.pushes.is_empty());
    let numbers: Vec<&str> = outcome
        .out
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter(|word| word.starts_with('#'))
        .collect();
    assert_eq!(numbers, ["#1", "#2", "#3", "#4"], "{}", outcome.out);
    let label = outcome.out.find("label").unwrap();
    let first = outcome.out.find("#1").unwrap();
    let push = outcome.out.find("push").unwrap();
    let release = outcome.out.find("release v0.1.0").unwrap();
    assert!(
        label < first && first < push && push < release,
        "{}",
        outcome.out
    );
    assert!(release < outcome.out.find("release v0.2.0").unwrap());
}

#[test]
fn a_non_empty_target_is_refused_with_exit_code_2() {
    for (resource, value) in [
        ("issues", json!([issue(1, "Existing", "")])),
        ("releases", json!([{"tag_name": "v1"}])),
        ("commits", json!([{"sha": "abc"}])),
    ] {
        let mut github = source_repository().with(&format!("repos/{TARGET}/{resource}"), value);
        let (outcome, _) = copy(&mut github, false);
        assert_eq!(outcome.code, 2, "{resource}: {}", outcome.err);
        assert!(github.writes().is_empty());
        assert!(outcome.err.contains("not empty"), "{}", outcome.err);
    }
}

#[test]
fn the_copy_recreates_every_number_with_its_state_and_comments() {
    let mut github = source_repository();
    let (outcome, _) = copy(&mut github, false);
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let writes = github.writes();
    let label = writes
        .iter()
        .position(|(method, path, _)| method == "PATCH" && path.ends_with("/labels/bug"))
        .unwrap();
    let created: Vec<&Value> = writes
        .iter()
        .filter(|(method, path, _)| method == "POST" && path == &format!("repos/{TARGET}/issues"))
        .map(|(_, _, body)| body.as_ref().unwrap())
        .collect();
    assert_eq!(created.len(), 4);
    assert!(label < writes.iter().position(|(m, _, _)| m == "POST").unwrap());
    let first_body = created[0]["body"].as_str().unwrap();
    assert!(
        first_body.lines().next().unwrap().contains("#1"),
        "{first_body}"
    );
    assert!(first_body.contains("Migrated"));
    assert_eq!(created[0]["labels"], json!(["bug"]));
    assert!(created[1]["body"]
        .as_str()
        .unwrap()
        .starts_with("_Migrated from pull request #2"));
    let closes: Vec<(&str, &Value)> = writes
        .iter()
        .filter(|(method, _, _)| method == "PATCH")
        .filter_map(|(_, path, body)| {
            path.strip_prefix(&format!("repos/{TARGET}/issues/"))
                .map(|n| (n, body.as_ref().unwrap()))
        })
        .collect();
    assert_eq!(
        closes,
        [
            (
                "1",
                &json!({"state": "closed", "state_reason": "completed"})
            ),
            (
                "2",
                &json!({"state": "closed", "state_reason": "completed"})
            ),
            (
                "3",
                &json!({"state": "closed", "state_reason": "not_planned"})
            ),
        ]
    );
    assert!(writes.iter().any(|(method, path, body)| method == "POST"
        && path.ends_with("/issues/1/comments")
        && body.as_ref().unwrap()["body"] == "Thanks, maintainer"));
    assert_eq!(github.pushes, [(SOURCE.to_string(), TARGET.to_string())]);
    let pull_comments: Vec<&str> = writes
        .iter()
        .filter(|(method, path, _)| method == "POST" && path.ends_with("/issues/2/comments"))
        .map(|(_, _, body)| body.as_ref().unwrap()["body"].as_str().unwrap())
        .collect();
    assert_eq!(pull_comments.len(), 2, "{pull_comments:?}");
    assert!(
        pull_comments[0].contains("`src/main.rs`"),
        "{pull_comments:?}"
    );
    assert!(pull_comments[0].contains("Nit from the maintainer"));
    assert!(pull_comments[1].contains("approved"), "{pull_comments:?}");
    assert!(pull_comments[1].contains("Looks good, maintainer"));
    let releases: Vec<&Value> = writes
        .iter()
        .filter(|(_, path, _)| path.ends_with("/releases"))
        .map(|(_, _, body)| body.as_ref().unwrap())
        .collect();
    assert_eq!(releases[0]["tag_name"], "v0.1.0");
    assert_eq!(releases[1]["body"], "By the maintainer");
}

#[test]
fn actions_are_disabled_on_the_target_before_anything_is_written() {
    let mut github = source_repository();
    let (outcome, _) = copy(&mut github, false);
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let first_write = github
        .calls
        .iter()
        .position(|(method, _, _)| method != "GET")
        .unwrap();
    let (method, path, body) = &github.calls[first_write];
    assert_eq!(method, "PUT");
    assert_eq!(path, &format!("repos/{TARGET}/actions/permissions"));
    assert_eq!(body.as_ref().unwrap(), &json!({"enabled": false}));
    assert!(github.calls_before_push[0] > first_write);
}

#[test]
fn closed_unmerged_pull_requests_and_reopened_issues_keep_their_state() {
    let mut unmerged = issue(1, "Rejected change", "");
    unmerged["pull_request"] = json!({"merged_at": null});
    unmerged["state"] = json!("closed");
    let mut reopened = issue(2, "Came back", "");
    reopened["state_reason"] = json!("reopened");
    let mut github = source_repository().with(
        &format!("repos/{SOURCE}/issues"),
        json!([reopened, unmerged]),
    );
    let (outcome, _) = copy(&mut github, false);
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let issue_patches: Vec<(&String, &Value)> = github
        .writes()
        .into_iter()
        .filter(|(method, path, _)| method == "PATCH" && path.contains("/issues/"))
        .map(|(_, path, body)| (path, body.as_ref().unwrap()))
        .collect();
    assert_eq!(
        issue_patches,
        [(
            &format!("repos/{TARGET}/issues/1"),
            &json!({"state": "closed", "state_reason": "not_planned"})
        )]
    );
    let written = serde_json::to_string(&github.writes()).unwrap();
    assert!(!written.contains("reopened"), "{written}");
}

#[test]
fn rewrite_rules_apply_to_titles_bodies_and_comments() {
    let mut github = source_repository();
    copy(&mut github, false);
    let written = serde_json::to_string(&github.writes()).unwrap();
    assert!(!written.contains("Sample Person"), "{written}");
    assert!(!written.contains("sample.person"), "{written}");
    assert!(written.contains("First bug by the maintainer"));
    assert!(written.contains("Reported by the maintainer"));
}

#[test]
fn the_copy_writes_about_once_per_second() {
    let mut github = source_repository();
    let (_, sleeper) = copy(&mut github, false);
    let writes = github.writes().len();
    let pauses = sleeper
        .slept
        .iter()
        .filter(|duration| **duration == Duration::from_secs(1))
        .count();
    assert_eq!(pauses, writes);
}

#[test]
fn a_throttled_write_is_retried_after_the_retry_after_delay() {
    let mut github = source_repository();
    github.throttled.insert(format!("repos/{TARGET}/issues"), 2);
    let (outcome, sleeper) = copy(&mut github, false);
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let waits = sleeper
        .slept
        .iter()
        .filter(|duration| **duration == Duration::from_secs(7))
        .count();
    assert_eq!(waits, 2);
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    let mut github = FakeGitHub::default();
    let outcome = run(&["--bogus"], &mut github, &mut FakeSleeper::default());
    assert_eq!(outcome.code, 2);
    assert!(github.calls.is_empty());
}

fn audited_repository(issue_body: &str, history: &str) -> FakeGitHub {
    let mut github = FakeGitHub::default()
        .with(
            &format!("repos/{TARGET}/issues"),
            json!([issue(1, "Clean title", issue_body)]),
        )
        .with(&format!("repos/{TARGET}/issues/comments"), json!([]))
        .with(&format!("repos/{TARGET}/pulls/comments"), json!([]))
        .with(&format!("repos/{TARGET}/releases"), json!([]));
    github.history = history.to_string();
    github
}

fn audit(github: &mut FakeGitHub) -> Outcome {
    let rules = rules_file(RULES);
    let arguments = [
        "--audit",
        "--rules",
        rules.path.to_str().unwrap(),
        "--target",
        TARGET,
    ];
    run(&arguments, github, &mut FakeSleeper::default())
}

#[test]
fn the_audit_exits_0_with_no_hits() {
    let mut github = audited_repository("All clear", "commit abc\nauthor the maintainer\n");
    let outcome = audit(&mut github);
    assert_eq!(outcome.code, 0, "{}{}", outcome.out, outcome.err);
    assert!(github.writes().is_empty());
}

#[test]
fn the_audit_exits_1_with_hits_in_issues_or_history() {
    let mut github = audited_repository("Ping SECRET-HANDLE", "");
    let outcome = audit(&mut github);
    assert_eq!(outcome.code, 1);
    assert!(outcome.out.contains("issue #1"), "{}", outcome.out);
    let mut github = audited_repository("", "commit abc\nauthor Sample Person\n");
    let outcome = audit(&mut github);
    assert_eq!(outcome.code, 1);
    assert!(outcome.out.contains("history line 2"), "{}", outcome.out);
}

#[test]
fn the_audit_checks_the_authors_of_issues_comments_reviews_and_releases() {
    let author = json!({"login": "secret-handle"});
    let mut authored = issue(1, "Clean title", "Clean body");
    authored["user"] = author.clone();
    let mut pull = issue(2, "Clean pull request", "Clean body");
    pull["pull_request"] = json!({"merged_at": null});
    let cases = [
        (
            format!("repos/{TARGET}/issues"),
            json!([authored]),
            "issue #1",
        ),
        (
            format!("repos/{TARGET}/issues/comments"),
            json!([{"id": 9, "body": "Clean", "user": author}]),
            "comment 9",
        ),
        (
            format!("repos/{TARGET}/releases"),
            json!([{"tag_name": "v1", "name": "v1", "body": "Clean", "author": author}]),
            "release v1",
        ),
        (
            format!("repos/{TARGET}/pulls/2/reviews"),
            json!([{"id": 4, "body": "", "user": author}]),
            "review 4",
        ),
    ];
    for (path, value, location) in cases {
        let mut github = audited_repository("Clean", "")
            .with(&format!("repos/{TARGET}/issues"), json!([pull.clone()]))
            .with(&path, value);
        let outcome = audit(&mut github);
        assert_eq!(outcome.code, 1, "{location}: {}", outcome.out);
        assert!(outcome.out.contains(location), "{}", outcome.out);
    }
}

#[test]
fn the_audit_checks_label_names_and_descriptions() {
    let mut github = audited_repository("Clean", "").with(
        &format!("repos/{TARGET}/labels"),
        json!([{"name": "triage", "description": "Ask Sample Person"}]),
    );
    let outcome = audit(&mut github);
    assert_eq!(outcome.code, 1);
    assert!(outcome.out.contains("label triage"), "{}", outcome.out);
}

fn git(folder: &std::path::Path, arguments: &[&str]) {
    let status = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Sample Person",
            "-c",
            "user.email=sample.person.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
        ])
        .args(arguments)
        .current_dir(folder)
        .status()
        .expect("git starts");
    assert!(status.success(), "git {arguments:?}");
}

#[test]
fn the_history_includes_annotated_tags() {
    let folder = tempfile::tempdir().unwrap();
    git(folder.path(), &["init", "--quiet"]);
    git(
        folder.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "Start"],
    );
    git(
        folder.path(),
        &["tag", "-a", "v0.1.0", "-m", "Tagged by secret-handle"],
    );
    let history = recreate::local_history(folder.path()).unwrap();
    assert!(history.contains("tag v0.1.0"), "{history}");
    assert!(
        history.contains("tagger Sample Person <sample.person.invalid>"),
        "{history}"
    );
    assert!(history.contains("Tagged by secret-handle"), "{history}");
    assert!(history.contains("author Sample Person"), "{history}");
}

#[test]
fn the_rules_file_rejects_an_empty_pattern() {
    assert!(Rules::parse(" => nobody").is_err());
    let rules = Rules::parse(RULES).unwrap();
    assert_eq!(
        rules.rewrite("Sample Person and sample.person"),
        "the maintainer and maintainer"
    );
}

#[test]
fn the_gh_include_output_is_parsed() {
    let output = "HTTP/2.0 429 Too Many Requests\r\nRetry-After: 30\r\nContent-Type: application/json\r\n\r\n{\"message\":\"slow\"}";
    let response = recreate::parse_include_output(output).unwrap();
    assert_eq!(response.status, 429);
    assert_eq!(response.retry_after, Some(30));
    assert_eq!(response.body["message"], "slow");
}

#[test]
fn the_runbook_lists_the_human_steps_in_order() {
    let runbook = read("docs/recreate.md");
    let steps = [
        "gh api user",
        "cargo xtask recreate-repo --source",
        "cargo xtask recreate-repo --audit",
        "fresh empty repository",
        "dongleless-old",
        "to `dongleless`",
        "secrets and variables",
        "Dependabot",
        "GitHub App installations",
        "private vulnerability reporting",
        "git remote -v",
        "Delete the old repository",
    ];
    let mut previous = 0;
    for step in steps {
        let position = runbook[previous..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} is missing or out of order"));
        previous += position + step.len();
    }
    assert!(runbook.contains("explicit confirmation"));
    assert!(runbook.contains("project account"));
    assert!(!runbook.contains("Fix every hit"));
    let audit = runbook.find("cargo xtask recreate-repo --audit").unwrap();
    let enable = runbook
        .find("Re-enable Actions")
        .expect("Re-enable Actions step");
    assert!(enable > audit);
}

#[test]
fn the_recreation_files_contain_no_email_address() {
    let at = char::from(64);
    for file in [
        "xtask/src/recreate.rs",
        "xtask/tests/recreate.rs",
        "docs/recreate.md",
    ] {
        let text = read(file);
        assert!(!text.contains(at), "{file} contains an address sign");
    }
}
