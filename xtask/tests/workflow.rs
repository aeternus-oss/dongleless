//! Checks that the build workflow builds the program, builds the Inno Setup setup, installs, runs
//! and uninstalls it, signs it on tags and publishes every release asset with its checksum,
//! signature, SBOM and attestation.

mod support;

use support::{all_workflows, collapse_whitespace, job, read, root, run_blocks, workflow};

/// The text of the first `run:` block that contains `needle`.
fn run_block_with(workflow: &str, needle: &str) -> String {
    run_blocks(workflow)
        .into_iter()
        .find(|block| block.contains(needle))
        .unwrap_or_else(|| panic!("no run block contains {needle}"))
}

/// Split so that this file does not contain what it forbids.
fn driver_shipping_traces() -> [String; 4] {
    [
        ["com0com-setup", ".exe"].concat(),
        ["setup ", "install"].concat(),
        ["setup ", "uninstall"].concat(),
        ["fetch-", "com0com"].concat(),
    ]
}

#[test]
fn no_driver_is_shipped_or_set_up() {
    for path in support::shipped_text_files() {
        let text = support::read_path(&path);
        for trace in driver_shipping_traces() {
            assert!(
                !text.contains(&trace),
                "{trace} is in {}",
                path.strip_prefix(root()).unwrap().display()
            );
        }
    }
}

#[test]
fn the_workflow_has_iscc_and_minisign_and_no_vpk() {
    let workflow = workflow();
    let lowered = workflow.to_lowercase();
    assert!(lowered.contains("iscc"));
    assert!(lowered.contains("minisign"));
    for stale in [
        "vpk",
        "velopack",
        "dotnet",
        "releases.win.json",
        "nupkg",
        "win-setup",
    ] {
        assert!(!lowered.contains(stale), "{stale}");
    }
}

#[test]
fn ci_fetches_a_hash_checked_inno_setup_and_builds_the_setup_with_the_release_version() {
    let workflow = workflow();
    let fetch = collapse_whitespace(&run_block_with(&workflow, "fetch-innosetup.ps1"));
    assert!(
        fetch.contains(
            "./installer/fetch-innosetup.ps1 -Destination \"$env:RUNNER_TEMP\\innosetup\""
        ),
        "{fetch}"
    );
    let build = collapse_whitespace(&run_block_with(&workflow, "ISCC.exe"));
    assert!(
        build.contains(
            "& \"$env:RUNNER_TEMP\\innosetup\\ISCC.exe\" \"/DAppVersion=$env:APP_VERSION\" installer/dongleless.iss"
        ),
        "{build}"
    );
    assert!(
        build.contains("if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }"),
        "{build}"
    );
    let program = workflow.find("cargo build --release").unwrap();
    let fetched = workflow.find("fetch-innosetup.ps1").unwrap();
    let compiled = workflow.find("ISCC.exe").unwrap();
    assert!(program < fetched && fetched < compiled);
}

#[test]
fn workflow_builds_on_pull_requests_and_releases_tags() {
    let workflow = workflow();
    assert!(
        workflow
            .lines()
            .any(|line| line.starts_with("  pull_request:"))
    );
    assert!(collapse_whitespace(&workflow).contains("tags: - \"v*\""));
    assert!(workflow.contains("runs-on: windows-"));
    assert!(workflow.contains("installer/dongleless.iss"));
    assert!(workflow.contains("actions/upload-artifact"));
    assert!(workflow.contains("if: startsWith(github.ref, 'refs/tags/v')"));
}

#[test]
fn workflow_builds_the_rust_program() {
    let workflow = workflow();
    let lowered = workflow.to_lowercase();
    assert!(workflow.contains("cargo build --release"));
    assert!(workflow.contains("x86_64-pc-windows-msvc"));
    assert!(!lowered.contains("pyinstaller"));
    assert!(!workflow.contains("--add-data"));
    assert!(!workflow.contains("launcher.py"));
}

#[test]
fn workflow_reads_the_version_from_cargo_toml() {
    let workflow = workflow();
    assert!(workflow.contains("Cargo.toml"));
    assert!(!workflow.contains("pyproject.toml"));
}

#[test]
fn license_texts_are_collected_with_cargo_about() {
    let workflow = workflow();
    assert!(workflow.contains("cargo about generate --locked about.hbs -o THIRD_PARTY_NOTICES.md"));
    assert!(workflow.contains("git diff --exit-code -- THIRD_PARTY_NOTICES.md"));
    assert!(!workflow.contains("collect_licenses.py"));
    assert!(read("about.toml").contains("x86_64-pc-windows-msvc"));
}

#[test]
fn repository_carries_licence_notices_and_user_instructions() {
    assert!(read("LICENSE").contains("MIT License"));
    let notices = read("THIRD_PARTY_NOTICES.md");
    assert!(notices.contains("MIT License") && notices.contains("tungstenite"));
    let readme = read("README.md");
    assert!(readme.contains("SmartScreen") && readme.to_lowercase().contains("not affiliated"));
}

/// The text of the step that installs, runs and uninstalls the setup.
fn install_block() -> String {
    collapse_whitespace(&run_block_with(&workflow(), "/VERYSILENT"))
}

#[test]
fn ci_installs_the_setup_silently_per_user_and_checks_its_files_shortcuts_and_sign_in_entry() {
    let block = install_block();
    for wanted in [
        "$quiet = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')",
        "Start-Process \"dist/Dongleless-Setup-$env:APP_VERSION.exe\"",
        "if ($setup.ExitCode -ne 0)",
        "$folder = Join-Path $env:LOCALAPPDATA 'Programs\\Dongleless'",
        "(Join-Path $folder 'LICENSE.txt')",
        "(Join-Path $folder 'THIRD_PARTY_NOTICES.txt')",
        "'Microsoft\\Windows\\Start Menu\\Programs\\Dongleless.lnk'",
        "[Environment]::GetFolderPath('Desktop')",
        "$runKey = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'",
        "if ($entry -ne ('\"' + $installed + '\"'))",
    ] {
        assert!(block.contains(wanted), "{wanted} is missing from {block}");
    }
    let workflow = workflow();
    assert!(!workflow.contains("ProgramFiles"));
    assert!(!workflow.contains("\\current\\"));
}

