use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dongleless::connect::State;
use dongleless::texts::{LanguageSource, Texts, choose, locale_tags, resolve};

/// The build script, compiled here without its `main` to reach the .ftl compiler.
#[path = "../build.rs"]
mod build_script;

const TAGS: [&str; 12] = [
    "de", "en", "es", "fr", "it", "ja", "ko", "pl", "pt-BR", "ro", "ru", "zh-Hans",
];
const HAND_WRITTEN: [&str; 2] = ["en", "es"];
const MACHINE_HEADER: &str = "# Machine-translated. Corrections welcome.";
const WINDOWS_TOOLTIP_LIMIT: usize = 127;
const KEYS: [&str; 14] = [
    "ready",
    "waiting",
    "not_installed",
    "error",
    "quit",
    "update_available",
    "update_restart",
    "welcome_title",
    "welcome",
    "welcome-overflow-hint",
    "already-running-title",
    "already-running-body",
    "language",
    "language-windows",
];
const STATES: [State; 4] = [
    State::Ready,
    State::Waiting,
    State::NotInstalled,
    State::Error,
];

fn locales() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
}

/// The messages of a file, restricted to what the locales use: one-line messages,
/// comments and `{ $name }`.
fn messages(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut found: Vec<(String, String)> = Vec::new();
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let unreadable = || format!("cannot read line {}", index + 1);
        let (key, value) = line.split_once('=').ok_or_else(unreadable)?;
        let (key, value) = (key.trim_end(), value.trim());
        let readable = !key.contains(char::is_whitespace)
            && !value.is_empty()
            && fluent_syntax::parser::parse(line).is_ok()
            && placeables(value).is_some()
            && !found.iter().any(|(seen, _)| seen == key);
        if !readable {
            return Err(unreadable());
        }
        found.push((key.to_owned(), value.to_owned()));
    }
    Ok(found)
}

/// The sorted `$name`s of a value, or `None` when it holds any other kind of brace.
fn placeables(value: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut rest = value;
    while let Some(open) = rest.find(['{', '}']) {
        let inside = rest[open..].strip_prefix('{')?;
        let close = inside.find('}')?;
        let name = inside[..close].trim().strip_prefix('$')?;
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
        {
            return None;
        }
        names.push(name.to_owned());
        rest = &inside[close + 1..];
    }
    names.sort();
    Some(names)
}

/// Everything wrong with the .ftl files under `root`, each naming its file and key.
fn problems(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for folder in sorted(root) {
        for path in sorted(&folder) {
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let name = format!("{}/{file}", folder.file_name().unwrap().to_string_lossy());
            let read = messages(&path)
                .and_then(|words| Ok((words, messages(&root.join("en").join(&file))?)));
            let (words, english) = match read {
                Ok((words, english)) => (
                    words.into_iter().collect::<BTreeMap<_, _>>(),
                    english.into_iter().collect::<BTreeMap<_, _>>(),
                ),
                Err(error) => {
                    found.push(format!("{name}: {error}"));
                    continue;
                }
            };
            for key in english.keys().filter(|key| !words.contains_key(*key)) {
                found.push(format!("{name}: missing key {key}"));
            }
            for (key, value) in &words {
                match english.get(key) {
                    None => found.push(format!("{name}: unknown key {key}")),
                    Some(original) if placeables(value) != placeables(original) => found.push(
                        format!("{name}: key {key} has other placeables than English"),
                    ),
                    Some(_) => {}
                }
                if file == "tray.ftl" && value.encode_utf16().count() > WINDOWS_TOOLTIP_LIMIT {
                    found.push(format!("{name}: key {key} is too long for the tooltip"));
                }
            }
        }
    }
    found
}

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
}

#[test]
fn every_locale_file_matches_english() {
    assert_eq!(problems(&locales()), Vec::<String>::new());
}

#[test]
fn exactly_the_supported_locales_ship_and_are_embedded() {
    let shipped: Vec<String> = sorted(&locales())
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();

    assert_eq!(shipped, TAGS);
    for tag in TAGS {
        assert_eq!(choose(&[tag]), tag);
    }
}

#[test]
fn translations_say_they_are_machine_made() {
    for folder in sorted(&locales()) {
        let tag = folder.file_name().unwrap().to_string_lossy().into_owned();
        if HAND_WRITTEN.contains(&tag.as_str()) {
            continue;
        }
        for path in sorted(&folder) {
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.starts_with(&format!("{MACHINE_HEADER}\n")), "{path:?}");
        }
    }
}

