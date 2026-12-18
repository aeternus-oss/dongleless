//! `repo-settings-check`: compares `.github/repo-settings.json` and `.github/labels.yml` with
//! what GitHub has. It only reads; a person applies the files.

use std::collections::BTreeMap;

use crate::gates::GitHub;
use crate::json;

pub const SETTINGS_FILE: &str = ".github/repo-settings.json";
pub const LABELS_FILE: &str = ".github/labels.yml";

/// What `gh api` answers, with a 404, when Dependabot alerts are off.
const ALERTS_DISABLED: &str = "Vulnerability alerts are disabled";

const REPOSITORY_FILTER: &str = r#"(("allow_squash_merge", "allow_merge_commit", "allow_rebase_merge", "squash_merge_commit_title", "squash_merge_commit_message", "delete_branch_on_merge") as $key | "repository.\($key)\t\(.[$key])"), (("secret_scanning", "secret_scanning_push_protection") as $key | "security_and_analysis.\($key)\t\(.security_and_analysis[$key].status)")"#;

/// The settings with an endpoint of their own: key, path under the repository, jq filter.
const ENDPOINTS: [(&str, &str, &str); 4] = [
    (
        "dependabot_security_updates",
        "automated-security-fixes",
        ".enabled",
    ),
    (
        "private_vulnerability_reporting",
        "private-vulnerability-reporting",
        ".enabled",
    ),
    ("immutable_releases", "immutable-releases", ".enabled"),
    (
        "default_workflow_permissions",
        "actions/permissions/workflow",
        ".default_workflow_permissions",
    ),
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub color: String,
    pub description: String,
}

/// The labels of `labels.yml`: a list of `name`, `color` and `description`, one per line.
pub fn parse_labels(text: &str) -> Result<Vec<Label>, String> {
    let mut labels: Vec<Label> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let unexpected = || format!("{LABELS_FILE}: unexpected line {line:?}");
        let (starts_label, field) = match line.strip_prefix("- ") {
            Some(field) => (true, field),
            None => (false, line.strip_prefix("  ").ok_or_else(unexpected)?),
        };
        let (key, value) = field.split_once(':').ok_or_else(unexpected)?;
        if starts_label {
            labels.push(Label::default());
        }
        let label = labels.last_mut().ok_or_else(unexpected)?;
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(value)
            .to_string();
        match key {
            "name" => label.name = value,
            "color" => label.color = value,
            "description" => label.description = value,
            _ => return Err(unexpected()),
        }
    }
    Ok(labels)
}

/// Every difference between the two files and `repository` (`owner/name`), and every read
/// that failed. Empty when GitHub matches.
pub fn check(
    repository: &str,
    settings_text: &str,
    labels_text: &str,
    github: &dyn GitHub,
) -> Vec<String> {
    let mut problems = Vec::new();
    match json::flatten(settings_text) {
        Ok(expected) => check_settings(repository, &expected, github, &mut problems),
        Err(error) => problems.push(format!("{SETTINGS_FILE}: {error}")),
    }
    let labels = parse_labels(labels_text)
        .and_then(|expected| Ok((expected, github_labels(repository, github)?)));
    match labels {
        Ok((expected, actual)) => compare_labels(&expected, actual, &mut problems),
        Err(error) => problems.push(error),
    }
    problems
}

fn check_settings(
    repository: &str,
    expected: &BTreeMap<String, String>,
    github: &dyn GitHub,
    problems: &mut Vec<String>,
) {
    let mut actual = BTreeMap::new();
    let mut unread = Vec::new();
    let base = format!("repos/{repository}");

    match github.api(&[&base, "--jq", REPOSITORY_FILTER]) {
        Ok(lines) => actual.extend(
            lines
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .map(|(key, value)| (key.to_string(), value.to_string())),
        ),
        Err(error) => {
            unread.extend(["repository.", "security_and_analysis."]);
            problems.push(error);
        }
    }
    match github.api(&[&format!("{base}/vulnerability-alerts")]) {
        Ok(_) => {
            actual.insert("dependabot_alerts".to_string(), "true".to_string());
        }
        Err(error) if error.contains(ALERTS_DISABLED) => {
            actual.insert("dependabot_alerts".to_string(), "false".to_string());
        }
        Err(error) => {
            unread.push("dependabot_alerts");
            problems.push(error);
        }
    }
    for (key, path, filter) in ENDPOINTS {
        match github.api(&[&format!("{base}/{path}"), "--jq", filter]) {
            Ok(value) => {
                actual.insert(key.to_string(), value);
            }
            Err(error) => {
                unread.push(key);
                problems.push(error);
            }
        }
    }

    for (key, expected) in expected {
        match actual.get(key) {
            Some(actual) if actual == expected => {}
            Some(actual) => {
                problems.push(format!("{key}: expected {expected}, GitHub has {actual}"))
            }
            None if unread.iter().any(|prefix| key.starts_with(prefix)) => {}
            None => problems.push(format!("{key}: this check does not read it from GitHub")),
        }
    }
}

fn github_labels(repository: &str, github: &dyn GitHub) -> Result<Vec<Label>, String> {
    let lines = github.api(&[
        &format!("repos/{repository}/labels"),
        "--paginate",
        "--jq",
        r#".[] | "\(.name)\t\(.color)\t\(.description // "")""#,
    ])?;
    Ok(lines
        .lines()
        .map(|line| {
            let mut fields = line.splitn(3, '\t').map(str::to_string);
            Label {
                name: fields.next().unwrap_or_default(),
                color: fields.next().unwrap_or_default(),
                description: fields.next().unwrap_or_default(),
            }
        })
        .collect())
}

fn compare_labels(expected: &[Label], actual: Vec<Label>, problems: &mut Vec<String>) {
    let mut actual: BTreeMap<String, Label> = actual
        .into_iter()
        .map(|label| (label.name.clone(), label))
        .collect();
    let mut expected: Vec<&Label> = expected.iter().collect();
    expected.sort_by(|a, b| a.name.cmp(&b.name));
    for label in expected {
        let name = &label.name;
        match actual.remove(name) {
            None => problems.push(format!("label {name:?}: missing on GitHub")),
            Some(found)
                if !found.color.eq_ignore_ascii_case(&label.color)
                    || found.description != label.description =>
            {
                problems.push(format!(
                    "label {name:?}: expected color {} and description {:?}, GitHub has color {} and description {:?}",
                    label.color, label.description, found.color, found.description
                ));
            }
            Some(_) => {}
        }
    }
    for name in actual.keys() {
        problems.push(format!(
            "label {name:?}: on GitHub but not in {LABELS_FILE}"
        ));
    }
}
