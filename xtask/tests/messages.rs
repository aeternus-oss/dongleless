//! Checks that the installer's languages and messages come from locales/*/installer.ftl.

mod support;

use std::fs;
use std::path::Path;

use support::{installer_messages, read, root, script};
use xtask::messages::{self, OFFICIAL_INNO_LANGUAGES};

const TAGS: [&str; 12] = [
    "en", "es", "pt-BR", "ru", "fr", "de", "ja", "it", "pl", "ko", "zh-Hans", "ro",
];
/// Files/Languages of Inno Setup 7.1.1, without the Unofficial folder.
const INNO_OFFICIAL_FILES: [&str; 34] = [
    "Arabic",
    "Armenian",
    "BrazilianPortuguese",
    "Bulgarian",
    "Catalan",
    "ChineseSimplified",
    "ChineseTraditional",
    "Corsican",
    "Czech",
    "Danish",
    "Dutch",
    "Finnish",
    "French",
    "German",
    "Hebrew",
    "Hungarian",
    "Icelandic",
    "Italian",
    "Japanese",
    "Korean",
    "Lithuanian",
    "Norwegian",
    "Polish",
    "Portuguese",
    "Russian",
    "Slovak",
    "Slovenian",
    "Spanish",
    "Swedish",
    "Tamil",
    "Thai",
    "Turkish",
    "Ukrainian",
    "Uzbek",
];

fn write_locale(root: &Path, tag: &str, content: &str) {
    fs::create_dir_all(root.join(tag)).unwrap();
    fs::write(root.join(tag).join("installer.ftl"), content).unwrap();
}

fn render(locales: &Path) -> String {
    messages::render(locales).expect("the locales render")
}

fn committed_messages() -> String {
    read("installer/messages.iss")
}

fn temporary_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn committed_messages_match_the_locales() {
    assert_eq!(
        committed_messages(),
        render(&root().join("locales")),
        "installer/messages.iss is stale: run `cargo xtask messages`"
    );
}

#[test]
fn check_accepts_the_committed_messages() {
    assert_eq!(messages::check(&root()), Ok(()));
}

#[test]
fn a_changed_translation_makes_the_committed_file_stale() {
    let folder = temporary_folder("changed-translation");
    for tag in TAGS {
        let mut source = read(&format!("locales/{tag}/installer.ftl"));
        if tag == "es" {
            source = source.replacen("Dongleless", "Dongleless!", 1);
        }
        write_locale(&folder, tag, &source);
    }

    let rendered = render(&folder);
    fs::remove_dir_all(&folder).unwrap();
    assert_ne!(committed_messages(), rendered);
}

#[test]
fn only_official_inno_languages_are_used() {
    let mut tags: Vec<&str> = OFFICIAL_INNO_LANGUAGES
        .iter()
        .map(|(tag, _)| *tag)
        .collect();
    tags.sort_unstable();
    let mut expected: Vec<&str> = TAGS.iter().copied().filter(|tag| *tag != "ro").collect();
    expected.sort_unstable();
    assert_eq!(tags, expected);

    for (tag, path) in OFFICIAL_INNO_LANGUAGES {
        if tag == "en" {
            assert_eq!(path, "compiler:Default.isl");
            continue;
        }
        let file = path
            .strip_prefix("compiler:Languages\\")
            .and_then(|rest| rest.strip_suffix(".isl"))
            .unwrap_or_else(|| panic!("{tag}: {path}"));
        assert!(INNO_OFFICIAL_FILES.contains(&file), "{tag}");
    }
}

#[test]
fn render_converts_placeables_newlines_and_percent_signs() {
    let folder = temporary_folder("placeables");
    write_locale(
        &folder,
        "en",
        "Failed = Failed (code { $code }), 100%.\\nSee { $log }\n",
    );
    write_locale(
        &folder,
        "pt-BR",
        "Failed = Falhou ({ $code }).\\nVeja { $log }\n",
    );
    write_locale(&folder, "ro", "Failed = Eșuat { $code }\\n{ $log }\n");

    let rendered = render(&folder);
    fs::remove_dir_all(&folder).unwrap();

    assert!(rendered.contains("Name: \"en\"; MessagesFile: \"compiler:Default.isl\""));
    assert!(rendered.contains(
        "Name: \"pt_BR\"; MessagesFile: \"compiler:Languages\\BrazilianPortuguese.isl\""
    ));
    assert!(rendered.contains("en.Failed=Failed (code %1), 100%%.%nSee %2\n"));
    assert!(rendered.contains("pt_BR.Failed=Falhou (%1).%nVeja %2\n"));
    assert!(!rendered.contains("Name: \"ro\""));
    assert!(!rendered.contains("Eșuat"));
}

#[test]
fn render_skips_a_byte_order_mark() {
    let folder = temporary_folder("byte-order-mark");
    write_locale(&folder, "en", "\u{feff}Failed = Failed\n");

    let rendered = render(&folder);
    fs::remove_dir_all(&folder).unwrap();

    assert!(rendered.contains("\nen.Failed=Failed\n"));
}