#[test]
fn ci_runs_the_tray_and_the_version_then_uninstalls_and_checks_what_stays() {
    let block = install_block();
    let order = [
        "throw \"The silent setup did not start $installed within 30 seconds\"",
        "Start-Process $installed -ArgumentList '--version'",
        "if ($printed -ne $env:APP_VERSION)",
        "$data = Join-Path $env:LOCALAPPDATA 'Dongleless'",
        "Set-Content -Path $marker",
        "Get-ItemPropertyValue -Path $uninstallKey -Name UninstallString",
        "Start-Process $uninstaller -ArgumentList ($quiet",
        "if ($uninstall.ExitCode -ne 0)",
        "if (Test-Path $uninstallKey) { throw",
        "throw 'The uninstaller left Dongleless running'",
        "foreach ($path in $installed, $startMenu, $desktop) { if (Test-Path $path) { throw",
        "throw 'The uninstaller left the sign-in entry'",
        "if (-not (Test-Path $marker)) { throw",
    ];
    let mut from = 0;
    for step in order {
        let found = block[from..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} is missing or out of order in {block}"));
        from += found + step.len();
    }
    assert!(
        !block.contains("Stop-Process"),
        "the uninstaller quits the tray: {block}"
    );
}

#[test]
fn a_prerelease_tag_is_never_released() {
    let block = collapse_whitespace(&run_block_with(&workflow(), "REF_TYPE"));
    let tag_branch = block
        .split_once("if ($env:REF_TYPE -eq 'tag'")
        .and_then(|(_, rest)| rest.split_once("} else {"))
        .map(|(tag, _)| tag.to_string())
        .unwrap_or_else(|| panic!("no tag branch in {block}"));
    assert!(
        tag_branch.contains("if ($version -notmatch '^\\d+\\.\\d+\\.\\d+$') { throw"),
        "{tag_branch}"
    );
}

/// The text of the step named `name` in `job`, up to the next step.
fn step(job: &str, name: &str) -> String {
    let marker = format!("      - name: {name}\n");
    let (_, rest) = job
        .split_once(&marker)
        .unwrap_or_else(|| panic!("no step named {name}"));
    rest.split("\n      - ").next().unwrap().to_string()
}

/// The part of a job before its `steps:`.
fn header(job: &str) -> String {
    let (header, _) = job.split_once("    steps:\n").expect("the job has steps");
    header.to_string()
}

const SIGNPATH_ON: &str = "vars.SIGNPATH_ORGANIZATION_ID != ''";
const SIGNPATH_OFF: &str = "vars.SIGNPATH_ORGANIZATION_ID == ''";

#[test]
fn the_build_job_holds_no_release_key_and_signs_nothing() {
    let build = job(&workflow(), "build");
    for forbidden in [
        "secrets.",
        "sign-setup",
        "MINISIGN",
        "environment:",
        "signpath/",
    ] {
        assert!(
            !build.contains(forbidden),
            "{forbidden} is in the build job"
        );
    }
}

#[test]
fn a_release_tag_passes_the_gates_before_signing() {
    let workflow = workflow();
    let gates = job(&workflow, "release-gates");
    let gates_header = header(&gates);
    for wanted in [
        "    name: release gates\n",
        "    if: startsWith(github.ref, 'refs/tags/v')\n",
        "    runs-on: ubuntu-latest\n",
    ] {
        assert!(
            gates_header.contains(wanted),
            "{wanted} is missing from {gates_header}"
        );
    }
    assert!(
        collapse_whitespace(&gates_header).contains("permissions: contents: read checks: read"),
        "{gates_header}"
    );
    assert!(!gates_header.contains("write"), "{gates_header}");
    assert!(!gates_header.contains("environment:"), "{gates_header}");
    assert!(!gates.contains("secrets."), "{gates}");
    for forbidden in ["rust-cache", "actions/cache"] {
        assert!(
            !gates.contains(forbidden),
            "{forbidden} is in the gates job"
        );
    }
    let check = step(&gates, "Check the release gates");
    assert!(check.contains("GH_TOKEN: ${{ github.token }}"), "{check}");
    assert!(
        check.contains("REF_NAME: ${{ github.ref_name }}"),
        "{check}"
    );
    assert!(
        check.contains("run: target/release/xtask release-gates \"$REF_NAME\""),
        "{check}"
    );
    let section = step(&gates, "Write the changelog section of the version");
    assert!(
        section.contains(
            "target/release/xtask changelog-section \"${REF_NAME#v}\" > \"$RUNNER_TEMP/changelog-section.md\""
        ),
        "{section}"
    );
    let steps = steps(&gates);
    let position = |needle: &str| {
        steps
            .iter()
            .position(|step| step.contains(needle))
            .unwrap_or_else(|| panic!("no step contains {needle}"))
    };
    assert!(position("xtask release-gates") < position("xtask changelog-section"));
    assert!(steps[position("actions/upload-artifact@")].contains("name: release-notes"));
    for signer in ["sign", "authenticode"] {
        let signer_header = header(&job(&workflow, signer));
        assert!(
            signer_header.contains("release-gates"),
            "{signer} does not wait for the release gates: {signer_header}"
        );
    }
    assert!(
        header(&job(&workflow, "sign")).contains("needs.release-gates.result == 'success'"),
        "the sign job runs only after passed release gates"
    );
    assert!(
        !workflow.contains("tag-on-main"),
        "the old gate job is gone"
    );
}

#[test]
fn the_sign_job_runs_on_tags_in_the_release_environment_without_a_cache() {
    let workflow = workflow();
    let sign = job(&workflow, "sign");
    let sign_header = header(&sign);
    for wanted in [
        "    name: sign\n",
        "    needs: [build, release-gates, authenticode]\n",
        "startsWith(github.ref, 'refs/tags/v')",
        "needs.build.result == 'success'",
        "needs.authenticode.result == 'success' || needs.authenticode.result == 'skipped'",
        "    runs-on: ubuntu-latest\n",
        "    environment: release\n",
        "    permissions:\n      contents: read\n",
    ] {
        assert!(
            sign_header.contains(wanted),
            "{wanted} is missing from {sign_header}"
        );
    }
    for forbidden in ["rust-cache", "actions/cache", "cargo run", "write"] {
        assert!(!sign.contains(forbidden), "{forbidden} is in the sign job");
    }
}