#[test]
fn every_locale_has_exactly_the_four_states_quit_the_update_and_the_welcome_texts() {
    for tag in TAGS {
        let words = messages(&locales().join(tag).join("tray.ftl")).unwrap();
        let keys: Vec<&str> = words.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, KEYS, "{tag}");

        let texts = Texts::load(tag);
        let shown: Vec<&str> = STATES
            .iter()
            .map(|&state| texts.state_text(state))
            .chain([
                texts.quit(),
                texts.update_available(),
                texts.update_restart(),
                texts.welcome_title(),
                texts.welcome(),
            ])
            .collect();
        let written: Vec<&str> = words.iter().map(|(_, value)| value.as_str()).collect();
        assert_eq!(shown, written[..shown.len()], "{tag}");
        assert_eq!(
            written.iter().collect::<BTreeSet<_>>().len(),
            KEYS.len(),
            "{tag}"
        );
    }
}

#[test]
fn the_first_preferred_language_with_a_locale_wins() {
    let cases: [(&[&str], &str); 13] = [
        (&["pt-BR"], "pt-BR"),
        (&["es-MX", "en-US"], "es"),
        (&["pt-PT", "en-US"], "pt-BR"),
        (&["PT-br"], "pt-BR"),
        (&["zh-CN"], "zh-Hans"),
        (&["zh-SG"], "zh-Hans"),
        (&["zh-Hans-HK"], "zh-Hans"),
        (&["zh-TW", "fr-FR"], "fr"),
        (&["zh-Hant-CN"], "en"),
        (&["zh-HK"], "en"),
        (&["nl-NL", "de-AT"], "de"),
        (&["nl-NL"], "en"),
        (&[], "en"),
    ];
    for (preferred, chosen) in cases {
        assert_eq!(choose(preferred), chosen, "{preferred:?}");
    }
}

#[test]
fn a_language_gets_its_texts_and_an_unsupported_one_gets_english() {
    for (language, quit) in [
        ("es-MX", "Salir"),
        ("es-ES", "Salir"),
        ("en-US", "Quit"),
        ("nl-NL", "Quit"),
        ("", "Quit"),
    ] {
        assert_eq!(Texts::load(language).quit(), quit, "{language}");
    }
}

#[test]
fn the_language_choice_comes_before_the_windows_languages() {
    use LanguageSource::{Chosen, Windows};
    let cases = [
        (Some("es"), "es", Chosen),
        (Some("pt_BR"), "pt-BR", Chosen),
        (Some("pt-BR"), "pt-BR", Chosen),
        (Some("zh_Hans"), "zh-Hans", Chosen),
        (Some("zh-Hans"), "zh-Hans", Chosen),
        (Some("ES"), "es", Chosen),
        (Some("en"), "en", Chosen),
        (None, "de", Windows),
        (Some(""), "de", Windows),
        (Some("xx"), "de", Windows),
        (Some("es-MX"), "de", Windows),
    ];
    for (saved, tag, source) in cases {
        assert_eq!(resolve(saved, &["de-DE"]), (tag, source), "{saved:?}");
    }
}

/// Keeps the warnings of this test binary.
struct Warnings(Mutex<Vec<String>>);

