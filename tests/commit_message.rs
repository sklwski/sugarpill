use std::fs;
use std::process::Command;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/check-commit-message");

const GOOD: &[&str] = &[
    "Add the thing\n",
    "Add the thing\n\nThe body explains why.\n",
];

const BAD: &[&str] = &[
    "fix: add the thing\n",
    "Review: address comments\n",
    "add the thing\n",
    "Add the thing.\n",
    "Add a subject that is far too long to fit in fifty characters\n",
    "Add the thing\nno blank line\n",
    "Add the thing\n\nCo-authored-by: Agent <agent@example.com>\n",
    "fixup! Add the thing\n",
    "Add the thing\n\nThis body line is much too long because it runs past the limit of seventy-two.\n",
];

fn accepted(name: &str, message: &str) -> bool {
    let file = std::env::temp_dir().join(format!("sugarpill-{name}-{}", std::process::id()));
    fs::write(&file, message).unwrap();
    let status = Command::new("sh").arg(SCRIPT).arg(&file).status().unwrap();
    fs::remove_file(&file).unwrap();
    status.success()
}

#[test]
fn good_messages_pass() {
    for message in GOOD {
        assert!(accepted("good", message), "rejected: {message:?}");
    }
}

#[test]
fn bad_messages_fail() {
    for message in BAD {
        assert!(!accepted("bad", message), "accepted: {message:?}");
    }
}
