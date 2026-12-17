//! Checks that the installer, the build workflow and the program agree.
//!
//! Two Python checks no longer apply: the frozen entry point (`installer/launcher.py`) is gone
//! with PyInstaller, and the locales are embedded at build time instead of bundled with
//! `--add-data`. Their Rust counterparts are `the_installed_program_is_the_cargo_binary` and
//! `workflow_builds_the_rust_program`.

mod support;

use support::{
    all_workflows, collapse_whitespace, define, job, procedure, read, root, run_blocks, script,
    shipped_text_files, workflow,
};

const INNO_URL: &str =
    "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe";
const INNO_SHA256: &str = "8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0";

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
    for path in shipped_text_files() {
        let text = support::read_path(&path);
        for trace in driver_shipping_traces() {
            assert!(
                !text.contains(&trace),
                "{trace} is in {}",
                path.strip_prefix(root()).unwrap().display()
            );
        }
    }
    let script = ["fetch-", "com0com.ps1"].concat();
    assert!(!root().join("installer").join(script).exists());
}

#[test]
fn old_driver_is_removed_before_files_are_copied_only_when_dongleless_installed_it() {
    let script = script();
    let prepare = collapse_whitespace(&procedure(&script, "PrepareToInstall"));
    assert!(prepare.contains("if InstalledCom0comHere then RemoveOldDriver;"));
    let calls = script
        .lines()
        .filter(|line| line.starts_with(char::is_whitespace) && line.trim() == "RemoveOldDriver;")
        .count();
    assert_eq!(calls, 1);
    let installed_here = procedure(&script, "InstalledCom0comHere");
    assert!(installed_here.contains("'Com0comInstalledBy'"));
    assert!(installed_here.contains("(InstalledBy = '{#AppName}')"));
}

#[test]
fn old_driver_removal_runs_com0com_uninstaller_from_the_recorded_folder() {
    let script = script();
    let uninstall = procedure(&script, "UninstallCom0com");
    assert!(uninstall.contains("'Com0comFolder'"));
    assert!(uninstall.contains("uninstall.exe"));
    assert_eq!(define(&script, "Com0comFolder"), "{commonpf64}\\com0com");
}

#[test]
fn a_failed_old_driver_removal_warns_and_the_installation_goes_on() {
    let script = script();
    let remove = procedure(&script, "RemoveOldDriver");
    assert!(remove.contains("CloseConnect;"));
    assert!(remove.contains("CustomMessage('OldDriverRemovalFailed')"));
    assert!(remove.contains("mbInformation"));
    assert!(remove.contains("RegDeleteValue(HKLM, '{#StateKey}', 'Com0comInstalledBy')"));
    assert!(remove.contains("RegDeleteValue(HKLM, '{#StateKey}', 'Com0comFolder')"));
    let prepare = procedure(&script, "PrepareToInstall");
    assert!(prepare.contains("Result := '';"));
    assert!(!prepare.contains("Result := CustomMessage"));
}

#[test]
fn the_port_list_of_the_old_version_is_deleted() {
    let script = script();
    assert!(
        script.contains("DeleteFile(ExpandConstant('{commonappdata}\\{#AppName}\\ports.json'))")
    );
    assert!(procedure(&script, "PrepareToInstall").contains("DeleteOldPortList;"));
    assert!(procedure(&script, "CurUninstallStepChanged").contains("DeleteOldPortList;"));
}

#[test]
fn logon_entry_starts_the_program_for_every_user() {
    assert!(script().contains(
        "Root: HKLM; Subkey: \"Software\\Microsoft\\Windows\\CurrentVersion\\Run\"; \
         ValueType: string; ValueName: \"{#AppName}\"; \
         ValueData: \"\"\"{app}\\{#AppExe}\"\"\"; Flags: uninsdeletevalue"
    ));
}