#[test]
fn the_sign_job_builds_its_signer_before_it_reads_the_key_and_never_runs_the_build_output() {
    let sign = job(&workflow(), "sign");
    let steps = steps(&sign);
    let key_steps: Vec<usize> = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.contains("secrets."))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(key_steps.len(), 1, "one step reads the key: {sign}");
    let key_step = key_steps[0];
    let signing = &steps[key_step];
    assert!(
        signing.starts_with("name: Sign the setup with minisign\n"),
        "{signing}"
    );
    for wanted in [
        "MINISIGN_KEY: ${{ secrets.MINISIGN_KEY }}",
        "MINISIGN_PASSWORD: ${{ secrets.MINISIGN_PASSWORD }}",
    ] {
        assert!(
            signing.contains(wanted),
            "{wanted} is missing from {signing}"
        );
    }
    let flat = collapse_whitespace(signing);
    for wanted in [
        "if [ -z \"$MINISIGN_KEY\" ]; then",
        "target/release/xtask sign-setup \"$setup\" \"$APP_VERSION\"",
        "test -f \"$setup.minisig\"",
    ] {
        assert!(flat.contains(wanted), "{wanted} is missing from {flat}");
    }
    assert!(!flat.contains("cargo"), "{flat}");
    let position = |needle: &str| {
        steps
            .iter()
            .position(|step| step.contains(needle))
            .unwrap_or_else(|| panic!("no step contains {needle}"))
    };
    let checkout = position("actions/checkout@");
    let built = position("run: cargo build --locked --release -p xtask");
    let downloaded = position("actions/download-artifact@");
    assert!(checkout < built && built < downloaded && downloaded < key_step);
    assert!(
        steps[checkout].contains("persist-credentials: false"),
        "{}",
        steps[checkout]
    );
    assert!(
        !steps[checkout].contains("ref:"),
        "the tagged commit is checked out"
    );
    for step in &steps[downloaded..] {
        for runs in ["Start-Process", "chmod", "Invoke-Item"] {
            assert!(!step.contains(runs), "{runs} runs the build output: {step}");
        }
    }
    let uploaded = position("actions/upload-artifact@");
    assert!(key_step < uploaded);
    assert!(
        steps[uploaded].contains("name: Dongleless-${{ needs.build.outputs.version }}-signed"),
        "{}",
        steps[uploaded]
    );
}

#[test]
fn secrets_reach_only_the_signing_steps_and_the_winget_job() {
    let workflow = workflow();
    let signing = step(&job(&workflow, "sign"), "Sign the setup with minisign");
    let authenticode = job(&workflow, "authenticode");
    let winget = job(&workflow, "winget");
    assert_eq!(
        workflow.matches("secrets.").count() - workflow.matches("secrets.yml").count(),
        signing.matches("secrets.").count()
            + authenticode.matches("secrets.").count()
            + winget.matches("secrets.").count()
    );
    assert_eq!(signing.matches("secrets.").count(), 2, "{signing}");
    assert_eq!(
        authenticode.matches("secrets.SIGNPATH_API_TOKEN").count(),
        authenticode.matches("secrets.").count(),
        "{authenticode}"
    );
    assert_eq!(winget.matches("secrets.").count(), 1, "{winget}");
    assert!(!workflow.contains("secrets: inherit"));
}

#[test]
fn authenticode_signing_runs_only_on_tags_with_the_signpath_variable() {
    let workflow = workflow();
    let authenticode = job(&workflow, "authenticode");
    let authenticode_header = header(&authenticode);
    for wanted in [
        "    needs: [build, release-gates]\n",
        "startsWith(github.ref, 'refs/tags/v')",
        SIGNPATH_ON,
        "    runs-on: windows-2025\n",
        "    environment: release\n",
        "      contents: read\n",
        "      actions: read\n",
    ] {
        assert!(
            authenticode_header.contains(wanted),
            "{wanted} is missing from {authenticode_header}"
        );
    }
    assert!(
        !authenticode_header.contains("write"),
        "{authenticode_header}"
    );
    let build = job(&workflow, "build");
    let program = steps(&build)
        .into_iter()
        .find(|step| step.contains("-program"))
        .expect("the build job hands the program to SignPath");
    assert!(
        program.contains(&format!(
            "if: startsWith(github.ref, 'refs/tags/v') && {SIGNPATH_ON}"
        )),
        "{program}"
    );
    let sign = job(&workflow, "sign");
    let signed_setup = steps(&sign)
        .into_iter()
        .find(|step| step.contains("-authenticode"))
        .expect("the sign job takes the Authenticode signed setup");
    assert!(signed_setup.contains(SIGNPATH_ON), "{signed_setup}");
}

#[test]
fn signpath_signs_the_program_and_its_uninstaller_then_the_setup() {
    let authenticode = job(&workflow(), "authenticode");
    let requests: Vec<String> = steps(&authenticode)
        .into_iter()
        .filter(|step| step.contains("signpath/github-action-submit-signing-request@"))
        .collect();
    assert_eq!(requests.len(), 2, "{authenticode}");
    for (request, configuration) in requests.iter().zip(["program", "setup"]) {
        for wanted in [
            "api-token: ${{ secrets.SIGNPATH_API_TOKEN }}",
            "organization-id: ${{ vars.SIGNPATH_ORGANIZATION_ID }}",
            "wait-for-completion: true",
            &format!("artifact-configuration-slug: {configuration}"),
        ] {
            assert!(
                request.contains(wanted),
                "{wanted} is missing from {request}"
            );
        }
    }
    let flat = collapse_whitespace(&authenticode);
    let order = [
        "$env:UNINSTALLER_SIGN_MODE = 'collect'",
        "/DSignTool=uninstaller",
        "artifact-configuration-slug: program",
        "$env:UNINSTALLER_SIGN_MODE = 'signed'",
        "\"/DProgramExe=",
        "artifact-configuration-slug: setup",
        "Get-AuthenticodeSignature",
        "name: Dongleless-${{ needs.build.outputs.version }}-authenticode",
    ];
    let mut from = 0;
    for wanted in order {
        let found = flat[from..]
            .find(wanted)
            .unwrap_or_else(|| panic!("{wanted} is missing or out of order in {flat}"));
        from += found + wanted.len();
    }
    assert!(flat.contains("-ne 'Valid'"), "{flat}");
}

#[test]
fn an_unsigned_build_still_publishes_with_a_notice() {
    let workflow = workflow();
    let sign = job(&workflow, "sign");
    let notice = steps(&sign)
        .into_iter()
        .find(|step| step.contains(SIGNPATH_OFF))
        .expect("a step notes the unsigned build");
    let flat = collapse_whitespace(&notice);
    assert!(flat.contains("::notice title=Unsigned build::"), "{flat}");
    assert!(!flat.contains("exit 1"), "{flat}");
    let release = job(&workflow, "release");
    let code: Vec<&str> = release
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect();
    assert!(
        !code.iter().any(|line| line.contains("authenticode")),
        "{release}"
    );
    assert!(!release.contains("SIGNPATH"), "{release}");
}

