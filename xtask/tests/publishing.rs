//! Checks the files that make the repository ready to publish: the code signing policy, the
//! security policy, the `main` ruleset, the secret scan and the publishing runbook.

mod support;

use std::collections::BTreeSet;

use support::{all_workflows, collapse_whitespace, read};

const READMES: [&str; 2] = ["README.md", "README.es.md"];
const POLICY_HEADING: &str = "## Code signing policy";
const ENGLISH_PRIVACY: &str = "Dongleless collects no data; it only talks to Lovense Connect on 127.0.0.1 and to GitHub to check for and download updates.";
const SPANISH_PRIVACY: &str = "Dongleless no recopila ningún dato; solo se comunica con Lovense Connect en 127.0.0.1 y con GitHub para buscar y descargar actualizaciones.";
const STABLE_CHECKS: [&str; 1] = ["CI passed"];

/// The text of a `## <heading>` section up to the next `## ` heading.
fn section(markdown: &str, heading: &str) -> String {
    let mut lines = markdown.lines().skip_while(|line| *line != heading);
    assert!(lines.next().is_some(), "{heading} is missing");
    lines
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sentences(text: &str) -> Vec<String> {
    collapse_whitespace(text)
        .split_inclusive(['.', '!', '?'])
        .map(|sentence| sentence.trim().to_string())
        .filter(|sentence| !sentence.is_empty())
        .collect()
}

fn mentions_a_signature(sentence: &str) -> bool {
    sentence
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| {
            ["signed", "signing", "signer"].contains(&word)
                || word.starts_with("signature")
                || word.starts_with("firm")
        })
}

fn is_negated(sentence: &str) -> bool {
    let lower = format!(" {} ", sentence.to_lowercase());
    [
        " not ",
        " no ",
        " none ",
        " never ",
        " ninguna ",
        " nunca ",
        " sin ",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// Every name a job reports as its check: its `name:` value, or its id when it has none.
fn job_check_names(workflow: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut in_jobs = false;
    let mut current: Option<(String, Option<String>)> = None;
    for line in workflow.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            in_jobs = line == "jobs:";
            continue;
        }
        if !in_jobs {
            continue;
        }
        let is_job_header = line.starts_with("  ")
            && line[2..].chars().next().is_some_and(|c| !c.is_whitespace())
            && line.ends_with(':');
        if is_job_header {
            if let Some((id, name)) = current.take() {
                names.insert(name.unwrap_or(id));
            }
            current = Some((line.trim().trim_end_matches(':').to_string(), None));
        } else if let Some(value) = line.strip_prefix("    name: ")
            && let Some((_, name)) = current.as_mut()
        {
            *name = Some(value.trim().trim_matches('"').to_string());
        }
    }
    if let Some((id, name)) = current {
        names.insert(name.unwrap_or(id));
    }
    names
}

/// The quoted value of every `"<key>": "<value>"` pair in a JSON text.
fn json_string_values(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\":");
    json.match_indices(&needle)
        .map(|(index, _)| {
            let rest = json[index + needle.len()..].trim_start();
            let rest = rest.strip_prefix('"').expect("a string value");
            rest[..rest.find('"').expect("a closing quote")].to_string()
        })
        .collect()
}

fn ruleset() -> String {
    read(".github/rulesets/main.json")
}

#[test]
fn each_readme_has_the_code_signing_policy_and_the_privacy_sentence() {
    for (readme, privacy) in READMES.iter().zip([ENGLISH_PRIVACY, SPANISH_PRIVACY]) {
        let text = read(readme);
        assert!(text.lines().any(|line| line == POLICY_HEADING), "{readme}");
        let policy = collapse_whitespace(&section(&text, POLICY_HEADING));
        assert!(policy.contains(privacy), "{readme}");
    }
}

#[test]
fn the_english_policy_names_the_maintainer_in_every_role() {
    let policy = section(&read("README.md"), POLICY_HEADING).to_lowercase();
    for role in ["author", "reviewer", "approver", "maintainer"] {
        assert!(policy.contains(role), "{role}");
    }
}

