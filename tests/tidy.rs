use std::fs;
use std::path::PathBuf;

const MAX_SRC_LINES: usize = 1500;
const MAX_COMMENT_LINES: usize = 3;
const CLIPPY_PREFIX: &str = "clippy::";

fn project_file(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn source_files() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(project_file("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            files.push((path, text));
        }
    }
    files
}
fn is_lint_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == ':'
}

fn expected_lints(text: &str) -> Vec<String> {
    let mut lints = Vec::new();
    for attribute in text.split("expect(").skip(1) {
        let before_reason = attribute.split('"').next().unwrap_or_default();
        for word in before_reason.split(|character| !is_lint_character(character)) {
            if word.starts_with(CLIPPY_PREFIX) {
                lints.push(word.to_owned());
            }
        }
    }
    lints
}

fn approved_exceptions(list: &str) -> Vec<(String, String)> {
    let mut approved = Vec::new();
    let mut file = String::new();
    for line in list.lines().map(str::trim) {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"').to_owned();
        match key.trim() {
            "file" => file = value,
            "lint" => approved.push((file.clone(), value)),
            _ => {}
        }
    }
    approved
}

fn used_exceptions() -> Vec<(String, String)> {
    let mut used = Vec::new();
    for (path, text) in source_files() {
        let file = format!("src/{}", path.file_name().unwrap().to_string_lossy());
        for lint in expected_lints(&text) {
            used.push((file.clone(), lint));
        }
    }
    used
}

fn defines_trait_or_macro(line: &str) -> bool {
    let mut words =
        line.split_whitespace().skip_while(|word| word.starts_with("pub") || *word == "unsafe");
    matches!(words.next(), Some("trait" | "macro_rules!"))
}

#[test]
fn src_stays_under_line_limit() {
    let total: usize = source_files().iter().map(|(_, text)| text.lines().count()).sum();
    assert!(total < MAX_SRC_LINES, "src/ has {total} lines, the limit is {MAX_SRC_LINES}");
}
#[test]
fn src_defines_no_trait_or_macro() {
    for (path, text) in source_files() {
        for (index, line) in text.lines().enumerate() {
            assert!(
                !defines_trait_or_macro(line),
                "{}:{} defines a trait or macro",
                path.display(),
                index + 1
            );
        }
    }
}

#[test]
fn comments_are_short() {
    for (path, text) in source_files() {
        let mut run = 0;
        for (index, line) in text.lines().enumerate() {
            run = if line.trim_start().starts_with("//") { run + 1 } else { 0 };
            assert!(
                run <= MAX_COMMENT_LINES,
                "{}:{} is a comment of more than {MAX_COMMENT_LINES} lines",
                path.display(),
                index + 1
            );
        }
    }
}

#[test]
fn every_expect_is_approved() {
    let list = fs::read_to_string(project_file("lint-exceptions.toml")).unwrap();
    let approved = approved_exceptions(&list);
    for (file, lint) in used_exceptions() {
        assert!(
            approved.contains(&(file.clone(), lint.clone())),
            "{file} expects {lint} without an entry in lint-exceptions.toml"
        );
    }
}

#[test]
fn every_approval_is_used() {
    let list = fs::read_to_string(project_file("lint-exceptions.toml")).unwrap();
    let used = used_exceptions();
    for (file, lint) in approved_exceptions(&list) {
        assert!(
            used.contains(&(file.clone(), lint.clone())),
            "lint-exceptions.toml approves {lint} in {file}, which does not expect it"
        );
    }
}
