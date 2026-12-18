//! Checks that the documentation stays consistent: every ADR is indexed and dated, every
//! document is indexed, and the Spanish README and user guide keep the structure of the
//! English ones.

mod support;

use std::path::Path;

use support::{collect_files, read, root};

/// The Markdown files under `folder`, as `/`-separated paths relative to it, sorted.
fn markdown_files(folder: &str) -> Vec<String> {
    let base = root().join(folder);
    let mut files = Vec::new();
    collect_files(&base, &mut files);
    let mut names: Vec<String> = files
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .map(|path| relative(path, &base))
        .collect();
    names.sort();
    names
}

fn relative(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .expect("a file inside the folder")
        .to_string_lossy()
        .replace('\\', "/")
}

/// The files that `index` does not link to.
fn unlinked<'a>(index: &str, files: &'a [String]) -> Vec<&'a String> {
    files
        .iter()
        .filter(|file| !index.contains(&format!("]({file})")))
        .collect()
}

/// The level of every heading outside fenced code blocks, in order.
fn heading_levels(markdown: &str) -> Vec<usize> {
    let mut fenced = false;
    let mut levels = Vec::new();
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let level = line.len() - line.trim_start_matches('#').len();
        if !fenced && level > 0 && line[level..].starts_with(' ') {
            levels.push(level);
        }
    }
    levels
}

fn adr_files() -> Vec<String> {
    let mut files = markdown_files("docs/adr");
    files.retain(|file| file != "README.md");
    files
}

fn has_date(text: &str) -> bool {
    text.lines()
        .filter_map(|line| line.strip_prefix("- Date: "))
        .any(|date| {
            date.len() == 10
                && date.char_indices().all(|(index, character)| {
                    if index == 4 || index == 7 {
                        character == '-'
                    } else {
                        character.is_ascii_digit()
                    }
                })
        })
}

#[test]
fn every_adr_is_indexed() {
    let index = read("docs/adr/README.md");
    let files = adr_files();
    assert!(!files.is_empty());
    let missing = unlinked(&index, &files);
    assert!(missing.is_empty(), "add to docs/adr/README.md: {missing:?}");
}

#[test]
fn every_adr_has_a_status_and_a_date() {
    for file in adr_files() {
        let text = read(&format!("docs/adr/{file}"));
        assert!(
            text.lines().any(|line| line
                .strip_prefix("- Status: ")
                .is_some_and(|status| !status.trim().is_empty())),
            "{file} needs a \"- Status: ...\" line"
        );
        assert!(
            has_date(&text),
            "{file} needs a \"- Date: yyyy-mm-dd\" line"
        );
    }
}

#[test]
fn every_document_is_indexed() {
    let index = read("docs/README.md");
    let mut files = markdown_files("docs");
    // ADRs are listed by their own index, which must be linked from here.
    files.retain(|file| {
        file != "README.md" && (!file.starts_with("adr/") || file == "adr/README.md")
    });
    let missing = unlinked(&index, &files);
    assert!(missing.is_empty(), "add to docs/README.md: {missing:?}");
}

#[test]
fn both_readmes_have_the_same_heading_structure() {
    assert_eq!(
        heading_levels(&read("README.md")),
        heading_levels(&read("README.es.md"))
    );
}

#[test]
fn the_readme_stays_short_with_its_sections_in_order() {
    let readme = read("README.md");
    let sections: Vec<&str> = readme
        .lines()
        .filter(|line| line.starts_with("## "))
        .collect();
    assert_eq!(
        sections,
        [
            "## What it does",
            "## Requirements",
            "## Install",
            "## Use",
            "## Risks",
            "## Documentation",
            "## Code signing policy",
            "## Contributing",
            "## License",
        ]
    );
    let lines = readme.lines().count();
    assert!(lines < 120, "README.md has {lines} lines");
}

#[test]
fn both_user_guides_have_the_same_heading_structure() {
    assert_eq!(
        heading_levels(&read("docs/user-guide.md")),
        heading_levels(&read("docs/user-guide.es.md"))
    );
}

#[test]
fn the_user_guides_open_by_linking_each_other() {
    let english = read("docs/user-guide.md");
    let spanish = read("docs/user-guide.es.md");
    assert!(
        english
            .lines()
            .next()
            .unwrap()
            .contains("(user-guide.es.md)")
    );
    assert!(spanish.lines().next().unwrap().contains("(user-guide.md)"));
}

