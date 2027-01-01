//! Each deliberate difference from klogg is a file in `docs/decisions/`
//! (`docs/decisions.md` says how to add one). This test checks every file's name
//! (`yyyyMMdd-hhmmss-topic.md`) and that it starts with a `# Topic` line. There is
//! no generated index to keep up to date, so PRs adding decisions don't conflict.

use std::path::{Path, PathBuf};

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

/// `20261227-173527-some-topic.md`: a UTC time, then a short topic.
fn valid_name(name: &str) -> bool {
    let b = name.as_bytes();
    name.len() > 19
        && name.ends_with(".md")
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && name[16..name.len() - 3]
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// The index lines, newest first, and the problems found in the entries.
fn entries() -> (Vec<String>, Vec<String>) {
    let mut names: Vec<String> = std::fs::read_dir(docs().join("decisions"))
        .expect("docs/decisions")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.reverse();
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        if !valid_name(&name) {
            problems.push(format!("{name}: not named yyyyMMdd-hhmmss-topic.md"));
            continue;
        }
        let text = std::fs::read_to_string(docs().join("decisions").join(&name)).unwrap();
        let Some(topic) = text.lines().next().and_then(|l| l.strip_prefix("# ")) else {
            problems.push(format!("{name}: doesn't start with a `# Topic` line"));
            continue;
        };
        lines.push(format!(
            "- [{stamp}](decisions/{name}) {topic}",
            stamp = &name[..15],
            topic = topic.trim()
        ));
    }
    (lines, problems)
}

#[test]
fn every_decision_has_a_valid_name_and_title() {
    let (lines, problems) = entries();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(!lines.is_empty(), "docs/decisions/ has no decisions");
}

#[test]
fn decisions_md_has_no_list_to_keep_up_to_date() {
    let text = std::fs::read_to_string(docs().join("decisions.md")).unwrap();
    assert!(
        !text.contains("](decisions/2"),
        "docs/decisions.md lists decisions again: PRs adding one would conflict there"
    );
}

#[test]
fn names() {
    assert!(valid_name("20261227-173527-right-click-selects.md"));
    assert!(!valid_name("2026-12-27-right-click.md"));
    assert!(!valid_name("20261227-173527-Right.md"));
    assert!(!valid_name("20261227-173527.md"));
}
