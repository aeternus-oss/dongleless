"""Checks that the program has no runtime dependency and UPX stays off."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = (ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8")
PYPROJECT = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
REMOVED_LIBRARIES = ("pystray", "pillow", "psutil", "pyserial")


def test_the_program_has_no_runtime_dependency():
    assert re.search(r"^dependencies = \[\]$", PYPROJECT, re.MULTILINE)


def test_the_version_is_0_3_0():
    assert re.search(r'^version = "0\.3\.0"$', PYPROJECT, re.MULTILINE)


def test_build_environment_installs_only_pyinstaller():
    installs = re.findall(r"uv pip install --python \S+ (.+)", WORKFLOW)
    assert installs == ["pyinstaller"]


def test_removed_libraries_are_not_shipped_or_declared():
    shipped = (
        "pyproject.toml",
        ".github/workflows/build.yml",
        "THIRD_PARTY_NOTICES.md",
        "installer/collect_licenses.py",
    )
    for name in shipped:
        text = (ROOT / name).read_text(encoding="utf-8").lower()
        for library in REMOVED_LIBRARIES:
            assert library not in text, f"{library} is named in {name}"


def test_pyinstaller_never_packs_with_upx():
    assert "--noupx" in WORKFLOW


def _readme_outside_upgrade_note(name: str, heading: str) -> str:
    text = (Path(__file__).resolve().parent.parent / name).read_text(encoding="utf-8")
    before, _, rest = text.partition(f"### {heading}")
    _, _, after = rest.partition("\n## ")
    return before + after


def test_readmes_mention_com0com_only_in_the_upgrade_note_and_name_inspect_connect():
    for name, heading in (("README.md", "Upgrading from 0.2"), ("README.es.md", "Actualizar desde 0.2")):
        text = (Path(__file__).resolve().parent.parent / name).read_text(encoding="utf-8")
        assert f"### {heading}" in text
        assert "com0com" not in _readme_outside_upgrade_note(name, heading).lower()
        assert "inspect-connect" in text
