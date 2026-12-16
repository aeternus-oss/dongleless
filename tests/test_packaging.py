"""Checks that pyserial stays the only runtime dependency and UPX stays off."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = (ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8")
PYPROJECT = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
REMOVED_LIBRARIES = ("pystray", "pillow", "psutil")


def test_pyserial_is_the_only_runtime_dependency():
    dependencies = re.search(
        r"^dependencies = \[(.*?)\]", PYPROJECT, re.MULTILINE | re.DOTALL
    )
    assert dependencies
    assert re.findall(r'"([^"]+)"', dependencies.group(1)) == ["pyserial"]


def test_build_environment_installs_only_pyinstaller_and_pyserial():
    installs = re.findall(r"uv pip install --python \S+ (.+)", WORKFLOW)
    assert installs == ["pyinstaller pyserial"]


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
