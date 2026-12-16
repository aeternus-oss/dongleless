import runpy
import sys

import pytest

from dongleless import texts


def test_parse_ftl_reads_messages_and_skips_comments_and_blank_lines():
    source = "# A comment\n## Group\n\nready = Ready. In Connect = fine.\nfailed = Code { $code } # not a comment\n"

    assert texts.parse_ftl(source) == {
        "ready": "Ready. In Connect = fine.",
        "failed": "Code { $code } # not a comment",
    }


@pytest.mark.parametrize(
    "line",
    [
        "no equals sign",
        "  continuation = indented",
        "bad key = value",
        "empty =",
        "unclosed = { $code",
        "selector = { $code ->",
        "literal = { \"x\" }",
        "stray = a } b",
        "quit = Twice",
    ],
)
def test_parse_ftl_rejects_what_it_cannot_read_and_names_the_line(line):
    with pytest.raises(ValueError, match="line 2"):
        texts.parse_ftl(f"quit = Quit\n{line}\n")


AVAILABLE = ["de", "en", "es", "fr", "it", "ja", "ko", "pl", "pt-BR", "ro", "ru", "zh-Hans"]


@pytest.mark.parametrize(
    ("preferred", "chosen"),
    [
        (["pt-BR"], "pt-BR"),
        (["es-MX", "en-US"], "es"),
        (["pt-PT", "en-US"], "pt-BR"),
        (["PT-br"], "pt-BR"),
        (["zh-CN"], "zh-Hans"),
        (["zh-SG"], "zh-Hans"),
        (["zh-Hans-HK"], "zh-Hans"),
        (["zh-TW", "fr-FR"], "fr"),
        (["zh-Hant-CN"], "en"),
        (["zh-HK"], "en"),
        (["nl-NL", "de-AT"], "de"),
        (["nl-NL"], "en"),
        ([], "en"),
    ],
)
def test_the_first_preferred_language_with_a_locale_wins(preferred, chosen):
    assert texts.choose(preferred, AVAILABLE) == chosen


class FakeKernel32:
    """Answers GetUserPreferredUILanguages the way Windows does: sizes first, then the names."""

    def __init__(self, *languages, succeeds=True):
        self.flags = []

        def get_languages(flags, count, buffer, size):
            self.flags.append(flags)
            if not succeeds:
                return 0
            names = "".join(f"{language}\0" for language in languages) + "\0"
            count._obj.value = len(languages)
            size._obj.value = len(names)
            if buffer is not None:
                buffer[: len(names)] = names
            return 1

        self.GetUserPreferredUILanguages = get_languages


MUI_LANGUAGE_NAME = 0x8


def test_the_preferred_languages_are_read_as_names_in_order():
    kernel32 = FakeKernel32("pt-PT", "en-US")

    assert texts.preferred_languages(kernel32) == ["pt-PT", "en-US"]
    assert set(kernel32.flags) == {MUI_LANGUAGE_NAME}


def test_languages_windows_cannot_list_are_logged_and_empty(caplog):
    assert texts.preferred_languages(FakeKernel32(succeeds=False)) == []
    assert "preferred languages" in caplog.text


def write_tray(root, tag, content):
    (root / tag).mkdir()
    (root / tag / "tray.ftl").write_text(content, encoding="utf-8")


def test_missing_keys_fall_back_to_english(tmp_path):
    write_tray(tmp_path, "en", "ready = Ready\nquit = Quit\n")
    write_tray(tmp_path, "es", "quit = Salir\n")

    assert texts.load("es", tmp_path) == {"ready": "Ready", "quit": "Salir"}
    assert texts.load("en", tmp_path) == {"ready": "Ready", "quit": "Quit"}


@pytest.mark.parametrize(
    ("languages", "quit_label"),
    [(["es-MX"], "Salir"), (["es-ES"], "Salir"), (["en-US"], "Quit"), (["nl-NL"], "Quit")],
)
def test_the_user_gets_the_shipped_texts_in_their_language(monkeypatch, languages, quit_label):
    monkeypatch.setattr(texts, "preferred_languages", lambda: languages)

    assert texts.for_user()["quit"] == quit_label


def test_a_frozen_build_reads_the_locales_it_bundles(monkeypatch, tmp_path):
    monkeypatch.setattr(sys, "_MEIPASS", str(tmp_path), raising=False)

    frozen = runpy.run_path(texts.__file__)

    assert frozen["LOCALES_DIR"] == tmp_path / "locales"