/// The anchor GitHub gives a heading line.
fn heading_anchor(heading: &str) -> String {
    heading
        .trim_start_matches('#')
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The anchors that `markdown` links to in the file it names as `target`.
fn linked_anchors<'a>(markdown: &'a str, target: &str) -> Vec<&'a str> {
    markdown
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next()?.split_once('#'))
        .filter(|(path, _)| path.rsplit('/').next() == Some(target))
        .map(|(_, anchor)| anchor)
        .collect()
}

#[test]
fn every_link_into_the_spanish_user_guide_names_a_heading() {
    let guide = read("docs/user-guide.es.md");
    let anchors: Vec<String> = guide
        .lines()
        .filter(|line| line.starts_with('#'))
        .map(heading_anchor)
        .collect();
    let own_links = linked_anchors(&guide, "");
    assert!(!own_links.is_empty());
    let mut links: Vec<(String, &str)> = own_links
        .into_iter()
        .map(|anchor| ("docs/user-guide.es.md".to_string(), anchor))
        .collect();
    let mut documents = vec![
        "README.md".to_string(),
        "README.es.md".to_string(),
        "CONTRIBUTING.md".to_string(),
        ".github/SUPPORT.md".to_string(),
    ];
    documents.extend(
        markdown_files("docs")
            .iter()
            .map(|file| format!("docs/{file}")),
    );
    let texts: Vec<(String, String)> = documents
        .into_iter()
        .map(|name| {
            let text = read(&name);
            (name, text)
        })
        .collect();
    for (name, text) in &texts {
        links.extend(
            linked_anchors(text, "user-guide.es.md")
                .into_iter()
                .map(|anchor| (name.clone(), anchor)),
        );
    }
    for (name, anchor) in links {
        assert!(
            anchors.iter().any(|known| known == anchor),
            "{name}: #{anchor}"
        );
    }
}

#[test]
fn linked_anchors_keep_only_the_named_file() {
    let markdown =
        "[a](#one) [b](user-guide.es.md#two) [c](docs/user-guide.es.md#tres) [d](x.md#no)";
    assert_eq!(
        linked_anchors(markdown, "user-guide.es.md"),
        ["two", "tres"]
    );
    assert_eq!(linked_anchors(markdown, ""), ["one"]);
}

#[test]
fn heading_levels_skip_fenced_code() {
    let markdown = "# Title\n```sh\n# comment\n```\n### Part\n#hashtag\n";
    assert_eq!(heading_levels(markdown), [1, 3]);
}

#[test]
fn the_community_files_exist() {
    for file in [
        "CONTRIBUTING.md",
        "CODE_OF_CONDUCT.md",
        "PRIVACY_POLICY.md",
        "PRODUCT.md",
        "GOVERNANCE.md",
        "AGENTS.md",
        ".editorconfig",
        ".github/CODEOWNERS",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/SUPPORT.md",
    ] {
        assert!(root().join(file).is_file(), "{file} is missing");
    }
}

#[test]
fn the_issue_chooser_offers_only_forms_security_and_support() {
    let config = read(".github/ISSUE_TEMPLATE/config.yml");
    assert!(config.contains("blank_issues_enabled: false"));
    assert!(config.contains("/security/advisories/new"));
    assert!(config.contains(".github/SUPPORT.md"));
}

#[test]
fn the_bug_form_asks_for_versions_and_the_log() {
    let form = read(".github/ISSUE_TEMPLATE/bug_report.yml");
    for field in [
        "id: dongleless-version",
        "id: windows-version",
        "id: connect-version",
        r"%LOCALAPPDATA%\Dongleless\dongleless.log",
    ] {
        assert!(form.contains(field), "bug_report.yml lost {field}");
    }
}

#[test]
fn the_accessibility_page_keeps_its_sections() {
    let page = read("ACCESSIBILITY.md");
    for heading in [
        "## Keyboard",
        "## Screen readers",
        "## Icon and color",
        "## Report a barrier",
    ] {
        assert!(
            page.lines().any(|line| line == heading),
            "missing {heading}"
        );
    }
}

#[test]
fn guides_do_not_use_the_readme_relative_release_links() {
    for path in ["docs/user-guide.md", "docs/user-guide.es.md"] {
        assert!(!read(path).contains("](../../releases"), "{path}");
    }
}