impl log::Log for Warnings {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            self.0.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

#[test]
fn an_unknown_or_empty_language_choice_is_warned_about() {
    static WARNINGS: Warnings = Warnings(Mutex::new(Vec::new()));
    log::set_logger(&WARNINGS).unwrap();
    log::set_max_level(log::LevelFilter::Warn);

    resolve(Some("qq"), &[]);
    resolve(Some(""), &[]);
    resolve(None, &[]);

    let warnings = WARNINGS.0.lock().unwrap();
    for wanted in ["\"qq\"", "\"\""] {
        assert!(
            warnings.iter().any(|warning| warning.contains(wanted)),
            "{wanted}: {warnings:?}"
        );
    }
}

#[test]
fn every_shipped_locale_can_be_chosen_by_its_tag() {
    let mut tags: Vec<&str> = locale_tags().collect();
    tags.sort_unstable();
    assert_eq!(tags, TAGS);
    for (tag, quit) in [("es", "Salir"), ("en", "Quit"), ("es-MX", "Quit")] {
        assert_eq!(Texts::for_tag(tag).quit(), quit, "{tag}");
    }
    assert_ne!(Texts::for_tag("pt-BR"), Texts::for_tag("en"));
}

/// The .ftl compiler's view of a `locales/` folder holding these `tray.ftl` files.
fn compiled(files: &[(&str, &str)]) -> Result<build_script::Locales, String> {
    let root = tempfile::tempdir().unwrap();
    for (tag, content) in files {
        fs::create_dir(root.path().join(tag)).unwrap();
        fs::write(root.path().join(tag).join("tray.ftl"), content).unwrap();
    }
    build_script::compile(root.path())
}

fn owned(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|&(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

#[test]
fn missing_messages_fall_back_to_english() {
    let locales = compiled(&[
        ("en", "ready = Ready\nquit = Quit\n"),
        ("es", "quit = Salir\n"),
    ])
    .unwrap();

    assert_eq!(
        locales["es"],
        owned(&[("ready", "Ready"), ("quit", "Salir")])
    );
}

#[test]
fn any_added_message_is_compiled_with_its_placeables() {
    let locales = compiled(&[(
        "en",
        "# A comment\nalready-running-title = Already running\nfailed = Code {$code}.\n\
         long =\n    First\n    second\n",
    )])
    .unwrap();

    assert_eq!(
        locales["en"],
        owned(&[
            ("already-running-title", "Already running"),
            ("failed", "Code { $code }."),
            ("long", "First\nsecond"),
        ])
    );
}

#[test]
fn an_invalid_ftl_file_fails_the_build_naming_it() {
    for broken in [
        "quit = { $code",
        "no equals sign",
        "quit =",
        "quit = { \"x\" }",
        "quit = { $n ->\n   *[other] x\n}",
        "quit = Quit\n    .title = x",
        "-term = x",
        "quit = a\nquit = b",
    ] {
        let error = compiled(&[("en", "quit = Quit\n"), ("es", broken)]).unwrap_err();
        assert!(
            error.contains("es") && error.contains("tray.ftl"),
            "{error}"
        );
    }
}

#[test]
fn a_message_is_found_by_its_key_and_an_unknown_key_returns_the_key() {
    let texts = Texts::load("es");

    assert_eq!(texts.get("quit"), "Salir");
    assert_eq!(texts.get("no-such-key"), "no-such-key");
}

#[test]
fn a_broken_translation_is_reported_by_file_and_key() {
    let long = format!("failed = {{ $code }}{}\n", "x".repeat(120));
    let cases = [
        (
            "failed = Fallo\n",
            "es/tray.ftl: key failed has other placeables than English",
        ),
        ("", "es/tray.ftl: missing key failed"),
        (
            "failed = { $code }\nextra = x\n",
            "es/tray.ftl: unknown key extra",
        ),
        (
            long.as_str(),
            "es/tray.ftl: key failed is too long for the tooltip",
        ),
        ("failed\n", "es/tray.ftl: cannot read line 1"),
    ];
    for (translation, complaint) in cases {
        let root = tempfile::tempdir().unwrap();
        for (tag, content) in [
            ("en", "failed = Failed with { $code }\n"),
            ("es", translation),
        ] {
            fs::create_dir(root.path().join(tag)).unwrap();
            fs::write(root.path().join(tag).join("tray.ftl"), content).unwrap();
        }

        assert_eq!(problems(root.path()), [complaint]);
    }
}

#[test]
fn a_line_outside_the_subset_is_rejected() {
    for line in [
        "no equals sign",
        "  continuation = indented",
        "bad key = value",
        "empty =",
        "unclosed = { $code",
        "selector = { $code ->",
        "literal = { \"x\" }",
        "stray = a } b",
        "quit = Twice",
    ] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("tray.ftl");
        fs::write(&path, format!("quit = Quit\n{line}\n")).unwrap();

        assert_eq!(
            messages(&path),
            Err("cannot read line 2".to_owned()),
            "{line}"
        );
    }
}

#[test]
fn the_welcome_says_where_dongleless_runs_and_names_lovense_connect() {
    for tag in TAGS {
        let texts = Texts::load(tag);
        assert!(texts.welcome().contains("Lovense Connect"), "{tag}");
        assert!(texts.welcome_title().contains("Dongleless"), "{tag}");
    }
}
