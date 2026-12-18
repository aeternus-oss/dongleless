//! Checks the Inno Setup script: a per user wizard in the program's languages with built-in
//! messages only, its tasks, how it starts, updates and quits the tray, the removal of a per
//! machine install by 0.4 or earlier, and an uninstall that keeps the data folder.

mod support;

use support::{collapse_whitespace, job, read, root};

const SCRIPT: &str = "installer/dongleless.iss";
const ROMANIAN: &str = "installer/Languages/Romanian.isl";
const OLD_APP_ID: &str = "{6C1E0A4B-5F0E-4C59-9E7A-3D1D2F8A7C10}";

fn script() -> String {
    read(SCRIPT)
}

/// The lines of `[name]` up to the next section, without comments and blank lines.
fn section(script: &str, name: &str) -> Vec<String> {
    let header = format!("[{name}]");
    script
        .lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(';'))
        .map(str::to_string)
        .collect()
}

fn setup_directive(script: &str, name: &str) -> String {
    let prefix = format!("{name}=");
    section(script, "Setup")
        .into_iter()
        .find_map(|line| line.strip_prefix(&prefix).map(str::to_string))
        .unwrap_or_else(|| panic!("[Setup] has no {name}"))
}

/// The value of `Name: "value"` in an entry line.
fn parameter(entry: &str, name: &str) -> Option<String> {
    let marker = format!("{name}: ");
    let (_, rest) = entry.split_once(&marker)?;
    let value = if let Some(quoted) = rest.strip_prefix('"') {
        let mut value = String::new();
        let mut characters = quoted.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                } else {
                    break;
                }
            }
            value.push(character);
        }
        value
    } else {
        rest.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    Some(value)
}

/// Keys of the messages this script adds in `[CustomMessages]`, one per language.
const OWN_CUSTOM_MESSAGES: [&str; 1] = ["OldInstallRemains"];

/// Keys of the messages Inno Setup ships in `Default.isl` and that this script uses.
const BUILT_IN_CUSTOM_MESSAGES: [&str; 6] = [
    "CreateDesktopIcon",
    "AdditionalIcons",
    "AutoStartProgram",
    "AutoStartProgramGroupDescription",
    "LaunchProgram",
    "UninstallProgram",
];

#[test]
fn the_installer_folder_holds_the_script_and_the_inno_setup_fetcher() {
    for file in [SCRIPT, "installer/fetch-innosetup.ps1", ROMANIAN] {
        assert!(root().join(file).is_file(), "{file}");
    }
}

#[test]
fn the_setup_installs_per_user_without_administrator_rights_in_a_folder_chosen_on_first_install() {
    let script = script();
    assert_eq!(setup_directive(&script, "PrivilegesRequired"), "lowest");
    assert_eq!(
        setup_directive(&script, "DefaultDirName"),
        "{userpf}\\{#AppName}",
        "{{userpf}} is %LOCALAPPDATA%\\Programs"
    );
    assert_eq!(
        setup_directive(&script, "DisableDirPage"),
        "auto",
        "an upgrade keeps the folder and shows no folder page"
    );
    assert!(!script.contains("UsePreviousAppDir=no"));
    assert!(!script.contains("PrivilegesRequiredOverridesAllowed"));
    assert!(!script.contains("HKLM;"), "nothing is written per machine");
    assert!(!script.contains("{commonpf"));
    assert!(!script.contains("{autopf}"));
}

#[test]
fn the_setup_has_a_new_app_id_and_the_release_file_name() {
    let script = script();
    let app_id = setup_directive(&script, "AppId");
    assert!(
        app_id.starts_with("{{") && app_id.ends_with('}'),
        "{app_id}"
    );
    assert!(!app_id.contains(&OLD_APP_ID[1..]), "{app_id}");
    assert_eq!(
        setup_directive(&script, "OutputBaseFilename"),
        "Dongleless-Setup-{#AppVersion}"
    );
    assert!(read("src/update.rs").contains("const SETUP_PREFIX: &str = \"Dongleless-Setup-\";"));
    assert_eq!(setup_directive(&script, "OutputDir"), "..\\dist");
}

