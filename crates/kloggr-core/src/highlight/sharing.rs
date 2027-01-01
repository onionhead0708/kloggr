//! Sharing highlighters: the clipboard format used to copy and paste
//! highlighters and sets, the built-in sets shipped with kloggr, and
//! reading a shared file in any of the formats kloggr knows.
//!
//! None of this is in klogg, which only imports and exports `.conf` files
//! (variar/klogg#224, #433, #502, #509).

use serde::{Deserialize, Serialize};

use super::{Highlighter, HighlighterSet, HighlighterSets, klogg_conf, new_id};

/// Highlighters and sets as text, for the clipboard or a shared file:
///
/// ```toml
/// [[highlighters]]
/// pattern = "ERROR"
/// back_color = "#ff9e9e"
///
/// [[sets]]
/// name = "Mine"
/// [[sets.highlighters]]
/// pattern = "WARN"
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub highlighters: Vec<Highlighter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<HighlighterSet>,
}

impl Clip {
    pub fn highlighters(highlighters: Vec<Highlighter>) -> Self {
        Self {
            highlighters,
            sets: Vec::new(),
        }
    }

    pub fn sets(sets: Vec<HighlighterSet>) -> Self {
        Self {
            highlighters: Vec::new(),
            sets,
        }
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The highlighters and sets in `text`, `None` if it holds neither.
    /// Sets get new ids, so a pasted copy is a new set.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut clip: Self = toml::from_str(text).ok()?;
        if clip.highlighters.is_empty() && clip.sets.is_empty() {
            return None;
        }
        for set in &mut clip.sets {
            set.id = new_id();
        }
        Some(clip)
    }

    /// Every highlighter: the loose ones, then those of the sets.
    pub fn all_highlighters(&self) -> Vec<Highlighter> {
        self.highlighters
            .iter()
            .chain(self.sets.iter().flat_map(|s| &s.highlighters))
            .cloned()
            .collect()
    }
}

/// The files of `builtin/`, one set each.
const BUILTIN: &[&str] = &[
    include_str!("builtin/log-levels.toml"),
    include_str!("builtin/syslog.toml"),
    include_str!("builtin/access-log.toml"),
    include_str!("builtin/stack-traces.toml"),
    include_str!("builtin/logback-log4j.toml"),
    include_str!("builtin/python-logging.toml"),
    include_str!("builtin/logcat.toml"),
    include_str!("builtin/journalctl.toml"),
];

/// The sets that ship with kloggr (`src/highlight/builtin/`), each with a
/// new id: adding one makes the user's own copy.
pub fn builtin_sets() -> Vec<HighlighterSet> {
    BUILTIN
        .iter()
        .filter_map(|text| match toml::from_str::<HighlighterSet>(text) {
            Ok(mut set) => {
                set.id = new_id();
                Some(set)
            }
            Err(e) => {
                tracing::error!("built-in highlighter set: {e}");
                None
            }
        })
        .collect()
}