#[test]
fn jobs_after_signing_still_run_when_authenticode_is_skipped() {
    let workflow = workflow();
    for (name, needs) in [
        ("release", &["zizmor", "build", "release-gates", "sign"][..]),
        ("smoke", &["build", "release"][..]),
        ("winget", &["build", "release"][..]),
    ] {
        let flat = collapse_whitespace(&job(&workflow, name));
        assert!(flat.contains("if: ${{ !cancelled() &&"), "{flat}");
        for need in needs {
            let check = format!("needs.{need}.result == 'success'");
            assert!(flat.contains(&check), "{name} misses {check}: {flat}");
        }
    }
}

#[test]
fn the_tag_ruleset_blocks_moving_and_deleting_release_tags() {
    let ruleset = collapse_whitespace(&read(".github/rulesets/tags.json"));
    for wanted in [
        "\"target\": \"tag\"",
        "\"enforcement\": \"active\"",
        "\"include\": [\"refs/tags/v*\"]",
        "\"bypass_actors\": []",
        "{ \"type\": \"update\" }",
        "{ \"type\": \"deletion\" }",
        "{ \"type\": \"non_fast_forward\" }",
    ] {
        assert!(
            ruleset.contains(wanted),
            "{wanted} is missing from {ruleset}"
        );
    }
}

#[test]
fn the_docs_say_how_to_apply_the_tag_ruleset_the_environment_and_immutable_releases() {
    let runbook = collapse_whitespace(&read("docs/publishing.md"));
    for wanted in [
        "gh api --method POST repos/aeternus-oss/dongleless/rulesets --input .github/rulesets/tags.json",
        "gh api --method PUT repos/aeternus-oss/dongleless/immutable-releases",
        "docs/signing.md",
    ] {
        assert!(
            runbook.contains(wanted),
            "{wanted} is missing from {runbook}"
        );
    }
    let signing = collapse_whitespace(&read("docs/signing.md"));
    for wanted in [
        "SignPath Foundation",
        "SIGNPATH_ORGANIZATION_ID",
        "SIGNPATH_API_TOKEN",
        "gh variable set SIGNPATH_ORGANIZATION_ID",
        "gh secret set SIGNPATH_API_TOKEN --env release",
        "gh secret set MINISIGN_KEY --env release",
        "repos/aeternus-oss/dongleless/environments/release",
        "Certum",
        "unsigned build",
        "<artifact-configuration",
    ] {
        assert!(
            signing.contains(wanted),
            "{wanted} is missing from docs/signing.md"
        );
    }
}

/// The steps of a job, each from its `- ` line up to the next.
fn steps(job: &str) -> Vec<String> {
    let (_, body) = job.split_once("    steps:\n").expect("the job has steps");
    body.split("\n      - ")
        .map(|step| step.trim_start_matches("      - ").to_string())
        .collect()
}

#[test]
fn the_winget_job_runs_after_the_release_on_tags_with_read_access_only() {
    let workflow = workflow();
    let winget = job(&workflow, "winget");
    let (header, _) = winget
        .split_once("    steps:\n")
        .expect("the job has steps");
    assert!(header.contains("    needs: [build, release]\n"), "{header}");
    assert!(
        header.contains("startsWith(github.ref, 'refs/tags/v') &&"),
        "{header}"
    );
    assert!(header.contains("    runs-on: ubuntu-latest\n"), "{header}");
    assert!(
        header.contains("    permissions:\n      contents: read\n    env:\n"),
        "{header}"
    );
    assert!(
        header.contains("    env:\n      WINGET_TOKEN: ${{ secrets.WINGET_TOKEN }}\n"),
        "{header}"
    );
    let checkout = steps(&winget)
        .into_iter()
        .find(|step| step.contains("actions/checkout@"))
        .expect("the job checks out the templates");
    assert!(
        checkout.contains("persist-credentials: false"),
        "{checkout}"
    );
}

#[test]
fn every_winget_step_is_guarded_by_the_token_and_a_missing_token_is_a_logged_skip() {
    let winget = job(&workflow(), "winget");
    let steps = steps(&winget);
    let komac_steps: Vec<&String> = steps.iter().filter(|step| step.contains("komac")).collect();
    assert!(komac_steps.len() >= 2, "{winget}");
    for step in &komac_steps {
        assert!(
            step.contains("\n        if: env.WINGET_TOKEN != ''\n"),
            "an unguarded Komac step: {step}"
        );
    }
    let skips: Vec<&String> = steps
        .iter()
        .filter(|step| step.contains("\n        if: env.WINGET_TOKEN == ''\n"))
        .collect();
    assert_eq!(skips.len(), 1, "{winget}");
    let skip = collapse_whitespace(skips[0]);
    assert!(skip.contains("winget was skipped"), "{skip}");
    assert!(!skip.contains("exit 1"), "{skip}");
    for step in steps
        .iter()
        .filter(|step| !step.contains("step-security/harden-runner@"))
    {
        assert!(
            step.contains("if: env.WINGET_TOKEN != ''")
                || step.contains("if: env.WINGET_TOKEN == ''"),
            "an unguarded step: {step}"
        );
    }
}

#[test]
fn komac_is_fetched_at_a_pinned_version_and_checked_against_a_pinned_sha256() {
    let winget = job(&workflow(), "winget");
    let fetch = steps(&winget)
        .into_iter()
        .find(|step| step.contains("KOMAC_SHA256"))
        .expect("a step fetches Komac");
    let version = fetch
        .lines()
        .find_map(|line| line.trim().strip_prefix("KOMAC_VERSION: "))
        .expect("KOMAC_VERSION is pinned");
    assert!(
        version.split('.').count() == 3
            && version
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())),
        "{version}"
    );
    let sha = fetch
        .lines()
        .find_map(|line| line.trim().strip_prefix("KOMAC_SHA256: "))
        .expect("KOMAC_SHA256 is pinned");
    assert!(
        sha.len() == 64 && sha.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "{sha}"
    );
    let flat = collapse_whitespace(&fetch);
    for wanted in [
        "archive=\"komac-${KOMAC_VERSION}-x86_64-unknown-linux-gnu.tar.gz\"",
        "\"https://github.com/russellbanks/Komac/releases/download/v$KOMAC_VERSION/$archive\"",
        "echo \"$KOMAC_SHA256 $folder/$archive\" | sha256sum -c -",
    ] {
        assert!(flat.contains(wanted), "{wanted} is missing from {flat}");
    }
    let fetched = winget.find("sha256sum -c -").unwrap();
    let run = winget.find("komac submit").unwrap();
    assert!(fetched < run);
}

