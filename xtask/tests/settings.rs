//! Checks the repository settings and labels kept as code, and `repo-settings-check`, which
//! compares them with GitHub.

mod support;

use std::cell::RefCell;
use std::collections::BTreeSet;

use support::read;
use xtask::gates::GitHub;
use xtask::repository_root;
use xtask::settings::{self, Label};

const SETTINGS: &str = r#"{
  "repository": { "delete_branch_on_merge": true },
  "dependabot_alerts": true,
  "immutable_releases": true
}"#;

const LABELS: &str = "# comment
- name: \"bug\"
  color: \"d73a4a\"
  description: \"Something isn't working\"
- name: \"Priority: High\"
  color: \"d93f0b\"
  description: \"\"
";

const GITHUB_LABELS: &str = "bug\tD73A4A\tSomething isn't working\nPriority: High\td93f0b\t";

struct FakeGitHub {
    repository: &'static str,
    alerts: Result<&'static str, &'static str>,
    immutable: Result<&'static str, &'static str>,
    labels: &'static str,
    calls: RefCell<Vec<String>>,
}

impl Default for FakeGitHub {
    fn default() -> Self {
        Self {
            repository: "repository.delete_branch_on_merge\ttrue",
            alerts: Ok(""),
            immutable: Ok("true"),
            labels: GITHUB_LABELS,
            calls: RefCell::default(),
        }
    }
}

impl GitHub for FakeGitHub {
    fn api(&self, arguments: &[&str]) -> Result<String, String> {
        self.calls.borrow_mut().push(arguments.join(" "));
        let path = arguments[0];
        let answer = match path.strip_prefix("repos/owner/name").unwrap_or(path) {
            "" => Ok(self.repository),
            "/vulnerability-alerts" => self.alerts,
            "/immutable-releases" => self.immutable,
            "/automated-security-fixes" | "/private-vulnerability-reporting" => Ok("true"),
            "/actions/permissions/workflow" => Ok("read"),
            "/labels" => Ok(self.labels),
            other => Err(other),
        };
        answer.map(str::to_string).map_err(str::to_string)
    }
}

fn check(github: &FakeGitHub) -> Vec<String> {
    settings::check("owner/name", SETTINGS, LABELS, github)
}

#[test]
fn matching_settings_report_nothing_and_only_read() {
    let github = FakeGitHub::default();
    assert_eq!(check(&github), Vec::<String>::new());
    for call in github.calls.borrow().iter() {
        for writing in ["--method", "-X ", "-f ", "-F ", "--input"] {
            assert!(!call.contains(writing), "{call} could write");
        }
    }
}

#[test]
fn immutable_releases_off_is_reported() {
    let problems = check(&FakeGitHub {
        immutable: Ok("false"),
        ..FakeGitHub::default()
    });
    assert_eq!(
        problems,
        ["immutable_releases: expected true, GitHub has false"]
    );
}

#[test]
fn disabled_vulnerability_alerts_are_drift_and_other_errors_are_errors() {
    let disabled = check(&FakeGitHub {
        alerts: Err("gh: Vulnerability alerts are disabled. (HTTP 404)"),
        ..FakeGitHub::default()
    });
    assert_eq!(
        disabled,
        ["dependabot_alerts: expected true, GitHub has false"]
    );

    let denied = check(&FakeGitHub {
        alerts: Err("gh: Not Found (HTTP 404)"),
        ..FakeGitHub::default()
    });
    assert_eq!(denied, ["gh: Not Found (HTTP 404)"]);
}

#[test]
fn a_setting_the_check_cannot_read_is_reported() {
    let problems = settings::check(
        "owner/name",
        r#"{ "has_wiki": false }"#,
        LABELS,
        &FakeGitHub::default(),
    );
    assert_eq!(
        problems,
        ["has_wiki: this check does not read it from GitHub"]
    );
}

#[test]
fn label_drift_is_reported() {
    let problems = check(&FakeGitHub {
        labels: "bug\t000000\tSomething isn't working\nstray\tffffff\t",
        ..FakeGitHub::default()
    });
    assert_eq!(
        problems,
        [
            "label \"Priority: High\": missing on GitHub",
            "label \"bug\": expected color d73a4a and description \"Something isn't working\", \
             GitHub has color 000000 and description \"Something isn't working\"",
            "label \"stray\": on GitHub but not in .github/labels.yml",
        ]
    );
}

