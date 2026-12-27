//! `docs/decisions.md` is an index of the files in `docs/decisions/`, one per
//! decision, newest first. This test fails when the index is out of date;
//! `KLOGGR_UPDATE_DECISIONS=1 cargo test -p kloggr-core --test decisions_index`
//! rewrites it (after adding an entry, or after a merge conflict in the index).

use std::path::{Path, PathBuf};

/// The line after which the index is generated.
const MARKER: &str =
    "<!-- The list below is generated from docs/decisions/: don't edit it by hand. -->";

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
fn decisions_index_is_up_to_date() {
    let (lines, problems) = entries();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let path = docs().join("decisions.md");
    let current = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let head = current
        .split_once(MARKER)
        .map(|(head, _)| head)
        .unwrap_or_else(|| panic!("docs/decisions.md lacks the line {MARKER}"));
    let wanted = format!("{head}{MARKER}\n\n{}\n", lines.join("\n"));
    if current == wanted {
        return;
    }
    if std::env::var_os("KLOGGR_UPDATE_DECISIONS").is_some() {
        std::fs::write(&path, wanted).unwrap();
        return;
    }
    panic!(
        "docs/decisions.md is out of date with docs/decisions/: run \
         KLOGGR_UPDATE_DECISIONS=1 cargo test -p kloggr-core --test decisions_index"
    );
}

#[test]
fn names() {
    assert!(valid_name("20261227-173527-right-click-selects.md"));
    assert!(!valid_name("2026-12-27-right-click.md"));
    assert!(!valid_name("20261227-173527-Right.md"));
    assert!(!valid_name("20261227-173527.md"));
}