#[test]
fn komac_submits_the_manifests_made_from_the_templates() {
    let winget = job(&workflow(), "winget");
    let submit = steps(&winget)
        .into_iter()
        .find(|step| step.contains("komac submit"))
        .expect("a step runs komac submit");
    assert!(
        submit.contains("GITHUB_TOKEN: ${{ env.WINGET_TOKEN }}"),
        "{submit}"
    );
    assert!(
        submit.contains("VERSION: ${{ needs.build.outputs.version }}"),
        "{submit}"
    );
    let flat = collapse_whitespace(&submit);
    for wanted in [
        "release=\"https://github.com/aeternus-oss/dongleless/releases/download/v$VERSION\"",
        "\"$release/SHA256SUMS\"",
        "bash .github/winget-manifest.sh \"$VERSION\" \"$RUNNER_TEMP/SHA256SUMS\" \"$RUNNER_TEMP/manifests\"",
        "komac submit \"$RUNNER_TEMP/manifests\" --yes",
        "set -o pipefail",
        "grep -q \"No valid packages\"",
    ] {
        assert!(flat.contains(wanted), "{wanted} is missing from {flat}");
    }
    assert!(!winget.contains("komac update"), "{winget}");
}

#[test]
fn no_expression_is_expanded_inside_a_run_script() {
    for (name, workflow) in all_workflows() {
        for block in run_blocks(&workflow) {
            assert!(!block.contains("${{"), "{name}: {block}");
        }
    }
}

#[test]
fn build_job_reads_only_and_runs_on_windows_2025() {
    let workflow = workflow();
    let build = job(&workflow, "build");
    assert!(build.contains("    name: build\n"));
    assert!(build.contains("runs-on: windows-2025"));
    let flat = collapse_whitespace(&build);
    assert!(
        flat.contains("permissions: contents: read outputs:")
            || flat.contains("permissions: contents: read steps:")
    );
    let (before_steps, _) = build.split_once("steps:").expect("the job has steps");
    assert!(!before_steps.contains("write"));
    assert!(!workflow.contains("choco"));
}

#[test]
fn the_build_job_publishes_nothing() {
    let build = job(&workflow(), "build");
    for publishing in [
        "gh release create",
        "gh release upload",
        "gh release edit",
        "attest-build-provenance",
    ] {
        assert!(!build.contains(publishing), "{publishing}");
    }
}

#[test]
fn release_job_runs_only_for_tags_with_release_permissions() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    assert!(release.contains("startsWith(github.ref, 'refs/tags/v') &&"));
    for permission in ["contents: write", "id-token: write", "attestations: write"] {
        assert!(release.contains(permission), "{permission}");
    }
    assert!(release.contains("needs: [zizmor, build, release-gates, sign]"));
    assert!(
        release.contains("name: Dongleless-${{ needs.build.outputs.version }}-signed"),
        "the release publishes what the sign job signed: {release}"
    );
    assert!(!run_blocks(&workflow).join("\n").contains("github.ref_name"));
    assert!(workflow.contains("REF_NAME: ${{ github.ref_name }}"));
}

#[test]
fn release_publishes_checksums_sbom_and_provenance_with_instructions() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    assert!(release.contains("SHA256SUMS"));
    assert!(release.contains("actions/attest-build-provenance@"));
    assert!(release.contains("if: github.event.repository.visibility == 'public'"));
    assert!(workflow.contains(".spdx.json") && workflow.contains("anchore/sbom-action@"));
    assert!(release.contains("sha256sum -c SHA256SUMS --ignore-missing"));
    assert!(release.contains("gh attestation verify Dongleless-Setup-$VERSION.exe"));
    assert!(release.contains("--repo aeternus-oss/dongleless"));
}

#[test]
fn release_requires_the_setup_its_signature_and_the_sbom_and_uploads_each_with_sha256sums() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    let sums = collapse_whitespace(&run_block_with(&release, "> SHA256SUMS"));
    for wanted in [
        "setup=\"Dongleless-Setup-$VERSION.exe\"",
        "signature=\"$setup.minisig\"",
        "sbom=\"dongleless-$VERSION.spdx.json\"",
        "latest=\"Dongleless-Setup.exe\"",
        "for file in \"$setup\" \"$signature\" \"$sbom\" \"$latest\"; do",
        "sha256sum -- \"$setup\" \"$signature\" \"$sbom\" \"$latest\" > SHA256SUMS",
    ] {
        assert!(sums.contains(wanted), "{wanted} is missing from {sums}");
    }
    let create = collapse_whitespace(&run_block_with(&release, "gh release create"));
    for asset in [
        "\"$ASSETS_DIR/Dongleless-Setup-$VERSION.exe\"",
        "\"$ASSETS_DIR/Dongleless-Setup-$VERSION.exe.minisig\"",
        "\"$ASSETS_DIR/Dongleless-Setup.exe\"",
        "\"$ASSETS_DIR/SHA256SUMS\"",
        "\"$ASSETS_DIR/dongleless-$VERSION.spdx.json\"",
    ] {
        assert!(create.contains(asset), "{asset} is not uploaded: {create}");
    }
    assert!(!create.contains("\"$ASSETS_DIR\"/*"), "{create}");
    assert!(create.contains("--verify-tag"), "{create}");
}

#[test]
fn the_release_tag_is_v_and_the_version() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    assert!(release.contains("REF_NAME: ${{ github.ref_name }}"));
    assert!(release.contains("gh release create \"$REF_NAME\""));
    let tag = collapse_whitespace(&run_block_with(&workflow, "REF_TYPE"));
    assert!(
        tag.contains("$version = $env:REF_NAME.Substring(1)"),
        "{tag}"
    );
}

#[test]
fn build_summary_has_a_sizes_section() {
    let workflow = workflow();
    assert!(workflow.contains("## Sizes"));
    assert!(workflow.contains("GITHUB_STEP_SUMMARY"));
}

#[test]
fn workflows_are_linted_by_zizmor() {
    assert!(
        all_workflows()
            .values()
            .any(|workflow| workflow.contains("zizmorcore/zizmor-action@"))
    );
}