#[test]
fn render_refuses_an_unknown_placeable() {
    let folder = temporary_folder("unknown-placeable");
    write_locale(&folder, "en", "Failed = Failed { $reason }\n");

    let error = messages::render(&folder).unwrap_err();
    fs::remove_dir_all(&folder).unwrap();

    assert!(
        error
            .to_string()
            .contains("en/installer.ftl: key Failed uses unknown placeable reason"),
        "{error}"
    );
}

#[test]
fn parse_ftl_reads_messages_and_skips_comments_and_blank_lines() {
    let parsed =
        messages::parse_ftl("# A comment\n\nfirst = One { $code }\nsecond-key=Two  \n").unwrap();
    assert_eq!(
        parsed,
        vec![
            ("first".to_string(), "One { $code }".to_string()),
            ("second-key".to_string(), "Two".to_string()),
        ]
    );
}

#[test]
fn parse_ftl_refuses_what_the_locales_never_use() {
    for (text, expected) in [
        ("first = One\nnot a message\n", "Cannot read line 2"),
        ("first =\n", "Cannot read line 1"),
        ("first = { $code\n", "Unsupported placeable on line 1"),
        (
            "first = One\nfirst = Two\n",
            "Repeated key \"first\" on line 2",
        ),
    ] {
        let error = messages::parse_ftl(text).unwrap_err().to_string();
        assert!(error.contains(expected), "{text:?}: {error}");
    }
}

#[test]
fn language_names_are_valid_inno_identifiers() {
    let rendered = render(&root().join("locales"));
    let names: Vec<&str> = rendered
        .lines()
        .filter_map(|line| line.strip_prefix("Name: \""))
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    assert_eq!(names.len(), OFFICIAL_INNO_LANGUAGES.len());
    for name in names {
        let mut characters = name.chars();
        let first = characters.next().expect("a language name");
        assert!(first.is_ascii_alphabetic() || first == '_', "{name}");
        assert!(
            characters.all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "{name}"
        );
    }
}

#[test]
fn every_locale_keeps_the_paragraph_breaks_of_english() {
    let english = installer_messages("en");
    for tag in TAGS {
        let words = installer_messages(tag);
        for (key, value) in &english {
            assert_eq!(
                words[key].matches("\\n").count(),
                value.matches("\\n").count(),
                "{tag}/installer.ftl: key {key}"
            );
        }
    }
}

#[test]
fn script_uses_the_generated_messages() {
    let script = script();
    assert!(script
        .lines()
        .any(|line| line == "#include \"messages.iss\""));
    assert!(!script
        .lines()
        .any(|line| line.starts_with("[Languages]") || line.starts_with("[CustomMessages]")));
    assert!(script.contains("ShowLanguageDialog=yes"));
    assert!(script.contains("UsePreviousLanguage=yes"));
    assert!(script.contains("{cm:LaunchProgram,{#AppName}}"));
    assert!(!script.contains("StartAfterInstall"));
}

#[test]
fn every_message_the_script_shows_exists_in_english() {
    let script = script();
    let used: Vec<&str> = script
        .split("CustomMessage('")
        .skip(1)
        .filter_map(|rest| rest.split_once("')").map(|(name, _)| name))
        .filter(|name| !name.is_empty() && name.chars().all(support::is_word))
        .collect();
    let english = installer_messages("en");
    assert!(!used.is_empty());
    for name in used {
        assert!(english.contains_key(name), "{name}");
    }
}

#[test]
fn no_locale_keeps_a_driver_setup_message() {
    for tag in TAGS {
        let words = installer_messages(tag);
        for key in ["DriverBlocked", "Com0comFailed", "PortRemovalFailed"] {
            assert!(!words.contains_key(key), "{tag}/installer.ftl: key {key}");
        }
        assert!(words.contains_key("OldDriverRemovalFailed"), "{tag}");
    }
}

#[test]
fn every_locale_has_exactly_the_english_installer_keys() {
    let english: Vec<String> = installer_messages("en").into_keys().collect();
    for tag in TAGS {
        let keys: Vec<String> = installer_messages(tag).into_keys().collect();
        assert_eq!(keys, english, "{tag}");
    }
}

#[test]
fn installer_messages_never_suggest_weakening_windows() {
    let lowered = render(&root().join("locales")).to_lowercase();
    for phrase in [
        "secure boot",
        "test signing",
        "testsigning",
        "bcdedit",
        "arranque seguro",
    ] {
        assert!(!lowered.contains(phrase), "{phrase}");
    }
}

#[test]
fn readmes_open_by_linking_each_other() {
    let english = read("README.md");
    let spanish = read("README.es.md");
    assert!(english.lines().next().unwrap().contains("(README.es.md)"));
    assert!(spanish.lines().next().unwrap().contains("(README.md)"));
}
