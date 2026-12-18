//! Invariants every workflow and the `main` ruleset keep: the one required check exists and
//! aggregates every CI job, actions are pinned to a full SHA, every job has a timeout, no
//! checkout keeps credentials and Linux jobs run harden-runner first.

mod support;

use std::collections::BTreeSet;

use support::{all_workflows, collapse_whitespace, read, workflow};

const REQUIRED_CHECK: &str = "CI passed";
const AGGREGATE_JOB: &str = "ci-passed";
const HARDEN_RUNNER: &str = "step-security/harden-runner@";

/// A top-level job: its id, its check name (`name:` or the id) and its body.
struct Job {
    id: String,
    name: String,
    body: String,
}

/// Every job under `jobs:`, in file order.
fn jobs(workflow: &str) -> Vec<Job> {
    let mut lines = workflow.lines().skip_while(|line| *line != "jobs:");
    assert!(lines.next().is_some(), "the workflow has no jobs:");
    let mut found: Vec<Job> = Vec::new();
    for line in lines {
        let is_header = line.starts_with("  ")
            && !line[2..].starts_with(' ')
            && !line[2..].starts_with('#')
            && line.ends_with(':');
        if is_header {
            let id = line.trim().trim_end_matches(':').to_string();
            found.push(Job {
                name: id.clone(),
                id,
                body: String::new(),
            });
        } else if let Some(job) = found.last_mut() {
            if let Some(name) = line.strip_prefix("    name: ") {
                job.name = name.trim().trim_matches('"').to_string();
            }
            job.body.push_str(line);
            job.body.push('\n');
        }
    }
    found
}

/// The quoted values of every `"<key>": "..."` pair in a JSON text.
fn json_string_values(json: &str, key: &str) -> Vec<String> {
    let marker = format!("\"{key}\":");
    json.split(&marker)
        .skip(1)
        .filter_map(|rest| {
            let rest = rest.trim_start().strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_string())
        })
        .collect()
}