#[test]
fn the_workflow_uninstalls_with_the_app_id_of_the_script() {
    let app_id = setup_directive(&script(), "AppId");
    let key = format!("Uninstall\\{}_is1", &app_id[1..]);
    assert!(support::workflow().contains(&key), "{key}");
}

#[test]
fn the_wizard_offers_every_program_language_and_always_asks() {
    let script = script();
    assert_eq!(setup_directive(&script, "ShowLanguageDialog"), "yes");
    assert_eq!(
        setup_directive(&script, "UsePreviousLanguage"),
        "yes",
        "an upgrade preselects the previous pick"
    );
    let names: Vec<String> = section(&script, "Languages")
        .iter()
        .map(|entry| parameter(entry, "Name").expect("a language has a name"))
        .collect();
    let mut expected: Vec<String> = support::locale_tags()
        .iter()
        .map(|tag| tag.replace('-', "_"))
        .collect();
    expected.sort();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(sorted, expected);
    assert_eq!(names.first().map(String::as_str), Some("en"));
    for wanted in [
        "en", "es", "pt_BR", "ru", "fr", "de", "ja", "it", "pl", "ko", "zh_Hans", "ro",
    ] {
        assert!(names.iter().any(|name| name == wanted), "{wanted}");
    }
}

#[test]
fn every_language_file_ships_with_inno_setup_except_the_vendored_romanian() {
    for entry in section(&script(), "Languages") {
        let file = parameter(&entry, "MessagesFile").unwrap();
        if parameter(&entry, "Name").as_deref() == Some("ro") {
            assert_eq!(file, "Languages\\Romanian.isl");
        } else {
            assert!(file.starts_with("compiler:"), "{entry}");
        }
    }
}

/// The SHA-256 the script documents for the vendored Romanian translation.
fn documented_romanian_sha256(script: &str) -> String {
    let (_, rest) = script
        .split_once("(SHA-256 ")
        .expect("the script documents the SHA-256 of Romanian.isl");
    let (hash, _) = rest.split_once(')').expect("the SHA-256 is closed");
    assert_eq!(hash.len(), 64, "{hash}");
    hash.to_string()
}

#[test]
fn the_romanian_translation_matches_the_documented_sha256() {
    use sha2::{Digest, Sha256};

    let bytes = std::fs::read(root().join(ROMANIAN)).unwrap();
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let documented = documented_romanian_sha256(&script());
    assert_eq!(
        documented,
        "0da808af7190f59a72b1ef41e071e43ee33029492ae9a3629f7d99e2d48f6073"
    );
    assert_eq!(
        actual, documented,
        "{ROMANIAN} differs from the vendored file"
    );
}

#[test]
fn the_romanian_translation_is_vendored_byte_for_byte() {
    let bytes = std::fs::read(root().join(ROMANIAN)).unwrap();
    assert!(
        bytes.windows(2).any(|pair| pair == b"\r\n"),
        "line ends are kept"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("LanguageID=$0418"));
    assert!(text.contains("LanguageCodePage=1250"));
    for key in BUILT_IN_CUSTOM_MESSAGES {
        assert!(
            text.lines()
                .any(|line| line.starts_with(&format!("{key}="))),
            "{key}"
        );
    }
    let attributes = read(".gitattributes");
    assert!(
        attributes
            .lines()
            .any(|line| line.trim() == "installer/Languages/*.isl -text"),
        "{attributes}"
    );
}

