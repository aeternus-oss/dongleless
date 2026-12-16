"""What the tray says, in the Windows display language, read from the Fluent files in `locales/`."""

import ctypes
import logging
import re
import sys
from pathlib import Path

FALLBACK = "en"
# PyInstaller unpacks bundled data under sys._MEIPASS; a checkout keeps it at the repository root.
LOCALES_DIR = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent.parent)) / "locales"
TRAY_FILE = "tray.ftl"
MUI_LANGUAGE_NAME = 0x8

MESSAGE = re.compile(r"(?P<key>[A-Za-z][A-Za-z0-9_-]*) *= *(?P<value>\S.*)")
PLACEABLE = re.compile(r"\{ *\$[A-Za-z][A-Za-z0-9_-]* *\}")

logger = logging.getLogger(__name__)


def parse_ftl(text: str) -> dict[str, str]:
    """Read the Fluent subset the locales use: one-line messages, comments and `{ $name }`."""
    messages: dict[str, str] = {}
    for number, line in enumerate(text.splitlines(), start=1):
        if not line.strip() or line.startswith("#"):
            continue
        match = MESSAGE.fullmatch(line.rstrip())
        if match is None:
            raise ValueError(f"Cannot read line {number}: {line!r}")
        key, value = match["key"], match["value"]
        if re.search(r"[{}]", PLACEABLE.sub("", value)):
            raise ValueError(f"Unsupported placeable on line {number}: {line!r}")
        if key in messages:
            raise ValueError(f"Repeated key {key!r} on line {number}")
        messages[key] = value
    return messages


def choose(preferred: list[str], available: list[str]) -> str:
    """Pick the locale for the user's languages, most preferred first."""
    locales = {tag.casefold(): tag for tag in available}
    for language in preferred:
        match = _match(language.casefold(), locales)
        if match is not None:
            return match
    return FALLBACK


def _match(language: str, locales: dict[str, str]) -> str | None:
    base = language.partition("-")[0]
    # Simplified Chinese is the only Chinese shipped, and it must not stand in for Traditional.
    if base == "zh":
        simplified = language in ("zh-cn", "zh-sg") or language.startswith("zh-hans")
        return locales.get("zh-hans") if simplified else None
    if language in locales:
        return locales[language]
    if base in locales:
        return locales[base]
    return next((locales[tag] for tag in sorted(locales) if tag.partition("-")[0] == base), None)


def preferred_languages(kernel32=None) -> list[str]:
    """The user's display languages as tags such as `pt-BR`, most preferred first."""
    if kernel32 is None:
        kernel32 = ctypes.WinDLL("kernel32")
    count, size = ctypes.c_ulong(), ctypes.c_ulong()
    read = kernel32.GetUserPreferredUILanguages
    # The first call only reports how much room the names need.
    if read(MUI_LANGUAGE_NAME, ctypes.byref(count), None, ctypes.byref(size)):
        names = ctypes.create_unicode_buffer(size.value)
        if read(MUI_LANGUAGE_NAME, ctypes.byref(count), names, ctypes.byref(size)):
            return [name for name in names[: size.value].split("\0") if name]
    logger.warning("Cannot read the preferred languages; using %s", FALLBACK)
    return []


def load(tag: str, root: Path = LOCALES_DIR) -> dict[str, str]:
    """The tray texts of a locale, with English for whatever it lacks."""
    words = _read(root / FALLBACK / TRAY_FILE)
    if tag != FALLBACK:
        words.update(_read(root / tag / TRAY_FILE))
    return words


def for_user() -> dict[str, str]:
    available = [path.parent.name for path in LOCALES_DIR.glob(f"*/{TRAY_FILE}")]
    return load(choose(preferred_languages(), available))


def _read(path: Path) -> dict[str, str]:
    return parse_ftl(path.read_text(encoding="utf-8-sig"))