#[test]
fn renovate_replaces_dependabot_with_grouped_aged_updates_and_lock_file_maintenance() {
    assert!(!root().join(".github/dependabot.yml").exists());
    let renovate = collapse_whitespace(&read("renovate.json5"));
    for wanted in [
        "'config:recommended'",
        "'helpers:pinGitHubActionDigestsToSemver'",
        "minimumReleaseAge: '7 days'",
        "internalChecksFilter: 'strict'",
        "lockFileMaintenance: { enabled: true,",
        "matchManagers: ['github-actions'], groupName: 'GitHub Actions'",
        "matchManagers: ['cargo'], matchUpdateTypes: ['minor', 'patch'], groupName: 'Rust crates'",
        "commitMessagePrefix: 'chore(deps): ⬆️'",
    ] {
        assert!(
            renovate.contains(wanted),
            "{wanted} is missing from {renovate}"
        );
    }
}

#[test]
fn renovate_follows_every_tool_pinned_in_the_workflows_and_scripts() {
    let renovate = collapse_whitespace(&read("renovate.json5"));
    for (tool, source) in [
        ("gitleaks/gitleaks", "GITLEAKS_VERSION: "),
        ("rhysd/actionlint", "ACTIONLINT_VERSION: "),
        ("russellbanks/Komac", "KOMAC_VERSION: "),
        ("lycheeverse/lychee", "LYCHEE_VERSION: "),
        ("depNameTemplate: 'zizmor'", "zizmorcore/zizmor-action@"),
        ("anchore/syft", "syft-version: "),
        ("cargo-deny|cargo-about|cargo-bloat", "cargo-deny@"),
        ("jrsoftware/issrc", "releases/download/is-"),
    ] {
        assert!(renovate.contains(tool), "{tool} has no Renovate manager");
        let pinned = all_workflows()
            .values()
            .any(|workflow| workflow.contains(source))
            || read("installer/fetch-innosetup.ps1").contains(source);
        assert!(pinned, "{source} is pinned nowhere");
    }
}

#[test]
fn pull_requests_lint_the_title_workflows_links_and_dependencies() {
    let workflow = workflow();
    let title = job(&workflow, "pr-title");
    assert!(title.contains("    if: github.event_name == 'pull_request'"));
    assert!(title.contains("PR_TITLE: ${{ github.event.pull_request.title }}"));
    assert!(title.contains("(build|chore|ci|docs|feat|fix|perf|refactor|revert|style|test)"));
    assert!(title.contains("grep -qP \"$pattern\""));

    let actionlint = job(&workflow, "actionlint");
    assert!(actionlint.contains("ACTIONLINT_SHA256: "));
    assert!(actionlint.contains("sha256sum -c -"));
    assert!(actionlint.contains("run: actionlint"));

    let docs = job(&workflow, "docs");
    assert!(docs.contains("LYCHEE_SHA256: "));
    assert!(docs.contains("sha256sum -c -"));
    assert!(
        docs.contains("git ls-files -z '*.md' | xargs -0 lychee --offline --include-fragments")
    );

    let review = job(&workflow, "dependency-review");
    assert!(review.contains("    if: github.event_name == 'pull_request'"));
    assert!(review.contains("actions/dependency-review-action@"));
}

#[test]
fn codeql_scans_the_actions_and_the_rust_code() {
    let codeql = job(&workflow(), "codeql");
    let flat = collapse_whitespace(&codeql);
    assert!(flat.contains("language: [actions, rust]"), "{flat}");
    assert!(flat.contains("security-events: write"), "{flat}");
    assert!(codeql.contains("github/codeql-action/init@"));
    assert!(codeql.contains("github/codeql-action/analyze@"));
    assert!(flat.contains("build-mode: none"), "{flat}");
}

#[test]
fn scorecard_publishes_its_results_from_main() {
    let scorecard = read(".github/workflows/scorecard.yml");
    let flat = collapse_whitespace(&scorecard);
    assert!(
        flat.contains("on: push: branches: [main] schedule:"),
        "{flat}"
    );
    assert!(scorecard.contains("ossf/scorecard-action@"));
    assert!(flat.contains("publish_results: true"), "{flat}");
    assert!(flat.contains("id-token: write"), "{flat}");
    assert!(scorecard.contains("github/codeql-action/upload-sarif@"));
}

#[test]
fn labels_are_synced_from_the_labels_file() {
    let labels = read(".github/workflows/labels.yml");
    let flat = collapse_whitespace(&labels);
    assert!(flat.contains("paths: - .github/labels.yml"), "{flat}");
    assert!(flat.contains("issues: write"), "{flat}");
    assert!(flat.contains("files: .github/labels.yml"), "{flat}");
}

#[test]
fn support_helpers_read_jobs_and_run_blocks() {
    let yaml = "jobs:\n  first:\n    steps:\n      - run: echo one\n      - run: |\n          echo two\n        shell: bash\n  second:\n    x: 1\n";
    assert_eq!(
        job(yaml, "first"),
        "    steps:\n      - run: echo one\n      - run: |\n          echo two\n        shell: bash"
    );
    assert_eq!(
        run_blocks(yaml),
        vec![
            " echo one".to_string(),
            " |\n          echo two\n        shell: bash".to_string()
        ]
    );
}

#[test]
fn ci_runs_on_pull_requests_pushes_to_main_and_release_tags() {
    let flat = collapse_whitespace(&workflow());
    assert!(
        flat.contains("on: pull_request: push: branches: [main] tags: - \"v*\""),
        "{flat}"
    );
}

#[test]
fn a_newer_pull_request_run_cancels_the_older_one() {
    let workflow = workflow();
    let flat = collapse_whitespace(&workflow);
    assert!(
        flat.contains(
            "concurrency: group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.run_id }} cancel-in-progress: ${{ github.event_name == 'pull_request' }}"
        ),
        "{flat}"
    );
}

#[test]
fn the_rust_jobs_cache_the_build_and_use_the_pinned_toolchain() {
    let workflow = workflow();
    for name in ["build", "linux"] {
        let job = job(&workflow, name);
        assert!(job.contains("Swatinem/rust-cache@"), "{name}");
        assert!(job.contains("run: rustup toolchain install"), "{name}");
        assert!(
            job.contains("lookup-only: ${{ startsWith(github.ref, 'refs/tags/') }}"),
            "a release never restores the cache: {name}"
        );
        assert!(
            job.contains("save-if: ${{ github.ref == 'refs/heads/main' }}"),
            "{name}"
        );
    }
    assert!(!workflow.contains("rustup toolchain install stable"));
    assert!(!workflow.contains("rustup default"));
}

#[test]
fn tools_are_prebuilt_installs_pinned_to_a_version() {
    let workflow = workflow();
    let build = job(&workflow, "build");
    let install = steps(&build)
        .into_iter()
        .find(|step| step.contains("taiki-e/install-action@"))
        .expect("a prebuilt tool install");
    assert!(
        install.contains("tool: cargo-deny@0.22.3,cargo-about@0.9.3"),
        "{install}"
    );
    assert!(!workflow.contains("cargo install --locked cargo-audit"));
    assert!(!workflow.contains("cargo install --locked cargo-about"));
    assert!(!workflow.contains("cargo audit"));
}