#[test]
fn the_spanish_policy_names_the_maintainer_in_every_role() {
    let policy = section(&read("README.es.md"), POLICY_HEADING).to_lowercase();
    for role in ["autor", "revisor", "aprobador", "mantenedor"] {
        assert!(policy.contains(role), "{role}");
    }
}

#[test]
fn no_readme_sentence_promises_or_credits_a_signature() {
    for readme in READMES {
        let text = read(readme);
        let prose: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        for sentence in sentences(&prose.join("\n")) {
            if mentions_a_signature(&sentence) {
                assert!(is_negated(&sentence), "{readme}: {sentence}");
            }
        }
    }
}

#[test]
fn a_signature_sentence_without_a_negation_is_caught() {
    assert!(mentions_a_signature(
        "Releases are signed by the maintainer."
    ));
    assert!(!is_negated("Releases are signed by the maintainer."));
    assert!(is_negated("The installer is not code-signed."));
    assert!(!mentions_a_signature("Dongleless starts when you sign in."));
    assert!(!mentions_a_signature("Regenéralo y confirma los dos."));
    assert!(mentions_a_signature(
        "El instalador no tiene firma de código."
    ));
}

#[test]
fn security_policy_points_to_private_reporting_and_lists_no_email() {
    let security = read("SECURITY.md");
    assert!(!security.contains('@'));
    assert!(security.contains("security/advisories/new"));
    assert!(
        security
            .to_lowercase()
            .contains("private vulnerability reporting")
    );
}

#[test]
fn the_ruleset_protects_main() {
    let ruleset = ruleset();
    let flat = collapse_whitespace(&ruleset);
    assert!(flat.contains("\"target\": \"branch\""));
    assert!(flat.contains("\"enforcement\": \"active\""));
    assert!(flat.contains("\"include\": [\"refs/heads/main\"]"));
    let types: BTreeSet<String> = json_string_values(&ruleset, "type").into_iter().collect();
    for rule in [
        "pull_request",
        "required_status_checks",
        "non_fast_forward",
        "deletion",
    ] {
        assert!(types.contains(rule), "{rule}");
    }
    assert!(flat.contains("\"bypass_actors\": []"));
}

#[test]
fn every_required_check_is_the_name_of_a_workflow_job() {
    let jobs: BTreeSet<String> = all_workflows()
        .values()
        .flat_map(|workflow| job_check_names(workflow))
        .collect();
    let checks = json_string_values(&ruleset(), "context");
    assert_eq!(checks, STABLE_CHECKS);
    for check in checks {
        assert!(jobs.contains(&check), "{check} is not a job: {jobs:?}");
    }
}

#[test]
fn job_check_names_prefer_the_name_over_the_id() {
    let workflow = "on: push\njobs:\n  first:\n    name: one\n    steps:\n      - name: step\n  second:\n    runs-on: x\n";
    let names: Vec<String> = job_check_names(workflow).into_iter().collect();
    assert_eq!(names, ["one", "second"]);
}

#[test]
fn the_secret_scan_reads_the_full_history_on_every_push_and_pull_request() {
    let workflow = read(".github/workflows/secrets.yml");
    let flat = collapse_whitespace(&workflow);
    assert!(flat.contains("on: workflow_call:"));
    let build = collapse_whitespace(&read(".github/workflows/build.yml"));
    assert!(build.contains("on: pull_request: push: branches: [main]"));
    assert!(build.contains("secrets: name: secrets uses: $/.github/workflows/secrets.yml"));
    assert!(workflow.contains("fetch-depth: 0"));
    assert!(workflow.contains("gitleaks git"));
    assert!(workflow.contains("sha256sum -c"));
    assert!(job_check_names(&workflow).contains("secrets"));
}

#[test]
fn the_runbook_lists_the_human_steps_in_order() {
    let runbook = collapse_whitespace(&read("docs/publishing.md"));
    let steps = [
        "--visibility public",
        "gh api --method POST repos/aeternus-oss/dongleless/rulesets --input .github/rulesets/main.json",
        "repos/aeternus-oss/dongleless/private-vulnerability-reporting",
    ];
    let mut from = 0;
    for step in steps {
        let found = runbook[from..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} is missing or out of order"));
        from += found + step.len();
    }
    assert!(!runbook.contains('@'));
    assert!(!runbook.contains("recreate-repo"));
}
