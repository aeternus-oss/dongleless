//! Checks that the documentation stays consistent: every ADR is indexed and dated, every
//! document is indexed, and the Spanish README keeps the structure of the English one.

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
fn heading_levels_skip_fenced_code() {
    let markdown = "# Title\n```sh\n# comment\n```\n### Part\n#hashtag\n";
    assert_eq!(heading_levels(markdown), [1, 3]);
}