#[test]
fn cargo_deny_checks_advisories_licenses_and_sources_before_the_build() {
    let build = job(&workflow(), "build");
    let deny = build
        .find("run: cargo deny --locked check advisories licenses sources")
        .expect("cargo deny runs in the build job");
    let built = build.find("cargo build --release").unwrap();
    assert!(deny < built);
}

/// The quoted strings of the `name = [ ... ]` array in a TOML text.
fn toml_strings(text: &str, name: &str) -> Vec<String> {
    let (_, rest) = text
        .split_once(&format!("{name} = ["))
        .unwrap_or_else(|| panic!("no {name} array"));
    let (array, _) = rest.split_once(']').expect("the array is closed");
    let mut values: Vec<String> = array
        .split(',')
        .map(|value| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
        .collect();
    values.sort();
    values
}

#[test]
fn deny_accepts_the_licenses_of_about_toml_and_crates_io_only() {
    let deny = read("deny.toml");
    assert_eq!(
        toml_strings(&deny, "allow"),
        toml_strings(&read("about.toml"), "accepted")
    );
    assert!(deny.contains("unused-allowed-license = \"allow\""));
    assert!(deny.contains("targets = [\"x86_64-pc-windows-msvc\"]"));
    for wanted in [
        "unknown-registry = \"deny\"",
        "unknown-git = \"deny\"",
        "allow-registry = [\"https://github.com/rust-lang/crates.io-index\"]",
        "allow-git = []",
        "yanked = \"deny\"",
    ] {
        assert!(deny.contains(wanted), "{wanted}");
    }
}

#[test]
fn a_linux_job_tests_lints_and_checks_the_format() {
    let workflow = workflow();
    let linux = job(&workflow, "linux");
    assert!(linux.contains("    runs-on: ubuntu-latest\n"), "{linux}");
    assert!(linux.contains("    timeout-minutes: "), "{linux}");
    assert!(
        collapse_whitespace(&linux).contains("permissions: contents: read steps:"),
        "{linux}"
    );
    for wanted in [
        "run: cargo fmt --all --check",
        "run: cargo clippy --workspace --locked -- -D warnings",
        "run: cargo test --workspace --locked",
    ] {
        assert!(linux.contains(wanted), "{wanted}: {linux}");
    }
}

#[test]
fn the_job_summary_lists_the_largest_crates_with_cargo_bloat() {
    let build = job(&workflow(), "build");
    let bloat = step(&build, "Write the largest crates to the job summary");
    let flat = collapse_whitespace(&bloat);
    for wanted in [
        "cargo install --locked cargo-bloat@0.12.1",
        "cargo bloat --release --locked --target x86_64-pc-windows-msvc -p Dongleless --bin Dongleless --crates -n 20 --target-dir target/bloat",
        "## Largest crates",
        "$env:GITHUB_STEP_SUMMARY",
    ] {
        assert!(flat.contains(wanted), "{wanted} is missing from {flat}");
    }
}

#[test]
fn the_sbom_is_made_with_a_pinned_syft() {
    let build = job(&workflow(), "build");
    let sbom = steps(&build)
        .into_iter()
        .find(|step| step.contains("anchore/sbom-action@"))
        .expect("an SBOM step");
    assert!(sbom.contains("syft-version: v1.57.2"), "{sbom}");
}

#[test]
fn the_secret_scan_runs_once_per_pull_request_and_on_main() {
    let flat = collapse_whitespace(&read(".github/workflows/secrets.yml"));
    assert!(
        flat.contains("on: workflow_call: permissions: {}"),
        "{flat}"
    );
    let call = collapse_whitespace(&job(&workflow(), "secrets"));
    assert!(
        call.contains("uses: $/.github/workflows/secrets.yml permissions: contents: read"),
        "{call}"
    );
}

/// The text of the step that upgrades the previous release.
fn upgrade_block() -> String {
    collapse_whitespace(&run_block_with(&workflow(), "gh release download"))
}

#[test]
fn ci_upgrades_the_previous_release_with_the_updaters_arguments() {
    let block = upgrade_block();
    let order = [
        "gh release download --repo aeternus-oss/dongleless --pattern 'Dongleless-Setup-*.exe' --pattern SHA256SUMS",
        "throw \"$previous does not match SHA256SUMS\"",
        "Start-Process $previous -ArgumentList ($quiet",
        "throw 'The previous release did not start its tray'",
        "$entryBefore = Get-ItemPropertyValue -Path $runKey -Name Dongleless",
        "$updaterArguments = @('/SILENT', '/SP-', '/SUPPRESSMSGBOXES', '/NORESTART')",
        "Start-Process \"dist/Dongleless-Setup-$env:APP_VERSION.exe\" -ArgumentList ($updaterArguments",
        "if ($trays.Count -ne 1) { throw",
        "Start-Process $installed -ArgumentList '--version'",
        "if ($printed -ne $env:APP_VERSION)",
        "if ($entryAfter -ne $entryBefore) { throw",
        "Start-Process $uninstaller -ArgumentList ($quiet",
        "throw \"The uninstaller left $left in $folder\"",
    ];
    let mut from = 0;
    for step in order {
        let found = block[from..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} is missing or out of order in {block}"));
        from += found + step.len();
    }
    assert!(!block.contains("Stop-Process"), "{block}");
    assert!(
        read("src/update.rs").contains(
            "pub const SETUP_ARGUMENTS: [&str; 4] = [\"/SILENT\", \"/SP-\", \"/SUPPRESSMSGBOXES\", \"/NORESTART\"];"
        ),
        "the step uses the updater's arguments"
    );
}

#[test]
fn the_upgrade_step_reads_releases_with_the_job_token_only() {
    let build = job(&workflow(), "build");
    let upgrade = step(&build, "Upgrade the previous release to the new setup");
    assert!(
        upgrade.contains("GH_TOKEN: ${{ github.token }}"),
        "{upgrade}"
    );
    assert!(!upgrade.contains("secrets."), "{upgrade}");
}

#[test]
fn ci_installs_into_a_non_ascii_folder_runs_the_version_and_uninstalls() {
    let block = collapse_whitespace(&run_block_with(&workflow(), "/DIR="));
    let order = [
        "$folder = Join-Path $env:LOCALAPPDATA 'Programs\\Dönglelèss Ñandú 测试'",
        "Start-Process \"dist/Dongleless-Setup-$env:APP_VERSION.exe\" -ArgumentList ($quiet + @('/SP-', \"/DIR=`\"$folder`\"\"",
        "Start-Process $installed -ArgumentList '--version'",
        "if ($printed -ne $env:APP_VERSION)",
        "Start-Process $uninstaller -ArgumentList ($quiet",
        "if (Test-Path -LiteralPath $installed) { throw",
    ];
    let mut from = 0;
    for step in order {
        let found = block[from..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} is missing or out of order in {block}"));
        from += found + step.len();
    }
}

#[test]
fn the_installs_run_after_the_fresh_install_test_and_before_the_artifact_is_uploaded() {
    let build = job(&workflow(), "build");
    let fresh = build
        .find("- name: Install, run and uninstall the setup")
        .unwrap();
    let upgrade = build
        .find("- name: Upgrade the previous release to the new setup")
        .unwrap();
    let non_ascii = build
        .find("- name: Install into a folder with non-ASCII characters")
        .unwrap();
    let uploaded = build
        .find("- uses: actions/upload-artifact@")
        .expect("the build uploads its artifact");
    assert!(fresh < upgrade && upgrade < non_ascii && non_ascii < uploaded);
}

#[test]
fn the_release_uploads_the_same_setup_under_a_versionless_name() {
    let release = job(&workflow(), "release");
    let copy = collapse_whitespace(&step(&release, "Copy the setup to the versionless name"));
    assert!(
        copy.contains(
            "run: cp -- \"$ASSETS_DIR/Dongleless-Setup-$VERSION.exe\" \"$ASSETS_DIR/Dongleless-Setup.exe\""
        ),
        "{copy}"
    );
    let steps = steps(&release);
    let copied = steps
        .iter()
        .position(|step| step.starts_with("name: Copy the setup to the versionless name"))
        .unwrap();
    let summed = steps
        .iter()
        .position(|step| step.starts_with("name: Write SHA256SUMS"))
        .unwrap();
    assert!(copied < summed, "SHA256SUMS lists the versionless setup");
}

#[test]
fn the_release_notes_start_with_the_changelog_section() {
    let release = job(&workflow(), "release");
    assert!(
        steps(&release)
            .iter()
            .any(|step| step.contains("actions/download-artifact@")
                && step.contains("name: release-notes")),
        "{release}"
    );
    let notes = step(&release, "Write the release notes");
    assert!(
        notes.contains("SECTION_FILE: ${{ runner.temp }}/release-notes/changelog-section.md"),
        "{notes}"
    );
    let flat = collapse_whitespace(&notes);
    let order = [
        "if [ ! -s \"$SECTION_FILE\" ]; then",
        "exit 1",
        "cat \"$SECTION_FILE\" > \"$NOTES_FILE\"",
        "cat >> \"$NOTES_FILE\" <<NOTES",
        "Download \\`Dongleless-Setup-$VERSION.exe\\` and run it.",
        "## Verify the download",
    ];
    let mut from = 0;
    for wanted in order {
        let found = flat[from..]
            .find(wanted)
            .unwrap_or_else(|| panic!("{wanted} is missing or out of order in {flat}"));
        from += found + wanted.len();
    }
}

#[test]
fn publishing_an_existing_release_again_only_warns() {
    let release = job(&workflow(), "release");
    let create = collapse_whitespace(&run_block_with(&release, "gh release create"));
    let check =
        "if gh release view \"$REF_NAME\" --repo \"$GITHUB_REPOSITORY\" > /dev/null 2>&1; then";
    let warning = "echo \"::warning title=Release exists::";
    for wanted in [check, warning, "exit 0"] {
        assert!(create.contains(wanted), "{wanted} is missing from {create}");
    }
    assert!(create.find(check) < create.find("gh release create"));
    assert!(create.contains("--latest"), "{create}");
}

#[test]
fn the_smoke_job_checks_what_the_release_published() {
    let workflow = workflow();
    let smoke = job(&workflow, "smoke");
    let smoke_header = header(&smoke);
    for wanted in [
        "    needs: [build, release]\n",
        "startsWith(github.ref, 'refs/tags/v')",
        "    runs-on: ubuntu-latest\n",
        "    permissions:\n      contents: read\n      attestations: read\n",
    ] {
        assert!(
            smoke_header.contains(wanted),
            "{wanted} is missing from {smoke_header}"
        );
    }
    assert!(!smoke.contains("secrets."), "{smoke}");
    assert!(!smoke.contains("rust-cache"), "{smoke}");
    let download = collapse_whitespace(&step(&smoke, "Download the published assets"));
    for wanted in [
        "if [ \"$VISIBILITY\" = \"public\" ]; then",
        "https://github.com/$GITHUB_REPOSITORY/releases/latest/download/Dongleless-Setup.exe",
        "gh release download \"$REF_NAME\" --repo \"$GITHUB_REPOSITORY\"",
    ] {
        assert!(
            download.contains(wanted),
            "{wanted} is missing from {download}"
        );
    }
    let sums = collapse_whitespace(&step(&smoke, "Check SHA256SUMS"));
    for wanted in [
        "sha256sum -c SHA256SUMS",
        "Dongleless-Setup.exe",
        "cmp -- \"Dongleless-Setup-$VERSION.exe\" Dongleless-Setup.exe",
        "cmp -- Dongleless-Setup.exe latest/Dongleless-Setup.exe",
    ] {
        assert!(sums.contains(wanted), "{wanted} is missing from {sums}");
    }
    let signature = step(&smoke, "Check the minisign signature");
    assert!(
        signature.contains(
            "target/release/xtask verify-setup \"$RUNNER_TEMP/published/Dongleless-Setup-$VERSION.exe\" \"$VERSION\""
        ),
        "{signature}"
    );
    let attestation = step(&smoke, "Check the build provenance attestation");
    assert!(
        attestation.contains("if: github.event.repository.visibility == 'public'"),
        "{attestation}"
    );
    assert!(
        attestation.contains("gh attestation verify"),
        "{attestation}"
    );
    let latest = collapse_whitespace(&step(&smoke, "Check that releases/latest is the new tag"));
    for wanted in [
        "gh api \"repos/$GITHUB_REPOSITORY/releases/latest\" --jq .tag_name",
        "if [ \"$latest\" = \"$REF_NAME\" ]; then",
        "exit 1",
    ] {
        assert!(latest.contains(wanted), "{wanted} is missing from {latest}");
    }
}
