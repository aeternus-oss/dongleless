"""Checks that the installer, the build workflow and the program agree."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = (ROOT / "installer" / "dongleless.iss").read_text(encoding="utf-8")
FETCH = (ROOT / "installer" / "fetch-com0com.ps1").read_text(encoding="utf-8")
WORKFLOW = (ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8")
PORTS = (ROOT / "dongleless" / "ports.py").read_text(encoding="utf-8")

COM0COM_URL = (
    "https://sourceforge.net/projects/com0com/files/com0com/2.2.2.0/"
    "com0com-2.2.2.0-x64-fre-signed.zip/download"
)
COM0COM_SHA1 = "91f07a4a4a34f2162057c128f5afebe05e074156"


def _define(name: str) -> str:
    match = re.search(rf'^#define {name} "?([^"\n]*)"?$', SCRIPT, re.MULTILINE)
    assert match, f"{name} is not defined in dongleless.iss"
    return match.group(1)


def test_blocked_exit_code_matches_the_port_setup():
    port_setup_code = re.search(r"^BLOCKED_EXIT_CODE = (\d+)$", PORTS, re.MULTILINE)
    assert port_setup_code
    assert _define("DriverBlockedExitCode") == port_setup_code.group(1)


def test_installer_runs_the_program_setup_in_both_directions():
    assert "'setup install'" in SCRIPT
    assert "'setup uninstall'" in SCRIPT


def test_com0com_goes_where_the_port_setup_looks_for_it():
    assert _define("Com0comFolder") == "{commonpf64}\\com0com"
    searched = re.findall(r'"(ProgramFiles[^"]*)"', PORTS)
    assert "ProgramFiles" in searched


def test_logon_entry_starts_the_program_for_every_user():
    assert re.search(
        r"Root: HKLM; Subkey: \"Software\\Microsoft\\Windows\\CurrentVersion\\Run\"; "
        r"ValueType: string; ValueName: \"\{#AppName\}\"; "
        r"ValueData: \"\"\"\{app\}\\\{#AppExe\}\"\"\"; Flags: uninsdeletevalue",
        SCRIPT,
    )


def test_com0com_is_removed_only_when_the_installer_added_it():
    assert "Com0comInstalledBy" in SCRIPT
    assert re.search(r"if InstalledCom0comHere then\s+UninstallCom0com", SCRIPT)


def test_driver_messages_never_suggest_weakening_windows():
    lowered = SCRIPT.lower()
    for phrase in ("secure boot", "test signing", "testsigning", "bcdedit"):
        assert phrase not in lowered


def test_com0com_download_is_pinned_and_verified():
    assert COM0COM_URL in FETCH
    assert COM0COM_SHA1 in FETCH
    assert "Get-FileHash" in FETCH and "SHA1" in FETCH


def test_workflow_builds_on_pull_requests_and_releases_tags():
    assert re.search(r"^  pull_request:", WORKFLOW, re.MULTILINE)
    assert re.search(r"tags:\s*\n\s*- \"v\*\"", WORKFLOW)
    assert "runs-on: windows-" in WORKFLOW
    assert "fetch-com0com.ps1" in WORKFLOW
    assert "pyinstaller" in WORKFLOW.lower()
    assert "ISCC" in WORKFLOW
    assert "actions/upload-artifact" in WORKFLOW
    assert "if: startsWith(github.ref, 'refs/tags/v')" in WORKFLOW


def test_com0com_setup_uses_an_unpredictable_admin_only_temp_folder():
    assert "setup-temp" not in SCRIPT
    assert "Random(" in SCRIPT and "/inheritance:r" in SCRIPT


def test_uninstall_closes_connect_before_removing_the_port_pair():
    assert re.search(r"CloseConnect;\s+RemovePortPair;", SCRIPT)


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
    assert "Start-Process dist/Dongleless/Dongleless.exe -ArgumentList setup" in WORKFLOW