/// The quoted strings of the `"<key>": [ ... ]` array in a JSON text.
fn json_string_array(json: &str, key: &str) -> Vec<String> {
    let marker = format!("\"{key}\":");
    let (_, rest) = json
        .split_once(&marker)
        .unwrap_or_else(|| panic!("no {key} array"));
    let (array, _) = rest
        .trim_start()
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .unwrap_or_else(|| panic!("{key} is not an array"));
    array
        .split(',')
        .map(|value| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

/// The ids in a job's `needs: [a, b]`.
fn needs(job: &Job) -> Vec<String> {
    let line = job
        .body
        .lines()
        .find_map(|line| line.strip_prefix("    needs: "))
        .unwrap_or_else(|| panic!("{} has no needs", job.id));
    line.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect()
}

/// A job that calls a reusable workflow has no steps of its own.
fn calls_a_reusable_workflow(job: &Job) -> bool {
    job.body.lines().any(|line| line.starts_with("    uses: "))
}

/// A job that only runs for release tags is not part of CI.
fn runs_only_for_release_tags(job: &Job) -> bool {
    job.body.lines().any(|line| {
        line.starts_with("    if: ") && line.contains("startsWith(github.ref, 'refs/tags/v')")
    })
}

/// The check names of every job in every workflow.
fn check_names() -> BTreeSet<String> {
    all_workflows()
        .values()
        .flat_map(|workflow| jobs(workflow))
        .map(|job| job.name)
        .collect()
}

/// The check names the ruleset requires that no workflow job defines.
fn missing_checks(ruleset: &str, names: &BTreeSet<String>) -> Vec<String> {
    json_string_values(ruleset, "context")
        .into_iter()
        .filter(|check| !names.contains(check))
        .collect()
}

fn ruleset() -> String {
    read(".github/rulesets/main.json")
}

#[test]
fn the_job_parser_reads_ids_names_and_bodies() {
    let yaml = "on: push\njobs:\n  first:\n    name: one\n    steps:\n      - name: step\n  # note\n  second:\n    needs: [first]\n";
    let parsed = jobs(yaml);
    let ids: Vec<&str> = parsed.iter().map(|job| job.id.as_str()).collect();
    let names: Vec<&str> = parsed.iter().map(|job| job.name.as_str()).collect();
    assert_eq!(ids, ["first", "second"]);
    assert_eq!(names, ["one", "second"]);
    assert_eq!(needs(&parsed[1]), ["first"]);
}

#[test]
fn the_ruleset_requires_only_ci_passed_and_allows_only_squash_merges() {
    let ruleset = ruleset();
    assert_eq!(json_string_values(&ruleset, "context"), [REQUIRED_CHECK]);
    assert_eq!(
        json_string_array(&ruleset, "allowed_merge_methods"),
        ["squash"]
    );
}

#[test]
fn every_required_check_is_the_name_of_a_workflow_job() {
    let missing = missing_checks(&ruleset(), &check_names());
    assert!(missing.is_empty(), "no workflow job is named {missing:?}");
}

#[test]
fn a_renamed_job_leaves_its_required_check_missing() {
    let renamed = "jobs:\n  ci-passed:\n    name: CI done\n    runs-on: ubuntu-latest\n";
    let names: BTreeSet<String> = jobs(renamed).into_iter().map(|job| job.name).collect();
    let ruleset = "{\"context\": \"CI passed\", \"integration_id\": 15368}";
    assert_eq!(missing_checks(ruleset, &names), ["CI passed"]);
}

#[test]
fn ci_passed_needs_every_ci_job_and_fails_on_a_failed_or_cancelled_one() {
    let workflow = workflow();
    let all = jobs(&workflow);
    let aggregate = all
        .iter()
        .find(|job| job.id == AGGREGATE_JOB)
        .expect("build.yml has the ci-passed job");
    assert_eq!(aggregate.name, REQUIRED_CHECK);
    let ci_jobs: BTreeSet<String> = all
        .iter()
        .filter(|job| job.id != AGGREGATE_JOB && !runs_only_for_release_tags(job))
        .map(|job| job.id.clone())
        .collect();
    let needed: BTreeSet<String> = needs(aggregate).into_iter().collect();
    assert_eq!(needed, ci_jobs);
    let flat = collapse_whitespace(&aggregate.body);
    assert!(flat.contains("if: ${{ always() }}"), "{flat}");
    assert!(
        flat.contains("RESULTS: ${{ join(needs.*.result, ' ') }}"),
        "{flat}"
    );
    assert!(flat.contains("success|skipped)"), "{flat}");
    assert!(flat.contains("exit 1"), "{flat}");
}

#[test]
fn every_action_is_pinned_to_a_full_sha_with_a_version_comment() {
    for (name, workflow) in all_workflows() {
        let uses: Vec<&str> = workflow
            .lines()
            .filter_map(|line| {
                let key = line.trim_start();
                let key = key.strip_prefix("- ").unwrap_or(key);
                key.strip_prefix("uses:").map(str::trim)
            })
            .collect();
        assert!(!uses.is_empty(), "{name}");
        for rest in uses {
            let (reference, comment) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if is_local_workflow(reference) {
                continue;
            }
            assert!(is_pinned_action(reference), "{name}: {reference}");
            assert!(
                is_version_comment(comment),
                "{name}: {reference}: {comment:?}"
            );
        }
    }
}

#[test]
fn the_pin_check_rejects_tags_and_short_shas() {
    assert!(is_pinned_action(
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
    ));
    assert!(is_pinned_action(
        "github/codeql-action/init@536ab0cf61cdc964bbc218ac93b5274e7c297b2c"
    ));
    assert!(!is_pinned_action("actions/checkout@v7"));
    assert!(!is_pinned_action("actions/checkout@3d3c42e"));
    assert!(!is_pinned_action(
        "actions/checkout@3D3C42E5AAC5BA805825DA76410C181273BA90B1"
    ));
    assert!(is_version_comment("# v7.0.1"));
    assert!(!is_version_comment("# main"));
    assert!(is_local_workflow("$/.github/workflows/secrets.yml"));
    assert!(!is_local_workflow("./.github/workflows/secrets.yml"));
    assert!(!is_local_workflow("$/.github/actions/setup"));
}

/// `$/.github/workflows/<file>.yml`: a reusable workflow of this repository at the same commit,
/// in GitHub's self-repository form, which runtime files cannot replace.
fn is_local_workflow(reference: &str) -> bool {
    reference
        .strip_prefix("$/.github/workflows/")
        .is_some_and(|file| file.ends_with(".yml") && !file.contains('/'))
}

/// `owner/repository[/path]@<40 lowercase hex digits>`.
fn is_pinned_action(reference: &str) -> bool {
    let Some((action, sha)) = reference.split_once('@') else {
        return false;
    };
    let Some((owner, path)) = action.split_once('/') else {
        return false;
    };
    let owner_ok = !owner.is_empty()
        && owner
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '-');
    let path_ok = !path.is_empty()
        && path
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '/' || c == '-');
    let sha_ok = sha.len() == 40 && sha.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    owner_ok && path_ok && sha_ok
}

