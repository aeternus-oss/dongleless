"""Copy the license texts of everything frozen into Dongleless.exe."""

import argparse
import shutil
import sys
import sysconfig
from importlib import metadata
from pathlib import Path

# pyserial's wheel carries no license file, so its text lives in installer/licenses.
PACKAGES = ("psutil", "pillow", "pystray", "six", "pyinstaller")
LICENSE_NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE")


def license_files(package: str) -> list[Path]:
    distribution = metadata.distribution(package)
    return [
        Path(distribution.locate_file(entry))
        for entry in distribution.files or []
        if entry.name.upper().startswith(LICENSE_NAMES)
        and any(part.endswith(".dist-info") for part in entry.parts)
    ]


def python_license() -> Path:
    for folder in (Path(sys.base_prefix), Path(sysconfig.get_path("stdlib"))):
        if (path := folder / "LICENSE.txt").is_file():
            return path
    raise FileNotFoundError("Python's LICENSE.txt was not found")


def collect(destination: Path) -> None:
    destination.mkdir(parents=True, exist_ok=True)
    shutil.copy(python_license(), destination / "python.txt")
    shutil.copy(Path(__file__).parent / "licenses" / "pyserial.txt", destination)
    for package in PACKAGES:
        files = license_files(package)
        if not files:
            raise FileNotFoundError(f"No license file found for {package}")
        for path in files:
            shutil.copy(path, destination / f"{package}-{path.name.removesuffix('.txt')}.txt")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("destination", type=Path)
    collect(parser.parse_args().destination)
