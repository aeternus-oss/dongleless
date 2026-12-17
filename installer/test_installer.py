"""Checks that the installer, the build workflow and the program agree."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = (ROOT / "installer" / "dongleless.iss").read_text(encoding="utf-8")
WORKFLOWS_DIR = ROOT / ".github" / "workflows"
WORKFLOW = (WORKFLOWS_DIR / "build.yml").read_text(encoding="utf-8")
ALL_WORKFLOWS = {
    path.name: path.read_text(encoding="utf-8") for path in sorted(WORKFLOWS_DIR.glob("*.yml"))
}
FETCH_INNO = (ROOT / "installer" / "fetch-innosetup.ps1").read_text(encoding="utf-8")
# Split so that this file does not contain what it forbids.
DRIVER_SHIPPING_TRACES = (
    "com0com-setup" + ".exe",
    "setup " + "install",
    "setup " + "uninstall",
    "fetch-" + "com0com",
)

INNO_URL = "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe"
INNO_SHA256 = "8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0"


def _define(name: str) -> str:
    match = re.search(rf'^#define {name} "?([^"\n]*)"?$', SCRIPT, re.MULTILINE)
    assert match, f"{name} is not defined in dongleless.iss"
    return match.group(1)


def _shipped_text_files():
    for folder in (ROOT / "installer", ROOT / ".github"):
        for path in sorted(folder.rglob("*")):
            if path.is_file() and path.suffix in {".iss", ".py", ".ps1", ".yml", ".txt", ".md"}:
                yield path


def test_no_driver_is_shipped_or_set_up():
    for path in _shipped_text_files():
        text = path.read_text(encoding="utf-8")
        for trace in DRIVER_SHIPPING_TRACES:
            assert trace not in text, f"{trace} is in {path.relative_to(ROOT)}"
    assert not (ROOT / "installer" / ("fetch-" + "com0com.ps1")).exists()


def _procedure(name: str) -> str:
    match = re.search(
        rf"^(?:procedure|function) {name}\b.*?^end;$", SCRIPT, re.MULTILINE | re.DOTALL
    )
    assert match, f"{name} is not defined in dongleless.iss"
    return match.group(0)


def test_old_driver_is_removed_before_files_are_copied_only_when_dongleless_installed_it():
    prepare = _procedure("PrepareToInstall")
    assert re.search(r"if InstalledCom0comHere then\s+RemoveOldDriver;", prepare)
    assert len(re.findall(r"^\s+RemoveOldDriver;", SCRIPT, re.MULTILINE)) == 1
    installed_here = _procedure("InstalledCom0comHere")
    assert "'Com0comInstalledBy'" in installed_here
    assert "(InstalledBy = '{#AppName}')" in installed_here


def test_old_driver_removal_runs_com0com_uninstaller_from_the_recorded_folder():
    uninstall = _procedure("UninstallCom0com")
    assert "'Com0comFolder'" in uninstall
    assert "uninstall.exe" in uninstall
    assert _define("Com0comFolder") == "{commonpf64}\\com0com"


def test_a_failed_old_driver_removal_warns_and_the_installation_goes_on():
    remove = _procedure("RemoveOldDriver")
    assert "CloseConnect;" in remove
    assert "CustomMessage('OldDriverRemovalFailed')" in remove
    assert "mbInformation" in remove
    assert re.search(r"RegDeleteValue\(HKLM, '\{#StateKey\}', 'Com0comInstalledBy'\)", remove)
    assert re.search(r"RegDeleteValue\(HKLM, '\{#StateKey\}', 'Com0comFolder'\)", remove)
    prepare = _procedure("PrepareToInstall")
    assert "Result := '';" in prepare
    assert "Result := CustomMessage" not in prepare


def test_the_port_list_of_the_old_version_is_deleted():
    assert "DeleteFile(ExpandConstant('{commonappdata}\\{#AppName}\\ports.json'))" in SCRIPT
    assert "DeleteOldPortList;" in _procedure("PrepareToInstall")
    assert "DeleteOldPortList;" in _procedure("CurUninstallStepChanged")


def test_logon_entry_starts_the_program_for_every_user():
    assert re.search(
        r"Root: HKLM; Subkey: \"Software\\Microsoft\\Windows\\CurrentVersion\\Run\"; "
        r"ValueType: string; ValueName: \"\{#AppName\}\"; "
        r"ValueData: \"\"\"\{app\}\\\{#AppExe\}\"\"\"; Flags: uninsdeletevalue",
        SCRIPT,
    )


def test_driver_messages_never_suggest_weakening_windows():
    lowered = SCRIPT.lower()
    for phrase in ("secure boot", "test signing", "testsigning", "bcdedit"):
        assert phrase not in lowered


def test_workflow_builds_on_pull_requests_and_releases_tags():
    assert re.search(r"^  pull_request:", WORKFLOW, re.MULTILINE)
    assert re.search(r"tags:\s*\n\s*- \"v\*\"", WORKFLOW)
    assert "runs-on: windows-" in WORKFLOW
    assert "pyinstaller" in WORKFLOW.lower()
    assert "ISCC" in WORKFLOW
    assert "actions/upload-artifact" in WORKFLOW
    assert "if: startsWith(github.ref, 'refs/tags/v')" in WORKFLOW


def test_com0com_uninstaller_uses_an_unpredictable_admin_only_temp_folder():
    assert "setup-temp" not in SCRIPT
    assert "Random(" in SCRIPT and "/inheritance:r" in SCRIPT


def test_uninstall_closes_connect_before_removing_the_old_driver():
    assert re.search(r"CloseConnect;\s+if InstalledCom0comHere then\s+UninstallCom0com", SCRIPT)


def test_license_texts_are_collected_and_installed():
    assert "collect_licenses.py" in WORKFLOW
    assert r"{app}\licenses" in SCRIPT


def test_repository_carries_licence_notices_and_user_instructions():
    assert "MIT License" in (ROOT / "LICENSE").read_text(encoding="utf-8")
    notices = (ROOT / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8")
    assert "GNU GENERAL PUBLIC LICENSE" in notices
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    assert "SmartScreen" in readme and "not affiliated" in readme.lower()


def test_no_code_line_starts_with_a_bracket():
    # Inno Setup reads such a line as a section tag and stops compiling.
    code = SCRIPT.split("\n[Code]\n", 1)[1]
    assert not re.search(r"^\s*\[", code, re.MULTILINE)


def test_the_frozen_entry_point_imports_the_program_statically():
    launcher = (ROOT / "installer" / "launcher.py").read_text(encoding="utf-8")
    assert "from dongleless.app import main" in launcher


def test_workflow_starts_the_frozen_program():
    assert "Start-Process dist/Dongleless/Dongleless.exe -ArgumentList not-a-command" in WORKFLOW


def _run_blocks(workflow: str) -> list[str]:
    """The text of every `run:` value, inline or block scalar."""
    lines = workflow.splitlines()
    blocks = []
    for index, line in enumerate(lines):
        match = re.match(r"^(\s*)(?:- )?run:(.*)$", line)
        if not match:
            continue
        indent = len(match.group(1))
        body = [match.group(2)]
        for following in lines[index + 1 :]:
            if following.strip() and len(following) - len(following.lstrip()) <= indent:
                break
            body.append(following)
        blocks.append("\n".join(body))
    return blocks


def _job(workflow: str, name: str) -> str:
    match = re.search(rf"^  {name}:\n(.*?)(?=^  \S|\Z)", workflow, re.MULTILINE | re.DOTALL)
    assert match, f"job {name} is missing"
    return match.group(1)


def test_every_action_is_pinned_to_a_full_sha_with_a_version_comment():
    for name, workflow in ALL_WORKFLOWS.items():
        uses = re.findall(r"uses:\s*(\S+)(.*)$", workflow, re.MULTILINE)
        assert uses, name
        for reference, rest in uses:
            assert re.fullmatch(r"[\w.-]+/[\w./-]+@[0-9a-f]{40}", reference), (name, reference)
            assert re.fullmatch(r"\s+# v\d+(\.\d+)*", rest), (name, reference, rest)


def test_no_expression_is_expanded_inside_a_run_script():
    for name, workflow in ALL_WORKFLOWS.items():
        blocks = _run_blocks(workflow)
        assert blocks, name
        for block in blocks:
            assert "${{" not in block, (name, block)


def test_workflows_start_with_no_permissions_and_checkouts_keep_no_credentials():
    for name, workflow in ALL_WORKFLOWS.items():
        assert re.search(r"^permissions: \{\}$", workflow, re.MULTILINE), name
        for checkout in re.finditer(r"uses: actions/checkout@.*\n((?:\s{8,}.*\n)*)", workflow):
            assert "persist-credentials: false" in checkout.group(1), name


def test_build_job_reads_only_and_runs_on_windows_2025():
    build = _job(WORKFLOW, "installer")
    assert "runs-on: windows-2025" in build
    assert re.search(r"permissions:\n\s+contents: read\n\s+(?:outputs|steps):", build)
    assert "write" not in build.split("steps:", 1)[0]
    assert "choco" not in WORKFLOW


def test_release_job_runs_only_for_tags_with_release_permissions():
    release = _job(WORKFLOW, "release")
    assert "if: startsWith(github.ref, 'refs/tags/v')" in release
    for permission in ("contents: write", "id-token: write", "attestations: write"):
        assert permission in release
    assert "needs:" in release
    assert "github.ref_name" not in "\n".join(_run_blocks(WORKFLOW))
    assert "REF_NAME: ${{ github.ref_name }}" in WORKFLOW


def test_release_publishes_checksums_sbom_and_provenance_with_instructions():
    release = _job(WORKFLOW, "release")
    assert "SHA256SUMS" in release
    assert "actions/attest-build-provenance@" in release
    assert "if: github.event.repository.visibility == 'public'" in release
    assert ".spdx.json" in WORKFLOW and "anchore/sbom-action@" in WORKFLOW
    assert "sha256sum -c SHA256SUMS --ignore-missing" in release
    assert "gh attestation verify" in release
    assert "--repo aeternus-oss/dongleless" in release


def test_build_summary_has_a_sizes_section():
    assert "## Sizes" in WORKFLOW
    assert "GITHUB_STEP_SUMMARY" in WORKFLOW


def test_frozen_program_bundles_the_locales():
    assert '--add-data "$env:GITHUB_WORKSPACE/locales;locales"' in WORKFLOW


def test_workflows_are_linted_by_zizmor():
    assert any("zizmorcore/zizmor-action@" in workflow for workflow in ALL_WORKFLOWS.values())


def test_dependabot_updates_the_actions():
    dependabot = (ROOT / ".github" / "dependabot.yml").read_text(encoding="utf-8")
    assert "version: 2" in dependabot
    assert 'package-ecosystem: "github-actions"' in dependabot


def test_inno_setup_7_download_is_pinned_and_verified():
    assert INNO_URL in FETCH_INNO
    assert INNO_SHA256 in FETCH_INNO
    assert "Get-FileHash" in FETCH_INNO and "SHA256" in FETCH_INNO
    assert "/VERYSILENT" in FETCH_INNO
    assert "fetch-innosetup.ps1" in WORKFLOW


def test_installer_signs_only_when_a_sign_tool_is_defined():
    assert re.search(
        r"^#ifdef SignToolName\nSignTool=\{#SignToolName\}\nSignedUninstaller=yes\n#endif$",
        SCRIPT,
        re.MULTILINE,
    )


def test_an_upgrade_deletes_the_driver_files_0_2_left_behind():
    section = SCRIPT.split("[InstallDelete]", 1)[1].split("\n[", 1)[0]
    assert 'Name: "{app}\\com0com"' in section
    assert 'Name: "{app}\\licenses\\pyserial.txt"' in section
    assert SCRIPT.index("[InstallDelete]") < SCRIPT.index("[Icons]")
