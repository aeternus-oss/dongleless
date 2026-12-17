"""Checks that the installer's languages and messages come from locales/*/installer.ftl."""

import re
from pathlib import Path

import generate_messages
import pytest

ROOT = Path(__file__).resolve().parent.parent
LOCALES_DIR = ROOT / "locales"
SCRIPT = (ROOT / "installer" / "dongleless.iss").read_text(encoding="utf-8")
MESSAGES_FILE = ROOT / "installer" / "messages.iss"
TAGS = {"en", "es", "pt-BR", "ru", "fr", "de", "ja", "it", "pl", "ko", "zh-Hans", "ro"}
# Files/Languages of Inno Setup 7.1.1, without the Unofficial folder.
INNO_OFFICIAL_FILES = {
    "Arabic", "Armenian", "BrazilianPortuguese", "Bulgarian", "Catalan", "ChineseSimplified",
    "ChineseTraditional", "Corsican", "Czech", "Danish", "Dutch", "Finnish", "French", "German",
    "Hebrew", "Hungarian", "Icelandic", "Italian", "Japanese", "Korean", "Lithuanian", "Norwegian",
    "Polish", "Portuguese", "Russian", "Slovak", "Slovenian", "Spanish", "Swedish", "Tamil", "Thai",
    "Turkish", "Ukrainian", "Uzbek",
}
INNO_IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def _write_locale(root: Path, tag: str, content: str) -> None:
    (root / tag).mkdir(parents=True)
    (root / tag / "installer.ftl").write_text(content, encoding="utf-8")


def test_committed_messages_match_the_locales():
    assert MESSAGES_FILE.read_text(encoding="utf-8") == generate_messages.render(LOCALES_DIR), (
        "installer/messages.iss is stale: run `uv run installer/generate_messages.py`"
    )


def test_a_changed_translation_makes_the_committed_file_stale(tmp_path):
    for tag in TAGS:
        source = (LOCALES_DIR / tag / "installer.ftl").read_text(encoding="utf-8")
        if tag == "es":
            source = source.replace("Dongleless", "Dongleless!", 1)
        _write_locale(tmp_path, tag, source)

    assert MESSAGES_FILE.read_text(encoding="utf-8") != generate_messages.render(tmp_path)


def test_only_official_inno_languages_are_used():
    languages = generate_messages.OFFICIAL_INNO_LANGUAGES
    assert set(languages) == TAGS - {"ro"}
    assert languages["en"] == "compiler:Default.isl"
    for tag, path in languages.items():
        if tag != "en":
            match = re.fullmatch(r"compiler:Languages\\(\w+)\.isl", path)
            assert match and match.group(1) in INNO_OFFICIAL_FILES, tag


def test_render_converts_placeables_newlines_and_percent_signs(tmp_path):
    _write_locale(tmp_path, "en", "Failed = Failed (code { $code }), 100%.\\nSee { $log }\n")
    _write_locale(tmp_path, "pt-BR", "Failed = Falhou ({ $code }).\\nVeja { $log }\n")
    _write_locale(tmp_path, "ro", "Failed = Eșuat { $code }\\n{ $log }\n")

    rendered = generate_messages.render(tmp_path)

    assert 'Name: "en"; MessagesFile: "compiler:Default.isl"' in rendered
    assert 'Name: "pt_BR"; MessagesFile: "compiler:Languages\\BrazilianPortuguese.isl"' in rendered
    assert "en.Failed=Failed (code %1), 100%%.%nSee %2\n" in rendered
    assert "pt_BR.Failed=Falhou (%1).%nVeja %2\n" in rendered
    assert 'Name: "ro"' not in rendered
    assert "Eșuat" not in rendered


def test_render_refuses_an_unknown_placeable(tmp_path):
    _write_locale(tmp_path, "en", "Failed = Failed { $reason }\n")

    with pytest.raises(ValueError, match="en/installer.ftl: key Failed uses unknown placeable reason"):
        generate_messages.render(tmp_path)


def test_language_names_are_valid_inno_identifiers():
    names = re.findall(r'^Name: "([^"]+)"', generate_messages.render(LOCALES_DIR), re.MULTILINE)
    assert len(names) == len(generate_messages.OFFICIAL_INNO_LANGUAGES)
    assert all(INNO_IDENTIFIER.fullmatch(name) for name in names)


def test_every_locale_keeps_the_paragraph_breaks_of_english():
    english = (LOCALES_DIR / "en" / "installer.ftl").read_text(encoding="utf-8")
    english_breaks = {key: value.count("\\n") for key, value in _messages(english).items()}
    for tag in TAGS:
        words = _messages((LOCALES_DIR / tag / "installer.ftl").read_text(encoding="utf-8"))
        for key, count in english_breaks.items():
            assert words[key].count("\\n") == count, f"{tag}/installer.ftl: key {key}"


def test_script_uses_the_generated_messages():
    assert re.search(r'^#include "messages\.iss"$', SCRIPT, re.MULTILINE)
    assert not re.search(r"^\[(Languages|CustomMessages)\]", SCRIPT, re.MULTILINE)
    assert "ShowLanguageDialog=yes" in SCRIPT
    assert "UsePreviousLanguage=yes" in SCRIPT
    assert "{cm:LaunchProgram,{#AppName}}" in SCRIPT
    assert "StartAfterInstall" not in SCRIPT


def test_every_message_the_script_shows_exists_in_english():
    used = set(re.findall(r"CustomMessage\('(\w+)'\)", SCRIPT))
    english = _messages((LOCALES_DIR / "en" / "installer.ftl").read_text(encoding="utf-8"))
    assert used
    assert used <= english.keys()


def test_no_locale_keeps_a_driver_setup_message():
    for tag in TAGS:
        words = _messages((LOCALES_DIR / tag / "installer.ftl").read_text(encoding="utf-8"))
        for key in ("DriverBlocked", "Com0comFailed", "PortRemovalFailed"):
            assert key not in words, f"{tag}/installer.ftl: key {key}"
        assert "OldDriverRemovalFailed" in words, tag


def test_every_locale_has_exactly_the_english_installer_keys():
    english = _messages((LOCALES_DIR / "en" / "installer.ftl").read_text(encoding="utf-8")).keys()
    for tag in TAGS:
        words = _messages((LOCALES_DIR / tag / "installer.ftl").read_text(encoding="utf-8"))
        assert words.keys() == english, tag


def test_installer_messages_never_suggest_weakening_windows():
    lowered = generate_messages.render(LOCALES_DIR).casefold()
    for phrase in ("secure boot", "test signing", "testsigning", "bcdedit", "arranque seguro"):
        assert phrase not in lowered


def test_readmes_open_by_linking_each_other():
    english = (ROOT / "README.md").read_text(encoding="utf-8").splitlines()[0]
    spanish = (ROOT / "README.es.md").read_text(encoding="utf-8").splitlines()[0]
    assert "(README.es.md)" in english
    assert "(README.md)" in spanish


def _messages(text: str) -> dict[str, str]:
    from dongleless import texts

    return texts.parse_ftl(text)