/// `# v1`, `# v1.2` or `# v1.2.3`, after the whitespace that separates it from the reference.
fn is_version_comment(comment: &str) -> bool {
    let Some(version) = comment.trim_start().strip_prefix("# v") else {
        return false;
    };
    version
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

#[test]
fn every_job_has_a_timeout() {
    for (name, workflow) in all_workflows() {
        for job in jobs(&workflow) {
            if calls_a_reusable_workflow(&job) {
                continue;
            }
            assert!(
                job.body
                    .lines()
                    .any(|line| line.starts_with("    timeout-minutes: ")),
                "{name}: {} has no timeout-minutes",
                job.id
            );
        }
    }
}

#[test]
fn a_reusable_workflow_is_called_with_minimal_permissions() {
    for (name, workflow) in all_workflows() {
        for job in jobs(&workflow)
            .iter()
            .filter(|job| calls_a_reusable_workflow(job))
        {
            assert!(
                job.body.contains("    permissions:"),
                "{name}: {} passes the default permissions",
                job.id
            );
            assert!(!job.body.contains("secrets: inherit"), "{name}: {}", job.id);
        }
    }
}

#[test]
fn workflows_start_with_no_permissions_and_checkouts_keep_no_credentials() {
    for (name, workflow) in all_workflows() {
        assert!(
            workflow.lines().any(|line| line == "permissions: {}"),
            "{name}"
        );
        let lines: Vec<&str> = workflow.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !line.contains("uses: actions/checkout@") {
                continue;
            }
            let options: Vec<&str> = lines[index + 1..]
                .iter()
                .take_while(|option| option.starts_with("        "))
                .copied()
                .collect();
            assert!(
                options
                    .iter()
                    .any(|option| option.contains("persist-credentials: false")),
                "{name}: a checkout keeps credentials"
            );
        }
    }
}

#[test]
fn every_linux_job_starts_with_harden_runner_in_audit_mode() {
    for (name, workflow) in all_workflows() {
        for job in jobs(&workflow) {
            if !job.body.contains("    runs-on: ubuntu-") {
                continue;
            }
            let (_, steps) = job
                .body
                .split_once("    steps:\n")
                .unwrap_or_else(|| panic!("{name}: {} has no steps", job.id));
            let mut lines = steps.lines();
            let first = lines.next().unwrap_or_default();
            assert!(
                first.starts_with("      - uses: ") && first.contains(HARDEN_RUNNER),
                "{name}: {} does not start with harden-runner: {first}",
                job.id
            );
            let options = collapse_whitespace(
                &lines
                    .take_while(|line| !line.starts_with("      - "))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            assert!(
                options.contains("egress-policy: audit"),
                "{name}: {}: {options}",
                job.id
            );
        }
    }
}

#[test]
fn test_output_is_uploaded_when_the_tests_fail() {
    let workflow = workflow();
    for job in jobs(&workflow)
        .iter()
        .filter(|job| ["linux", "build"].contains(&job.id.as_str()))
    {
        let flat = collapse_whitespace(&job.body);
        assert!(
            flat.contains(
                "shell: bash run: cargo test --workspace --locked 2>&1 | tee \"$RUNNER_TEMP/test-output.txt\""
            ),
            "{}: {flat}",
            job.id
        );
        let upload = flat
            .find("if: failure() uses: actions/upload-artifact@")
            .unwrap_or_else(|| panic!("{} uploads no test output", job.id));
        assert!(
            flat[upload..].contains("path: ${{ runner.temp }}/test-output.txt"),
            "{}",
            job.id
        );
    }
}
