//! Checks that the build workflow builds the program, packs it with Velopack, installs it and
//! publishes every release asset with its checksum, SBOM and attestation.

mod support;

use support::{all_workflows, collapse_whitespace, job, read, root, run_blocks, workflow};

/// The `vpk` .NET tool must come from the same Velopack release as the `velopack` crate.
fn velopack_crate_version() -> String {
    let manifest = read("Cargo.toml");
    let line = manifest
        .lines()
        .find(|line| line.starts_with("velopack = "))
        .expect("Cargo.toml depends on velopack");
    let pinned = line.trim_start_matches("velopack = ").trim_matches('"');
    pinned
        .strip_prefix('=')
        .unwrap_or_else(|| panic!("velopack is not pinned with '=': {line}"))
        .to_string()
}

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
fn inno_setup_and_the_installer_folder_are_gone() {
    // Untracked leftovers such as `installer/__pycache__/` may stay in a checkout.
    let mut leftovers = Vec::new();
    let folder = root().join("installer");
    if folder.exists() {
        support::collect_files(&folder, &mut leftovers);
    }
    leftovers.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "iss" || extension == "ps1")
    });
    assert!(leftovers.is_empty(), "{leftovers:?}");
    let lowered = workflow().to_lowercase();
    for stale in ["iscc", "inno", "installer/", ".iss", "innosetup"] {
        assert!(!lowered.contains(stale), "{stale}");
    }
    for tag in support::locale_tags() {
        let source = root().join("locales").join(&tag).join("installer.ftl");
        assert!(!source.exists(), "{}", source.display());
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
    assert!(workflow.contains("vpk pack"));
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
fn vpk_is_pinned_to_the_velopack_crate_version() {
    let version = velopack_crate_version();
    let install = collapse_whitespace(&run_block_with(&workflow(), "dotnet tool install"));
    assert!(install.contains("vpk --version"), "{install}");
    assert!(
        install.contains(&format!("vpk --version {version} ")),
        "{install} does not pin vpk {version}"
    );
}

#[test]
fn an_earlier_velopack_release_is_downloaded_before_packing_when_one_exists() {
    let workflow = workflow();
    let download = workflow
        .find("vpk download github")
        .expect("the workflow runs vpk download github");
    let pack = workflow
        .find("vpk pack")
        .expect("the workflow runs vpk pack");
    assert!(download < pack);
    let block = collapse_whitespace(&run_block_with(&workflow, "vpk download github"));
    assert!(block.contains("releases.win.json"), "{block}");
    assert!(block.contains("--repoUrl"), "{block}");
    assert!(block.contains("--channel win"), "{block}");
    assert!(
        block.contains("No earlier Velopack release"),
        "the first Velopack release has none to download: {block}"
    );
}

#[test]
fn vpk_pack_builds_a_per_user_setup_with_a_start_menu_entry_from_the_cargo_binary() {
    let block = collapse_whitespace(&run_block_with(&workflow(), "vpk pack"));
    for option in [
        "--packId Dongleless",
        "--packTitle Dongleless",
        "--packVersion $env:APP_VERSION",
        "--mainExe Dongleless.exe",
        "--channel win",
        "--shortcuts StartMenuRoot",
        "--noPortable",
    ] {
        assert!(block.contains(option), "{option} is missing from {block}");
    }
    assert!(!block.contains("--msi"), "{block}");
    let manifest = collapse_whitespace(&read("Cargo.toml"));
    assert!(manifest.contains("[[bin]] name = \"Dongleless\""));
}

#[test]
fn the_package_carries_the_license_texts() {
    let workflow = workflow();
    assert!(workflow.contains("THIRD_PARTY_NOTICES.txt"));
    let stage = collapse_whitespace(&run_block_with(&workflow, "THIRD_PARTY_NOTICES.txt"));
    assert!(stage.contains("THIRD_PARTY_NOTICES.md"), "{stage}");
    assert!(
        stage.contains("Copy-Item LICENSE (Join-Path $package 'LICENSE.txt')"),
        "THIRD_PARTY_NOTICES.txt refers to the MIT license: {stage}"
    );
    assert!(stage.contains("Dongleless.exe"), "{stage}");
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
fn ci_installs_the_setup_silently_and_runs_the_installed_program_for_its_version() {
    let workflow = workflow();
    let block = collapse_whitespace(&run_block_with(&workflow, "--silent"));
    assert!(block.contains("Dongleless-win-Setup.exe"), "{block}");
    assert!(
        block.contains("Join-Path $env:LOCALAPPDATA 'Dongleless\\current\\Dongleless.exe'"),
        "{block}"
    );
    assert!(block.contains("'--version'"), "{block}");
    assert!(block.contains("Stop-Process"), "{block}");
    assert!(
        block.contains("'Dongleless\\current\\LICENSE.txt'"),
        "{block}"
    );
    assert!(
        block.contains("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
        "{block}"
    );
    assert!(block.contains("HKCU:"), "{block}");
    assert!(!workflow.contains("ProgramFiles"));
    assert!(!workflow.contains("-ArgumentList not-a-command"));
}

#[test]
fn ci_starts_the_tray_through_the_stub_the_sign_in_entry_names() {
    let block = collapse_whitespace(&run_block_with(&workflow(), "--silent"));
    let order = [
        "$stub = Join-Path $env:LOCALAPPDATA 'Dongleless\\Dongleless.exe'",
        "Test-Path $path",
        "if ($entry -ne ('\"' + $stub + '\"'))",
        "Start-Process $stub",
        "Where-Object { $_.Path -eq $installed }",
        "throw \"The stub did not start $installed within 30 seconds\"",
        "Stop-Process -Force",
        "'--version'",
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
fn the_stub_has_the_name_of_the_program_the_hook_starts() {
    // Velopack names the stub after --packTitle; the install hook points the sign-in entry at
    // the install folder's copy of the running program's file name.
    let block = collapse_whitespace(&run_block_with(&workflow(), "vpk pack"));
    assert!(block.contains("--packTitle Dongleless "), "{block}");
    assert!(block.contains("--mainExe Dongleless.exe "), "{block}");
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

#[test]
fn the_staged_feed_lists_only_the_assets_of_this_version() {
    let block = collapse_whitespace(&run_block_with(&workflow(), "$feed.Assets"));
    for name in [
        "releases.win.json",
        "assets.win.json",
        "RELEASES",
        "Dongleless-win-Setup.exe",
    ] {
        assert!(block.contains(name), "{name} is not staged: {block}");
    }
    assert!(block.contains("$_.Version -eq $env:APP_VERSION"), "{block}");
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
    for publishing in ["gh release", "vpk upload", "attest-build-provenance"] {
        assert!(!build.contains(publishing), "{publishing}");
    }
}

#[test]
fn release_job_runs_only_for_tags_with_release_permissions() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    assert!(release.contains("if: startsWith(github.ref, 'refs/tags/v')"));
    for permission in ["contents: write", "id-token: write", "attestations: write"] {
        assert!(release.contains(permission), "{permission}");
    }
    assert!(release.contains("needs: [zizmor, build]"));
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
    assert!(release.contains("gh attestation verify Dongleless-win-Setup.exe"));
    assert!(release.contains("--repo aeternus-oss/dongleless"));
}

#[test]
fn release_requires_the_velopack_assets_and_checks_every_uploaded_file() {
    let workflow = workflow();
    let release = job(&workflow, "release");
    let sums = collapse_whitespace(&run_block_with(&release, "> SHA256SUMS"));
    for name in [
        "Dongleless-win-Setup.exe",
        "releases.win.json",
        "assets.win.json",
        "RELEASES",
        "-full.nupkg",
    ] {
        assert!(sums.contains(name), "{name} is not required: {sums}");
    }
    assert!(sums.contains("sha256sum -- * > SHA256SUMS"), "{sums}");
    let create = collapse_whitespace(&run_block_with(&release, "gh release create"));
    assert!(create.contains("\"$ASSETS_DIR\"/*"), "{create}");
    assert!(!create.contains("Dongleless-Setup-"), "{create}");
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
