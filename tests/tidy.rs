use std::fs;
use std::path::PathBuf;

const MAX_SRC_LINES: usize = 1500;
const MAX_COMMENT_LINES: usize = 3;
const SPEC_DEPENDENCIES_PREFIX: &str = "- **Minimal dependencies:**";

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

fn dependency_names(manifest: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut in_dependencies = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            let table = header.trim_end_matches(']');
            in_dependencies = table == "dependencies";
            if let Some(name) = table.strip_prefix("dependencies.") {
                names.push(name);
            }
        } else if in_dependencies && let Some((name, _)) = line.split_once('=') {
            names.push(name.trim());
        }
    }
    names
}

fn defines_trait_or_macro(line: &str) -> bool {
    let mut words = line
        .split_whitespace()
        .skip_while(|word| word.starts_with("pub") || *word == "unsafe");
    matches!(words.next(), Some("trait" | "macro_rules!"))
}

#[test]
fn src_stays_under_line_limit() {
    let total: usize = source_files()
        .iter()
        .map(|(_, text)| text.lines().count())
        .sum();
    assert!(
        total < MAX_SRC_LINES,
        "src/ has {total} lines, the limit is {MAX_SRC_LINES}"
    );
}

#[test]
fn dependencies_are_listed_in_the_spec() {
    let spec = fs::read_to_string(project_file("specs/SPEC_V1.md")).unwrap();
    let listed = spec
        .lines()
        .find(|line| line.starts_with(SPEC_DEPENDENCIES_PREFIX))
        .expect("SPEC_V1.md has no minimal dependencies line");
    let manifest = fs::read_to_string(project_file("Cargo.toml")).unwrap();
    for name in dependency_names(&manifest) {
        assert!(
            listed.contains(&format!("`{name}`")),
            "dependency `{name}` is not listed in specs/SPEC_V1.md"
        );
    }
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
            run = if line.trim_start().starts_with("//") {
                run + 1
            } else {
                0
            };
            assert!(
                run <= MAX_COMMENT_LINES,
                "{}:{} is a comment of more than {MAX_COMMENT_LINES} lines",
                path.display(),
                index + 1
            );
        }
    }
}