#[test]
fn the_settings_file_holds_what_the_spec_asks_for() {
    let values = xtask::json::flatten(&read(settings::SETTINGS_FILE)).unwrap();
    for (key, expected) in [
        ("repository.allow_squash_merge", "true"),
        ("repository.allow_merge_commit", "false"),
        ("repository.allow_rebase_merge", "false"),
        ("repository.squash_merge_commit_title", "PR_TITLE"),
        ("repository.squash_merge_commit_message", "PR_BODY"),
        ("repository.delete_branch_on_merge", "true"),
        ("security_and_analysis.secret_scanning", "enabled"),
        (
            "security_and_analysis.secret_scanning_push_protection",
            "enabled",
        ),
        ("dependabot_alerts", "true"),
        ("dependabot_security_updates", "true"),
        ("private_vulnerability_reporting", "true"),
        ("immutable_releases", "true"),
        ("default_workflow_permissions", "read"),
    ] {
        assert_eq!(values.get(key).map(String::as_str), Some(expected), "{key}");
    }
}

fn defined_labels() -> Vec<Label> {
    settings::parse_labels(&read(settings::LABELS_FILE)).unwrap()
}

fn assert_defined(source: &str, used: impl IntoIterator<Item = String>) {
    let defined: BTreeSet<String> = defined_labels().into_iter().map(|l| l.name).collect();
    for label in used {
        assert!(
            defined.contains(&label),
            "{source} uses label {label:?}, which {} does not define",
            settings::LABELS_FILE
        );
    }
}

#[test]
fn labels_have_unique_names_and_hex_colors() {
    let mut names = BTreeSet::new();
    for label in defined_labels() {
        assert!(names.insert(label.name.to_lowercase()), "{}", label.name);
        assert!(
            label.color.len() == 6 && label.color.chars().all(|c| c.is_ascii_hexdigit()),
            "{}: {}",
            label.name,
            label.color
        );
    }
}

#[test]
fn labels_used_by_emet_and_triage_are_defined() {
    let config = xtask::json::flatten(&read("emet.config.json")).unwrap();
    let used: Vec<String> = config
        .into_iter()
        .filter(|(key, _)| {
            key.starts_with("tracker.github.priorityLabels.")
                || key.starts_with("tracker.github.stateLabels.")
                || key == "tracker.readyLabel"
        })
        .map(|(_, label)| label)
        .collect();
    assert_eq!(used.len(), 8, "{used:?}");
    assert_defined("emet.config.json", used);

    let triage: Vec<String> = read("docs/agents/triage-labels.md")
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`'))
        .map(|(label, _)| label.to_string())
        .collect();
    assert_eq!(triage.len(), 5, "{triage:?}");
    assert_defined("docs/agents/triage-labels.md", triage);
}

/// The labels of an issue form, written as `labels: [a, b]`, `labels: a, b` or a block list.
fn form_labels(form: &str) -> Vec<String> {
    let mut lines = form.lines().peekable();
    let mut labels = Vec::new();
    while let Some(line) = lines.next() {
        let Some(inline) = line.strip_prefix("labels:") else {
            continue;
        };
        let inline = inline.trim().trim_start_matches('[').trim_end_matches(']');
        labels.extend(inline.split(',').map(str::to_string));
        while let Some(item) = lines.peek().and_then(|next| next.trim().strip_prefix("- ")) {
            labels.push(item.to_string());
            lines.next();
        }
    }
    labels
        .iter()
        .map(|label| label.trim().trim_matches(['"', '\'']).to_string())
        .filter(|label| !label.is_empty())
        .collect()
}

#[test]
fn form_labels_reads_every_list_style() {
    assert_eq!(form_labels("labels: [\"bug\", 'a b']"), ["bug", "a b"]);
    assert_eq!(
        form_labels("name: x\nlabels:\n  - bug\n  - \"c\"\nbody:\n  - type: input"),
        ["bug", "c"]
    );
}

#[test]
fn labels_used_by_issue_forms_are_defined() {
    let Ok(folder) = std::fs::read_dir(repository_root().join(".github/ISSUE_TEMPLATE")) else {
        return;
    };
    for entry in folder {
        let path = entry.unwrap().path();
        let form = std::fs::read_to_string(&path).unwrap();
        assert_defined(&path.display().to_string(), form_labels(&form));
    }
}