#[test]
fn every_own_message_is_translated_into_every_language() {
    let script = script();
    let messages = section(&script, "CustomMessages");
    let languages: Vec<String> = section(&script, "Languages")
        .iter()
        .map(|entry| parameter(entry, "Name").unwrap())
        .collect();
    assert_eq!(
        messages.len(),
        languages.len() * OWN_CUSTOM_MESSAGES.len(),
        "{messages:?}"
    );
    for key in OWN_CUSTOM_MESSAGES {
        for language in &languages {
            let prefix = format!("{language}.{key}=");
            let text = messages
                .iter()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("{prefix} is missing"));
            assert!(text.contains("%1"), "{prefix}{text}");
            assert!(text.contains(" > "), "{prefix}{text}");
        }
    }
}

#[test]
fn the_script_uses_built_in_messages_and_its_own_translated_ones_only() {
    let script = script();
    for section_name in ["[Messages]", "[LangOptions]"] {
        assert!(!script.contains(section_name), "{section_name}");
    }
    assert!(!script.contains("#include"));
    for tag in support::locale_tags() {
        let source = root().join("locales").join(&tag).join("installer.ftl");
        assert!(!source.exists(), "{}", source.display());
    }
    let mut used = Vec::new();
    for (start, end) in [("{cm:", [',', '}']), ("CustomMessage('", ['\'', '\''])] {
        for (_, rest) in script
            .match_indices(start)
            .map(|(at, _)| script.split_at(at))
        {
            let name: String = rest[start.len()..]
                .chars()
                .take_while(|character| !end.contains(character))
                .collect();
            used.push(name);
        }
    }
    assert!(!used.is_empty());
    for name in used {
        assert!(
            BUILT_IN_CUSTOM_MESSAGES.contains(&name.as_str())
                || OWN_CUSTOM_MESSAGES.contains(&name.as_str()),
            "{name}"
        );
    }
}