/// The sets in a shared file, whatever its format: kloggr's
/// `highlighters.toml`, a [`Clip`] or one set (as in `builtin/`), or a
/// klogg `.conf` export. Empty if it holds none.
pub fn import_text(text: &str) -> Vec<HighlighterSet> {
    let fresh = |mut sets: Vec<HighlighterSet>| {
        for set in &mut sets {
            set.id = new_id();
        }
        sets
    };
    if let Ok(sets) = toml::from_str::<HighlighterSets>(text)
        && !sets.sets.is_empty()
    {
        return fresh(sets.sets);
    }
    if let Some(clip) = Clip::from_text(text)
        && !clip.sets.is_empty()
    {
        return clip.sets;
    }
    if let Ok(set) = toml::from_str::<HighlighterSet>(text) {
        return fresh(vec![set]);
    }
    klogg_conf::import(text).sets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::{Color, CompiledSet};
    use std::path::Path;

    #[test]
    fn clip_round_trip() {
        let h = Highlighter {
            pattern: "ERROR".into(),
            back_color: Color::parse("#ff9e9e"),
            fore_color: None,
            ..Highlighter::default()
        };
        let text = Clip::highlighters(vec![h.clone()]).to_text();
        assert!(text.contains("[[highlighters]]"), "{text}");
        let clip = Clip::from_text(&text).unwrap();
        assert_eq!(clip.highlighters, std::slice::from_ref(&h));

        let mut set = HighlighterSet::new("Mine");
        set.highlighters.push(h.clone());
        set.file_patterns.push("**/*.log".into());
        let clip = Clip::from_text(&Clip::sets(vec![set.clone()]).to_text()).unwrap();
        assert_eq!(clip.sets.len(), 1);
        assert_ne!(clip.sets[0].id, set.id, "a pasted set is a new one");
        assert_eq!(clip.sets[0].name, "Mine");
        assert_eq!(clip.sets[0].file_patterns, ["**/*.log"]);
        assert_eq!(clip.all_highlighters(), [h]);
    }

    #[test]
    fn clip_rejects_other_text() {
        assert_eq!(Clip::from_text("ERROR"), None);
        assert_eq!(Clip::from_text(""), None);
        assert_eq!(Clip::from_text("name = \"x\""), None);
    }

    #[test]
    fn builtin_sets_load_and_compile() {
        let sets = builtin_sets();
        assert_eq!(sets.len(), BUILTIN.len());
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Log levels",
                "syslog",
                "HTTP access log",
                "Stack traces",
                "logback / log4j",
                "Python logging",
                "Android logcat",
                "journalctl",
            ]
        );
        for set in &sets {
            assert!(!set.highlighters.is_empty(), "{}", set.name);
            let (_, errors) = CompiledSet::compile(&set.highlighters);
            assert!(errors.is_empty(), "{}: {errors:?}", set.name);
        }
        // Each call gives new ids.
        assert_ne!(builtin_sets()[0].id, sets[0].id);
    }

    fn colours(set: &HighlighterSet, line: &str) -> bool {
        let (compiled, _) = CompiledSet::compile(&set.highlighters);
        let found = compiled.match_line(line);
        found.line.is_some() || !found.spans.is_empty()
    }

    #[test]
    fn builtin_sets_colour_their_logs() {
        let sets = builtin_sets();
        let set = |name: &str| sets.iter().find(|s| s.name == name).unwrap();
        let levels = set("Log levels");
        assert!(colours(levels, "2026-12-27 10:00:01,123 ERROR db: refused"));
        assert!(colours(levels, "id 0a1b2c3d-0000-4000-8000-00000000abcd"));
        assert!(!colours(levels, "nothing here"));
        let syslog = set("syslog");
        assert!(colours(
            syslog,
            "Dec 27 10:00:01 host sshd[42]: Accepted key"
        ));
        let access = set("HTTP access log");
        assert!(colours(
            access,
            r#"10.0.0.7 - - [27/Dec/2026:10:00:01 +0000] "GET / HTTP/1.1" 503 12"#
        ));
        let traces = set("Stack traces");
        assert!(colours(traces, "\tat com.example.Main.run(Main.java:12)"));
        assert!(colours(traces, "java.lang.IllegalStateException: boom"));
        assert!(colours(traces, r#"  File "app.py", line 3, in <module>"#));
    }

    /// The text each highlighter of `set` colours in `line`, in line order.
    fn coloured(set: &HighlighterSet, line: &str) -> Vec<String> {
        let (compiled, _) = CompiledSet::compile(&set.highlighters);
        let found = compiled.match_line(line);
        assert!(found.line.is_none(), "{line}");
        let mut ranges = found.spans.ranges();
        ranges.sort_by_key(|r| r.start);
        ranges.into_iter().map(|r| line[r].to_string()).collect()
    }

    /// The application formats of #31, each split into its fields.
    #[test]
    fn builtin_sets_colour_the_fields_of_application_logs() {
        let sets = builtin_sets();
        let set = |name: &str| sets.iter().find(|s| s.name == name).unwrap();
        let java = set("logback / log4j");
        assert!(java.file_patterns.is_empty());
        assert_eq!(
            coloured(
                java,
                "2026-12-31 10:00:01.120 [http-nio-8080-exec-3] INFO  c.e.api.OrderController - GET /orders/88 200"
            ),
            [
                "2026-12-31 10:00:01.120",
                "http-nio-8080-exec-3",
                "INFO",
                "c.e.api.OrderController"
            ]
        );
        assert_eq!(
            coloured(
                java,
                "10:00:01.412 [main] WARN  c.e.jobs.Cleanup - 3 files left"
            ),
            ["10:00:01.412", "main", "WARN", "c.e.jobs.Cleanup"]
        );
        assert_eq!(
            coloured(java, "\tat com.example.Main.run(Main.java:12)"),
            Vec::<String>::new()
        );

        let python = set("Python logging");
        assert!(python.file_patterns.is_empty());
        assert_eq!(
            coloured(
                python,
                "2026-12-31 10:00:01,120 - app.db - ERROR - connection refused"
            ),
            ["2026-12-31 10:00:01,120", "app.db", "ERROR"]
        );
        assert_eq!(
            coloured(python, "WARNING:root:disk 85% full"),
            ["WARNING", "root"]
        );
        assert_eq!(coloured(python, "plain text"), Vec::<String>::new());

        let logcat = set("Android logcat");
        assert_eq!(logcat.file_patterns, ["**/logcat*"]);
        assert!(logcat.applies_to(Path::new("/home/me/logcat-2026-12-31.txt")));
        assert!(!logcat.applies_to(Path::new("/var/log/app.log")));
        assert_eq!(
            coloured(
                logcat,
                "12-31 10:00:01.120  412  413 E ActivityManager: ANR in com.example"
            ),
            ["12-31 10:00:01.120", "412", "413", "E", "ActivityManager"]
        );
        assert_eq!(
            coloured(
                logcat,
                "12-31 10:00:02.007 1200 1255 I chatty  : uid=1000 expire 3 lines"
            ),
            ["12-31 10:00:02.007", "1200", "1255", "I", "chatty"]
        );

        let journal = set("journalctl");
        assert!(journal.file_patterns.is_empty());
        assert_eq!(
            coloured(
                journal,
                "Dec 31 10:00:01 myhost systemd[1]: Started nginx.service."
            ),
            ["Dec 31 10:00:01", "myhost", "systemd", "Started"]
        );
        assert_eq!(
            coloured(
                journal,
                "2026-12-31T10:00:01+0100 myhost sshd[812]: Accepted publickey for anna"
            ),
            ["2026-12-31T10:00:01+0100", "myhost", "sshd"]
        );
        assert_eq!(
            coloured(
                journal,
                "Dec 31 10:00:05 myhost systemd[1]: nginx.service: Failed with result 'exit-code'."
            ),
            [
                "Dec 31 10:00:05",
                "myhost",
                "systemd",
                "nginx.service: Failed with result 'exit-code'."
            ]
        );
        let (compiled, _) = CompiledSet::compile(&journal.highlighters);
        assert!(compiled.match_line("-- Boot 3f2a9c --").line.is_some());

        // Each set leaves the other formats alone, so several can be on.
        let lines = [
            "2026-12-31 10:00:01.120 [main] INFO  c.e.App - start",
            "2026-12-31 10:00:01,120 - app.db - ERROR - connection refused",
            "CRITICAL:root:giving up after 3 retries",
            "12-31 10:00:01.120  412  413 I ActivityManager: Start proc",
            "Dec 31 10:00:01 myhost systemd[1]: Started nginx.service.",
        ];
        for (set, own) in [(java, 0), (python, 1), (logcat, 3), (journal, 4)] {
            for (k, line) in lines.iter().enumerate() {
                let own = k == own || (own == 1 && k == 2);
                assert_eq!(!coloured(set, line).is_empty(), own, "{}: {line}", set.name);
            }
        }
    }

    #[test]
    fn import_any_format() {
        let mut sets = HighlighterSets::default();
        sets.sets.push(HighlighterSet::new("A"));
        let text = toml::to_string(&sets).unwrap();
        let imported = import_text(&text);
        assert_eq!(imported.len(), 1);
        assert_ne!(imported[0].id, sets.sets[0].id);
        // One set, as the built-in files.
        let one = import_text(BUILTIN[0]);
        assert_eq!(one[0].name, "Log levels");
        // A clip with sets.
        let clip = Clip::sets(vec![HighlighterSet::new("B")]).to_text();
        assert_eq!(import_text(&clip)[0].name, "B");
        // A klogg export.
        let conf = klogg_conf::export(&sets);
        assert_eq!(import_text(&conf)[0].name, "A");
        assert!(import_text("just text").is_empty());
    }
}