#[test]
fn driver_messages_never_suggest_weakening_windows() {
    let lowered = script().to_lowercase();
    for phrase in ["secure boot", "test signing", "testsigning", "bcdedit"] {
        assert!(!lowered.contains(phrase), "{phrase}");
    }
}

#[test]
fn workflow_builds_on_pull_requests_and_releases_tags() {
    let workflow = workflow();
    assert!(workflow
        .lines()
        .any(|line| line.starts_with("  pull_request:")));
    assert!(collapse_whitespace(&workflow).contains("tags: - \"v*\""));
    assert!(workflow.contains("runs-on: windows-"));
    assert!(workflow.contains("ISCC"));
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
fn com0com_uninstaller_uses_an_unpredictable_admin_only_temp_folder() {
    let script = script();
    assert!(!script.contains("setup-temp"));
    assert!(script.contains("Random(") && script.contains("/inheritance:r"));
}

#[test]
fn uninstall_closes_connect_before_removing_the_old_driver() {
    assert!(collapse_whitespace(&script())
        .contains("CloseConnect; if InstalledCom0comHere then UninstallCom0com"));
}

#[test]
fn license_texts_are_installed() {
    assert!(script().contains(
        "Source: \"..\\THIRD_PARTY_NOTICES.md\"; DestDir: \"{app}\"; \
         DestName: \"THIRD_PARTY_NOTICES.txt\""
    ));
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
    assert!(notices.contains("Apache License") && notices.contains("tungstenite"));
    let readme = read("README.md");
    assert!(readme.contains("SmartScreen") && readme.to_lowercase().contains("not affiliated"));
}

#[test]
fn no_code_line_starts_with_a_bracket() {
    // Inno Setup reads such a line as a section tag and stops compiling.
    let script = script();
    let (_, code) = script
        .split_once("\n[Code]\n")
        .expect("dongleless.iss has a [Code] section");
    assert!(!code.lines().any(|line| line.trim_start().starts_with('[')));
}

#[test]
fn the_installed_program_is_the_cargo_binary() {
    let script = script();
    assert_eq!(define(&script, "AppExe"), "Dongleless.exe");
    let manifest = collapse_whitespace(&read("Cargo.toml"));
    assert!(manifest.contains("[[bin]] name = \"Dongleless\""));
}

#[test]
fn the_installer_ships_the_single_cargo_binary_at_version_0_4_0() {
    let script = script();
    assert_eq!(define(&script, "AppVersion"), "0.4.0");
    assert_eq!(
        define(&script, "ProgramExe"),
        format!(
            "..\\target\\x86_64-pc-windows-msvc\\release\\{}",
            define(&script, "AppExe")
        )
    );
    assert!(
        script.contains("Source: \"{#ProgramExe}\"; DestDir: \"{app}\"; Flags: ignoreversion\n")
    );
    assert!(!script.contains("ProgramDir") && !script.contains("recursesubdirs"));
    assert!(!script.to_lowercase().contains("pyinstaller"));
}

#[test]
fn an_upgrade_deletes_the_files_the_python_build_left_behind() {
    let script = script();
    let (_, after) = script.split_once("[InstallDelete]").unwrap();
    let section = after.split("\n[").next().unwrap();
    assert!(section.contains("Type: filesandordirs; Name: \"{app}\\_internal\""));
    assert!(section.contains("Type: filesandordirs; Name: \"{app}\\licenses\""));
}

#[test]
fn the_installer_version_matches_cargo_toml() {
    let manifest = read("Cargo.toml");
    let version_line = format!("version = \"{}\"", define(&script(), "AppVersion"));
    assert!(manifest.lines().any(|line| line == version_line));
}

#[test]
fn workflow_runs_the_installed_program_for_its_version() {
    let workflow = workflow();
    assert!(workflow.contains("Dongleless.exe --version"));
    assert!(!workflow.contains("-ArgumentList not-a-command"));
}

#[test]
fn every_action_is_pinned_to_a_full_sha_with_a_version_comment() {
    for (name, workflow) in all_workflows() {
        let uses: Vec<&str> = workflow
            .lines()
            .filter_map(|line| line.split_once("uses:").map(|(_, rest)| rest))
            .collect();
        assert!(!uses.is_empty(), "{name}");
        for rest in uses {
            let rest = rest.trim_start();
            let (reference, comment) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            assert!(is_pinned_action(reference), "{name}: {reference}");
            assert!(
                is_version_comment(comment),
                "{name}: {reference}: {comment:?}"
            );
        }
    }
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
fn no_expression_is_expanded_inside_a_run_script() {
    for (name, workflow) in all_workflows() {
        let blocks = run_blocks(&workflow);
        assert!(!blocks.is_empty(), "{name}");
        for block in blocks {
            assert!(!block.contains("${{"), "{name}: {block}");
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
                "{name}"
            );
        }
    }
}

#[test]
fn build_job_reads_only_and_runs_on_windows_2025() {
    let workflow = workflow();
    let build = job(&workflow, "installer");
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
fn release_job_runs_only_for_tags_with_release_permissions() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    assert!(release.contains("if: startsWith(github.ref, 'refs/tags/v')"));
    for permission in ["contents: write", "id-token: write", "attestations: write"] {
        assert!(release.contains(permission), "{permission}");
    }
    assert!(release.contains("needs:"));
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
    assert!(release.contains("gh attestation verify"));
    assert!(release.contains("--repo aeternus-oss/dongleless"));
}

#[test]
fn build_summary_has_a_sizes_section() {
    let workflow = workflow();
    assert!(workflow.contains("## Sizes"));
    assert!(workflow.contains("GITHUB_STEP_SUMMARY"));
}

#[test]
fn workflows_are_linted_by_zizmor() {
    assert!(all_workflows()
        .values()
        .any(|workflow| workflow.contains("zizmorcore/zizmor-action@")));
}

#[test]
fn dependabot_updates_the_actions() {
    let dependabot = read(".github/dependabot.yml");
    assert!(dependabot.contains("version: 2"));
    assert!(dependabot.contains("package-ecosystem: \"github-actions\""));
}

#[test]
fn inno_setup_7_download_is_pinned_and_verified() {
    let fetch = read("installer/fetch-innosetup.ps1");
    assert!(fetch.contains(INNO_URL));
    assert!(fetch.contains(INNO_SHA256));
    assert!(fetch.contains("Get-FileHash") && fetch.contains("SHA256"));
    assert!(fetch.contains("/VERYSILENT"));
    assert!(workflow().contains("fetch-innosetup.ps1"));
}

#[test]
fn installer_signs_only_when_a_sign_tool_is_defined() {
    let script = format!("\n{}\n", script());
    assert!(script.contains(
        "\n#ifdef SignToolName\nSignTool={#SignToolName}\nSignedUninstaller=yes\n#endif\n"
    ));
}

#[test]
fn an_upgrade_deletes_the_driver_files_0_2_left_behind() {
    let script = script();
    let (_, after) = script
        .split_once("[InstallDelete]")
        .expect("dongleless.iss has an [InstallDelete] section");
    let section = after.split("\n[").next().unwrap();
    assert!(section.contains("Name: \"{app}\\com0com\""));
    assert!(section.contains("Name: \"{app}\\licenses\\pyserial.txt\""));
    assert!(script.find("[InstallDelete]").unwrap() < script.find("[Icons]").unwrap());
}

#[test]
fn support_helpers_read_procedures_jobs_and_run_blocks() {
    let pascal = "procedure Foo;\nbegin\n  Bar;\nend;\nprocedure FooBar;\nend;\n";
    assert_eq!(
        procedure(pascal, "Foo"),
        "procedure Foo;\nbegin\n  Bar;\nend;"
    );
    assert_eq!(procedure(pascal, "FooBar"), "procedure FooBar;\nend;");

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