#[test]
fn desktop_shortcut_and_start_with_windows_are_tasks_checked_by_default() {
    let script = script();
    let tasks = section(&script, "Tasks");
    assert_eq!(tasks.len(), 2, "{tasks:?}");
    for task in &tasks {
        assert!(!task.contains("unchecked"), "{task}");
    }
    let desktop = tasks
        .iter()
        .find(|task| task.contains("{cm:CreateDesktopIcon}"))
        .expect("a desktop shortcut task");
    let startup = tasks
        .iter()
        .find(|task| task.contains("{cm:AutoStartProgram,"))
        .expect("a start with Windows task");
    let desktop_name = parameter(desktop, "Name").unwrap();
    let startup_name = parameter(startup, "Name").unwrap();
    let icons = section(&script, "Icons");
    assert!(icons.iter().any(
        |icon| icon.starts_with("Name: \"{autoprograms}\\{#AppName}\"") && !icon.contains("Tasks:")
    ));
    assert!(icons.iter().any(
        |icon| icon.starts_with("Name: \"{autodesktop}\\{#AppName}\"")
            && parameter(icon, "Tasks").as_deref() == Some(desktop_name.as_str())
    ));
    let registry = section(&script, "Registry");
    let run_value = registry
        .iter()
        .find(|entry| parameter(entry, "Tasks").as_deref() == Some(startup_name.as_str()))
        .expect("the sign-in entry belongs to the task");
    assert!(run_value.starts_with("Root: HKCU;"), "{run_value}");
    assert_eq!(
        parameter(run_value, "Subkey").as_deref(),
        Some("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
    );
    assert_eq!(
        parameter(run_value, "ValueData").as_deref(),
        Some("\"{app}\\{#AppExe}\"")
    );
    assert!(run_value.contains("uninsdeletevalue"), "{run_value}");
    let cleared = registry
        .iter()
        .find(|entry| {
            parameter(entry, "Tasks").as_deref() == Some(format!("not {startup_name}").as_str())
        })
        .expect("unchecking the task removes the sign-in entry");
    assert!(cleared.contains("deletevalue"), "{cleared}");
}

#[test]
fn an_interactive_setup_saves_the_language_choice_and_uninstalling_removes_it() {
    let registry = section(&script(), "Registry");
    let language = registry
        .iter()
        .find(|entry| parameter(entry, "ValueName").as_deref() == Some("Language"))
        .expect("a Language value");
    assert!(language.starts_with("Root: HKCU;"), "{language}");
    assert_eq!(
        parameter(language, "Subkey").as_deref(),
        Some("Software\\Dongleless")
    );
    assert_eq!(parameter(language, "ValueType").as_deref(), Some("string"));
    assert_eq!(
        parameter(language, "ValueData").as_deref(),
        Some("{language}"),
        "the Inno name of the picked language"
    );
    assert_eq!(
        parameter(language, "Check").as_deref(),
        Some("not WizardSilent"),
        "a silent update keeps the Language choice"
    );
    assert_eq!(
        parameter(language, "Flags").as_deref(),
        Some("uninsdeletevalue uninsdeletekeyifempty")
    );
    assert!(!language.contains("Tasks:"), "{language}");
}

#[test]
fn the_privacy_policy_names_the_language_choice_and_its_removal() {
    let policy = collapse_whitespace(&read("PRIVACY_POLICY.md"));
    assert!(
        policy.contains("HKEY_CURRENT_USER\\Software\\Dongleless"),
        "{policy}"
    );
    assert!(policy.contains("`Language`"), "{policy}");
    assert!(
        policy.contains(
            "Uninstalling removes the program, the sign-in entry and the language choice."
        ),
        "{policy}"
    );
}

#[test]
fn the_setup_ships_the_program_and_its_license_texts() {
    let files = section(&script(), "Files").join("\n");
    for wanted in [
        "Source: \"{#ProgramExe}\"",
        "Source: \"..\\LICENSE\"; DestDir: \"{app}\"; DestName: \"LICENSE.txt\"",
        "Source: \"..\\THIRD_PARTY_NOTICES.md\"; DestDir: \"{app}\"; DestName: \"THIRD_PARTY_NOTICES.txt\"",
    ] {
        assert!(files.contains(wanted), "{wanted}: {files}");
    }
    assert!(script().contains("\"..\\target\\x86_64-pc-windows-msvc\\release\\Dongleless.exe\""));
}

#[test]
fn an_interactive_install_opens_the_welcome_window_and_an_update_restarts_the_tray() {
    let script = script();
    let runs = section(&script, "Run");
    assert_eq!(runs.len(), 2, "{runs:?}");
    let interactive = runs
        .iter()
        .find(|entry| entry.contains("postinstall"))
        .expect("a final page entry");
    assert_eq!(
        parameter(interactive, "Parameters").as_deref(),
        Some("tray --welcome")
    );
    assert!(interactive.contains("skipifsilent"), "{interactive}");
    assert!(interactive.contains("{cm:LaunchProgram,{#AppName}}"));
    let silent = runs
        .iter()
        .find(|entry| !entry.contains("postinstall"))
        .unwrap();
    assert_eq!(parameter(silent, "Parameters").as_deref(), Some("tray"));
    assert_eq!(parameter(silent, "Check").as_deref(), Some("WizardSilent"));
    for entry in &runs {
        assert_eq!(
            parameter(entry, "Filename").as_deref(),
            Some("{app}\\{#AppExe}")
        );
        assert!(entry.contains("nowait"), "{entry}");
    }
    let main = read("src/main.rs");
    assert!(main.contains("\"tray\" if rest == [\"--welcome\"]"));
    assert!(main.contains("\"tray\" if rest.is_empty()"));
}

#[test]
fn the_setup_quits_the_running_tray_before_it_replaces_files() {
    let script = script();
    let flat = collapse_whitespace(&script);
    assert!(
        flat.contains(
            "Exec(ProgramPath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode)"
        ),
        "{flat}"
    );
    assert!(flat.contains("CheckForMutexes('{#InstanceMutex}')"));
    assert!(script.contains("#define InstanceMutex \"Local\\Dongleless\""));
    assert!(
        read("src/app.rs").contains("pub const INSTANCE_MUTEX: &str = \"Local\\\\Dongleless\";")
    );
    let prepare = flat
        .split_once("function PrepareToInstall(")
        .map(|(_, rest)| rest.to_string())
        .expect("PrepareToInstall");
    assert!(prepare.contains("QuitRunningCopy"), "{prepare}");
    assert!(!script.contains("taskkill"), "the tray quits on its own");
    assert_eq!(setup_directive(&script, "RestartApplications"), "no");
}

#[test]
fn an_old_per_machine_install_is_uninstalled_first_or_the_setup_stops() {
    let script = script();
    let flat = collapse_whitespace(&script);
    assert!(script.contains(&format!("#define OldAppId \"{OLD_APP_ID}\"")));
    assert!(flat.contains(
        "OldUninstallKey = 'Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{#OldAppId}_is1';"
    ));
    for wanted in [
        "RegQueryStringValue(HKLM64, OldUninstallKey, 'UninstallString', Uninstaller)",
        "RegQueryStringValue(HKLM32, OldUninstallKey, 'UninstallString', Uninstaller)",
        "ShellExec('', Uninstaller, '', '', SW_SHOWNORMAL, ewWaitUntilTerminated, ErrorCode)",
    ] {
        assert!(flat.contains(wanted), "{wanted}");
    }
    let removal = flat
        .split_once("function RemoveOldInstall: String;")
        .and_then(|(_, rest)| rest.split_once("procedure QuitRunningCopy;"))
        .map(|(body, _)| body.to_string())
        .expect("RemoveOldInstall");
    let run = removal.find("ShellExec(").unwrap();
    let recheck = removal.rfind("if FindOldInstall(").unwrap();
    assert!(run < recheck, "{removal}");
    assert!(
        removal[recheck..]
            .contains("Result := FmtMessage(CustomMessage('OldInstallRemains'), [Folder]);"),
        "a remaining old install stops the setup: {removal}"
    );
    let prepare = flat
        .split_once("function PrepareToInstall(")
        .map(|(_, rest)| rest.to_string())
        .unwrap();
    assert!(
        prepare.contains("Result := RemoveOldInstall; if Result = '' then QuitRunningCopy;"),
        "{prepare}"
    );
}

#[test]
fn uninstalling_quits_the_tray_and_waits_for_it_before_files_go_and_keeps_the_data_folder() {
    let script = script();
    let flat = collapse_whitespace(&script);
    let step = flat
        .split_once("procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);")
        .map(|(_, rest)| rest.to_string())
        .expect("CurUninstallStepChanged");
    assert!(
        step.trim_start()
            .starts_with("begin if CurUninstallStep = usUninstall then QuitRunningCopy; end;"),
        "the tray quits before any file is removed: {step}"
    );
    let quit = flat
        .split_once("procedure QuitRunningCopy;")
        .and_then(|(_, rest)| rest.split_once("function PrepareToInstall("))
        .map(|(body, _)| body.to_string())
        .unwrap();
    let asked = quit.find("Exec(ProgramPath, '--quit'").unwrap();
    let waited = quit
        .find("while CheckForMutexes('{#InstanceMutex}')")
        .unwrap();
    assert!(asked < waited, "{quit}");
    assert!(!script.contains("[UninstallRun]"), "one way to quit");
    assert!(!script.contains("[UninstallDelete]"));
    assert!(!script.contains("{localappdata}"));
    assert!(read("src/main.rs").contains("\"--quit\" if rest.is_empty() => app::quit()"));
}

#[test]
fn inno_setup_is_pinned_and_hash_checked() {
    let fetch = read("installer/fetch-innosetup.ps1");
    assert!(fetch.contains(
        "$Url = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'"
    ));
    let hash = fetch
        .lines()
        .find_map(|line| line.strip_prefix("$ExpectedSha256 = '"))
        .and_then(|rest| rest.strip_suffix('\''))
        .expect("a pinned SHA-256");
    assert_eq!(hash.len(), 64);
    assert!(
        hash.chars()
            .all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    );
    assert!(fetch.contains("if ($actualSha256 -ne $ExpectedSha256) {"));
    assert!(fetch.contains("$ErrorActionPreference = 'Stop'"));
    let download = fetch.find("Invoke-WebRequest").unwrap();
    let check = fetch.find("Get-FileHash").unwrap();
    let install = fetch.find("Start-Process -FilePath $setup").unwrap();
    assert!(download < check && check < install);
}

#[test]
fn the_setup_refuses_windows_before_10_and_non_x64_windows() {
    let script = script();
    assert_eq!(setup_directive(&script, "MinVersion"), "10.0");
    assert_eq!(setup_directive(&script, "ArchitecturesAllowed"), "x64os");
    assert_eq!(
        setup_directive(&script, "ArchitecturesInstallIn64BitMode"),
        "x64os"
    );
}

#[test]
fn the_setup_cannot_be_built_without_the_version() {
    let script = script();
    let flat = collapse_whitespace(&script);
    assert!(
        flat.contains("#ifndef AppVersion #error AppVersion is missing"),
        "{flat}"
    );
    assert!(!script.contains("#define AppVersion"), "no default version");
}

#[test]
fn inno_setup_installs_for_the_current_user() {
    let fetch = read("installer/fetch-innosetup.ps1");
    assert!(fetch.contains("'/CURRENTUSER'"), "{fetch}");
    assert!(!fetch.contains("/ALLUSERS"), "{fetch}");
}

#[test]
fn the_setup_shows_the_program_icon() {
    let script = script();
    assert_eq!(
        setup_directive(&script, "SetupIconFile"),
        "..\\assets\\dongleless.ico"
    );
    assert!(root().join("assets/dongleless.ico").is_file());
}

/// The lines between `#ifdef <name>` and its `#endif`.
fn ifdef_block(script: &str, name: &str) -> Vec<String> {
    let opening = format!("#ifdef {name}");
    script
        .lines()
        .skip_while(|line| line.trim() != opening)
        .skip(1)
        .take_while(|line| line.trim() != "#endif")
        .map(str::trim)
        .map(str::to_string)
        .collect()
}

#[test]
fn the_setup_and_its_uninstaller_are_signed_only_when_a_sign_tool_is_given() {
    let script = script();
    let block = ifdef_block(&script, "SignTool");
    for wanted in ["SignTool={#SignTool}", "SignedUninstaller=yes"] {
        assert!(
            block.iter().any(|line| line == wanted),
            "{wanted} is missing from the #ifdef SignTool block: {block:?}"
        );
    }
    let outside: Vec<&str> = script
        .lines()
        .filter(|line| {
            line.trim_start().starts_with("SignTool=") || line.contains("SignedUninstaller")
        })
        .collect();
    assert_eq!(outside.len(), 2, "{outside:?}");
    let workflow = support::workflow();
    assert!(
        !job(&workflow, "build").contains("/DSignTool"),
        "the tested setup is built without signing"
    );
}

#[test]
fn a_silently_installed_copy_also_removes_the_language_choice_on_uninstall() {
    let registry = section(&script(), "Registry");
    let cleanup = registry
        .iter()
        .find(|entry| {
            parameter(entry, "ValueName").as_deref() == Some("Language")
                && parameter(entry, "Check").is_none()
                && parameter(entry, "Tasks").is_none()
        })
        .expect("an entry every install processes, so the uninstaller always knows the value");
    assert_eq!(
        parameter(cleanup, "Subkey").as_deref(),
        Some("Software\\Dongleless")
    );
    assert_eq!(parameter(cleanup, "ValueType").as_deref(), Some("none"));
    assert_eq!(
        parameter(cleanup, "Flags").as_deref(),
        Some("uninsdeletevalue uninsdeletekeyifempty")
    );
}
