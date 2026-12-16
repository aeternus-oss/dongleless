import re
from pathlib import Path

import pytest

from dongleless import texts

TAGS = {"en", "es", "pt-BR", "ru", "fr", "de", "ja", "it", "pl", "ko", "zh-Hans", "ro"}
HAND_WRITTEN = {"en", "es"}
MACHINE_HEADER = "# Machine-translated. Corrections welcome."
WINDOWS_TOOLTIP_LIMIT = 127
STATES = ["ready", "waiting", "not_installed", "blocked", "missing", "error"]
VARIABLE = re.compile(r"\$([A-Za-z][A-Za-z0-9_-]*)")


def problems(root: Path) -> list[str]:
    """Everything wrong with the .ftl files under `root`, each naming its file and key."""
    found = []
    for path in sorted(root.glob("*/*.ftl")):
        name = f"{path.parent.name}/{path.name}"
        try:
            words = texts.parse_ftl(path.read_text(encoding="utf-8-sig"))
            english = texts.parse_ftl((root / "en" / path.name).read_text(encoding="utf-8-sig"))
        except (OSError, ValueError) as error:
            found.append(f"{name}: {error}")
            continue
        found += [f"{name}: missing key {key}" for key in english.keys() - words.keys()]
        found += [f"{name}: unknown key {key}" for key in words.keys() - english.keys()]
        for key in english.keys() & words.keys():
            if sorted(VARIABLE.findall(words[key])) != sorted(VARIABLE.findall(english[key])):
                found.append(f"{name}: key {key} has other placeables than English")
        if path.name == "tray.ftl":
            for key, value in words.items():
                if len(value.encode("utf-16-le")) // 2 > WINDOWS_TOOLTIP_LIMIT:
                    found.append(f"{name}: key {key} is too long for the tooltip")
    return found


def test_every_locale_file_matches_english():
    assert problems(texts.LOCALES_DIR) == []


def test_exactly_the_supported_locales_ship_tray_texts():
    assert {path.name for path in texts.LOCALES_DIR.iterdir()} == TAGS
    assert all((texts.LOCALES_DIR / tag / "tray.ftl").is_file() for tag in TAGS)


def test_translations_say_they_are_machine_made():
    for path in texts.LOCALES_DIR.glob("*/*.ftl"):
        if path.parent.name not in HAND_WRITTEN:
            assert path.read_text(encoding="utf-8").startswith(f"{MACHINE_HEADER}\n"), path


@pytest.mark.parametrize("tag", sorted(TAGS))
def test_every_state_has_its_own_sentence(tag):
    words = texts.load(tag)

    assert len({words[state] for state in STATES}) == len(STATES)


@pytest.mark.parametrize("tag", sorted(TAGS))
def test_the_blocked_driver_text_never_suggests_weakening_windows(tag):
    sentence = texts.load(tag)["blocked"].casefold()

    assert "com0com" in sentence
    for forbidden in ("secure boot", "arranque seguro", "test sign", "testsigning", "prueba"):
        assert forbidden not in sentence


@pytest.mark.parametrize(
    ("translation", "complaint"),
    [
        ("failed = Fallo\n", "es/tray.ftl: key failed has other placeables than English"),
        ("", "es/tray.ftl: missing key failed"),
        ("failed = { $code }\nextra = x\n", "es/tray.ftl: unknown key extra"),
        ("failed = { $code }" + "x" * 120 + "\n", "es/tray.ftl: key failed is too long for the tooltip"),
        ("failed\n", "es/tray.ftl: Cannot read line 1: 'failed'"),
    ],
)
def test_a_broken_translation_is_reported_by_file_and_key(tmp_path, translation, complaint):
    for tag, content in {"en": "failed = Failed with { $code }\n", "es": translation}.items():
        (tmp_path / tag).mkdir()
        (tmp_path / tag / "tray.ftl").write_text(content, encoding="utf-8")

    assert problems(tmp_path) == [complaint]
