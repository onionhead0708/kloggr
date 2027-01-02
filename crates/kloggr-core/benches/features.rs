//! Benchmarks of the v0.7.0 features: `cargo bench -p kloggr-core --bench features`.
//!
//! The same generated files as the `core` benches (`support/generate.rs`,
//! `KLOGGR_BENCH_SIZE_MB`, `KLOGGR_BENCH_DIR`). Each group times the engine
//! work the app does off the UI thread; drawing isn't included.
//!
//! - `hidden`: Hide matching lines (#10) with context lines (#194, #196):
//!   the search for the hidden lines, the context rebuilt around them, and
//!   one follow tick (new lines checked, context redone from the old end).
//! - `records`: Whole records (#16), the records of a search's matches.
//! - `within`: Search within results (#20), against the same search over
//!   the whole file.
//! - `filter_groups`: the search built from three checked groups of
//!   predefined filters (#22), in regex and in boolean mode.
//! - `follow`: a followed file that grew: check, map again, index the new
//!   bytes (lines per second into the index).
//! - `open_last`: File > Open Last (#57), the last 100 MiB of the file
//!   (run with `KLOGGR_BENCH_SIZE_MB=10240` for the 10 GiB figure).
//! - `table_rows`: table mode's pass (#53): a sort by time and by a text
//!   column (the top 100,000), a regex column filter, and a followed file
//!   read on by its last 1%. It prints the sort's bytes per row kept.
//!
//! The URL follower's cost per check (#74) needs a server: see the
//! `remote_poll` example.

#[path = "support/generate.rs"]
mod generate;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use generate::Profile;
use kloggr_core::format::filter::{ColumnFilter, RowFilter};
use kloggr_core::format::rows::{DEFAULT_SORT_LIMIT, Query, Record, Sort, SortedRows, TableRows};
use kloggr_core::format::{ColumnSpec, Format, Kind, Parser};
use kloggr_core::search::records::{DEFAULT_RECORD_LINES, DEFAULT_RECORD_START, Records};
use kloggr_core::search::{self, FilteredLines, HiddenLines, LineSet, Matcher, Pattern};
use kloggr_core::searches::{self, Mode, PredefinedFilter};
use kloggr_core::{FileChange, LogFile, OpenOptions, Start};

fn size_mb() -> u64 {
    std::env::var("KLOGGR_BENCH_SIZE_MB")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1024)
}

fn data_dir() -> PathBuf {
    std::env::var_os("KLOGGR_BENCH_DIR").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                .parent()
                .expect("target dir")
                .join("bench-data")
        },
        PathBuf::from,
    )
}

fn typical() -> LogFile {
    LogFile::open(generate::cached(&data_dir(), Profile::Typical, size_mb())).unwrap()
}

fn find(log: &LogFile, pattern: &Pattern, lines: std::ops::Range<usize>) -> LineSet {
    let never = AtomicBool::new(false);
    search::search_all(log, &Matcher::new(pattern).unwrap(), lines, &never).unwrap()
}

fn below(set: &LineSet, end: usize) -> LineSet {
    let mut out = LineSet::new();
    out.append_sorted(&set.iter().take_while(|&l| l < end).collect::<Vec<_>>());
    out
}

/// Hides 99% of the lines: those not taking 4950–4999 ms (1 in 100).
fn hide_pattern() -> Pattern {
    Pattern::regex(r"took=49[5-9]\dms").excluding()
}

/// Hidden lines with context lines, on the typical file: 99% of the lines
/// hidden, and the ERROR results among the lines shown (~20% of them) with
/// 3 lines before and after.
fn hidden(c: &mut Criterion) {
    let log = typical();
    let count = log.line_count();
    let never = AtomicBool::new(false);
    let hide = Matcher::new(&hide_pattern()).unwrap();
    let errors = Matcher::new(&Pattern::plain("ERROR")).unwrap();
    let hidden_set = find(&log, &hide_pattern(), 0..count);
    // The results of a search that skips the hidden lines (Search hidden
    // lines off): with it on, the results get no hidden lines at all.
    let mut matches = LineSet::new();
    matches.append_sorted(
        &find(&log, &Pattern::plain("ERROR"), 0..count)
            .iter()
            .filter(|&l| !hidden_set.contains(l))
            .collect::<Vec<_>>(),
    );
    eprintln!(
        "hidden: {} of {count} lines hidden ({:.2}%), {} matches shown",
        hidden_set.len(),
        hidden_set.len() as f64 * 100.0 / count as f64,
        matches.len()
    );
    let mut group = c.benchmark_group("hidden");
    group
        .sample_size(10)
        .measurement_time(Duration::from_secs(20));

    // The search for the lines to hide (Hide matching lines, or a new
    // hide pattern).
    group.throughput(Throughput::Bytes(log.byte_len() as u64));
    group.bench_function(BenchmarkId::new("hide_search_99pct", size_mb()), |b| {
        b.iter(|| search::search_all(&log, &hide, 0..count, &never).unwrap())
    });
    group.throughput(Throughput::Elements(matches.len() as u64));

    // The results' context rebuilt around the hidden lines (a new hidden
    // set, or context lines turned on with lines hidden).
    let mut base = FilteredLines::new();
    base.add_matches(&matches.iter().collect::<Vec<_>>());
    base.set_context(3, 3, count);
    let all_hidden = Arc::new(HiddenLines::new(hidden_set.clone(), count));
    group.bench_function(BenchmarkId::new("context_rebuild_3_3", size_mb()), |b| {
        b.iter_batched(
            || base.clone(),
            |mut f| {
                f.set_hidden(Some(all_hidden.clone()));
                f
            },
            BatchSize::LargeInput,
        )
    });
    // Context for every ERROR line (~20% of the file), nothing hidden, for
    // comparison.
    let mut plain = FilteredLines::new();
    plain.add_matches(
        &find(&log, &Pattern::plain("ERROR"), 0..count)
            .iter()
            .collect::<Vec<_>>(),
    );
    group.bench_function(
        BenchmarkId::new("context_rebuild_no_hidden", size_mb()),
        |b| {
            b.iter_batched(
                || plain.clone(),
                |mut f| {
                    f.set_context(3, 3, count);
                    f
                },
                BatchSize::LargeInput,
            )
        },
    );

    // One follow tick: `added` lines arrived. As `Crawler::grow_hidden`
    // does: the hidden set is copied (the views share it), its line count
    // grows, the new lines are checked and added, and the results redo the
    // context from the old end; the results' own search of the new lines
    // is included.
    for added in [1_000usize, 100_000] {
        let old = count - added;
        let mut f = FilteredLines::new();
        f.add_matches(&below(&matches, old).iter().collect::<Vec<_>>());
        f.set_context(3, 3, old);
        let h = Arc::new(HiddenLines::new(below(&hidden_set, old), old));
        f.set_hidden(Some(h.clone()));
        group.throughput(Throughput::Elements(added as u64));
        group.bench_function(BenchmarkId::new("follow_tick_lines", added), |b| {
            b.iter_batched(
                || (f.clone(), h.clone()),
                |(mut f, mut shared)| {
                    let view_copy = shared.clone(); // the main view's
                    let h = Arc::make_mut(&mut shared);
                    h.set_line_count(count);
                    let mut new = Vec::new();
                    search::search(&log, &hide, old..count, &never, |_, l| {
                        new.extend_from_slice(l)
                    })
                    .unwrap();
                    h.add(&new);
                    let mut found = Vec::new();
                    search::search(&log, &errors, old..count, &never, |_, l| {
                        found.extend_from_slice(l)
                    })
                    .unwrap();
                    found.retain(|&l| !h.is_hidden(l));
                    f.set_line_count(count);
                    f.add_matches(&found);
                    f.set_hidden_from(Some(shared.clone()), old);
                    (f, shared, view_copy)
                },
                BatchSize::LargeInput,
            )
        });
    }
    group.finish();
}

/// Whole records (#16): the records of the matches.
fn records(c: &mut Criterion) {
    let log = typical();
    let count = log.line_count();
    let never = AtomicBool::new(false);
    let mut group = c.benchmark_group("records");
    group
        .sample_size(10)
        .measurement_time(Duration::from_secs(20));
    let cases = [
        // Every line starts with a date: each record is one line, two
        // start checks per match.
        (
            "default_start_error_matches",
            DEFAULT_RECORD_START,
            Pattern::plain("ERROR"),
        ),
        // Records starting at ERROR lines (about 5 lines each), for the
        // matches of one worker (~3%).
        (
            "error_start_worker_matches",
            r"\bERROR\b",
            Pattern::plain("[worker-7]"),
        ),
    ];
    for (name, start, pattern) in cases {
        let records = Records::new(start, DEFAULT_RECORD_LINES).unwrap();
        let lines: Vec<usize> = find(&log, &pattern, 0..count).iter().collect();
        let found = records.records_of(&log, &lines, &never).unwrap();
        eprintln!(
            "records/{name}: {} matches, {} records, {} lines",
            lines.len(),
            found.len(),
            found.iter().map(|r| r.len()).sum::<usize>()
        );
        group.throughput(Throughput::Elements(lines.len() as u64));
        group.bench_function(BenchmarkId::new(name, size_mb()), |b| {
            b.iter(|| records.records_of(&log, &lines, &never).unwrap())
        });
    }
    group.finish();
}

/// Search within results (#20): `timeout` within the ERROR results (~20%)
/// and within one worker's (~3%), against `timeout` over the whole file.
fn within(c: &mut Criterion) {
    let log = typical();
    let count = log.line_count();
    let never = AtomicBool::new(false);
    let timeout = Matcher::new(&Pattern::plain("timeout")).unwrap();
    let mut group = c.benchmark_group("within");
    group
        .sample_size(10)
        .measurement_time(Duration::from_secs(20));
    group.bench_function(BenchmarkId::new("whole_file", size_mb()), |b| {
        b.iter(|| search::search_all(&log, &timeout, 0..count, &never).unwrap())
    });
    for (name, pattern) in [
        ("error_results_20pct", Pattern::plain("ERROR")),
        ("worker_results_3pct", Pattern::plain("[worker-7]")),
    ] {
        let lines = find(&log, &pattern, 0..count);
        group.bench_function(BenchmarkId::new(name, size_mb()), |b| {
            b.iter(|| {
                let mut n = 0;
                search::search_lines(&log, &timeout, &lines, &never, |_, f| n += f.len()).unwrap();
                n
            })
        });
    }
    group.finish();
}

/// Three groups of three predefined filters (#22), all checked: the search
/// the Filters drop-down builds, in regex and in boolean mode.
fn filter_groups(c: &mut Criterion) {
    let log = typical();
    let count = log.line_count();
    let never = AtomicBool::new(false);
    let filter = |name: &str, pattern: &str, regex: bool, group: &str| PredefinedFilter {
        name: name.into(),
        pattern: pattern.into(),
        regex,
        group: group.into(),
    };
    let filters = [
        filter("Errors", "ERROR", false, "Levels"),
        filter("Warnings", "WARN ", false, "Levels"),
        filter("Slow", r"took=49\d\dms", true, "Levels"),
        filter("Timeouts", "timeout retry", false, "Network"),
        filter("Closed", "connection closed", false, "Network"),
        filter("Worker 1", r"\[worker-1\]", true, "Network"),
        filter("DB misses", "database cache miss", false, "Storage"),
        filter("Big payload", "payload bytes queue", false, "Storage"),
        filter("Ids", r"id=99\d{4}\b", true, "Storage"),
    ];
    let (_, groups) = searches::filter_groups(&filters);
    assert_eq!(groups.len(), 3);
    let mut group = c.benchmark_group("filter_groups");
    group
        .sample_size(10)
        .measurement_time(Duration::from_secs(20));
    group.throughput(Throughput::Bytes(log.byte_len() as u64));
    for (name, mode) in [
        (
            "regex_9_filters",
            Mode {
                regex: true,
                boolean: false,
            },
        ),
        (
            "boolean_9_filters",
            Mode {
                regex: true,
                boolean: true,
            },
        ),
    ] {
        let text = searches::from_filters(&filters, mode);
        let pattern = if mode.boolean {
            Pattern::regex(text.clone()).boolean()
        } else {
            Pattern::regex(text.clone())
        };
        let matcher = Matcher::new(&pattern).unwrap();
        let n = search::search_all(&log, &matcher, 0..count, &never)
            .unwrap()
            .len();
        eprintln!("filter_groups/{name}: {n} matches for {text}");
        group.bench_function(BenchmarkId::new(name, size_mb()), |b| {
            b.iter(|| search::search_all(&log, &matcher, 0..count, &never).unwrap())
        });
    }
    group.finish();
}

/// A followed file grew by `chunk` bytes: `check`, then `reload_grown`
/// (map again, index the new bytes), as each follow tick does.
fn follow(c: &mut Criterion) {
    let source = std::fs::read(generate::cached(&data_dir(), Profile::Typical, 256)).unwrap();
    let base_len = 64 << 20;
    let base_len = base_len + source[base_len..].iter().position(|&b| b == b'\n').unwrap() + 1;
    let path = data_dir().join(format!("follow-{}.log", std::process::id()));
    let never = AtomicBool::new(false);
    let mut group = c.benchmark_group("follow");
    group
        .sample_size(20)
        .measurement_time(Duration::from_secs(10));
    for chunk in [64usize << 10, 1 << 20, 16 << 20] {
        let end = base_len + chunk;
        let end = end + source[end..].iter().position(|&b| b == b'\n').unwrap() + 1;
        let lines = source[base_len..end]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        group.throughput(Throughput::Elements(lines as u64));
        group.bench_function(
            BenchmarkId::new("grow_lines", format!("{}KiB", chunk >> 10)),
            |b| {
                b.iter_batched(
                    || {
                        std::fs::write(&path, &source[..base_len]).unwrap();
                        let log = LogFile::open(&path).unwrap();
                        let mut f = std::fs::OpenOptions::new()
                            .append(true)
                            .open(&path)
                            .unwrap();
                        f.write_all(&source[base_len..end]).unwrap();
                        log
                    },
                    |log| {
                        assert_eq!(log.check().unwrap(), FileChange::Grew);
                        log.reload_grown(&never, |_| {}).unwrap()
                    },
                    BatchSize::PerIteration,
                )
            },
        );
    }
    group.finish();
    let _ = std::fs::remove_file(&path);
}

/// File > Open Last (#57): the last 100 MiB of the typical file, against
/// opening it whole (the `core` bench's `index/typical`).
fn open_last(c: &mut Criterion) {
    let path = generate::cached(&data_dir(), Profile::Typical, size_mb());
    let never = AtomicBool::new(false);
    let mut group = c.benchmark_group("open_last");
    group
        .sample_size(20)
        .measurement_time(Duration::from_secs(10));
    for mb in [10u64, 100] {
        let options = OpenOptions {
            start: Start::LastBytes(mb << 20),
            ..OpenOptions::default()
        };
        group.bench_function(
            BenchmarkId::new(format!("last_{mb}MiB_of"), size_mb()),
            |b| b.iter(|| LogFile::open_with(&path, options, &never, |_| {}).unwrap()),
        );
    }
    group.finish();
}

/// The generated lines as a table: time, level, thread, message, ms.
fn table_parser() -> Parser {
    let column = |name: &str, kind| ColumnSpec {
        name: name.into(),
        kind,
        ..ColumnSpec::default()
    };
    Parser::new(Format {
        name: "bench".into(),
        pattern: Some(
            r"^(?P<time>\S+ \S+) (?P<level>\S+) +\[(?P<thread>[^\]]+)\] (?P<message>.*?) took=(?P<ms>\d+)ms$"
                .into(),
        ),
        columns: vec![
            column("time", Kind::Time),
            column("level", Kind::Text),
            column("thread", Kind::Text),
            column("message", Kind::Text),
            column("ms", Kind::Number),
        ],
        ..Format::default()
    })
    .unwrap()
}

/// Table mode's pass (#53).
fn table_rows(c: &mut Criterion) {
    let log = typical();
    let count = log.line_count();
    let parser = table_parser();
    let never = AtomicBool::new(false);
    let mut group = c.benchmark_group("table_rows");
    group
        .sample_size(10)
        .measurement_time(Duration::from_secs(30));
    group.throughput(Throughput::Elements(count as u64));
    let sort = |column: usize| Query {
        sort: Some(Sort {
            column,
            descending: true,
            limit: DEFAULT_SORT_LIMIT,
        }),
        ..Query::default()
    };
    let filter = Query {
        filter: RowFilter::new(vec![
            ColumnFilter::new(&parser, 3, "/timeout.*retry/", true).unwrap(),
        ]),
        ..Query::default()
    };
    let cases = [
        ("sort_time_top_100k", sort(0)),
        ("sort_message_top_100k", sort(3)),
        ("filter_regex_message", filter),
    ];
    for (name, query) in cases {
        let rows = TableRows::build(&log, &parser, &query, usize::MAX, &never, |_| {}).unwrap();
        if let Some(records) = rows.records() {
            let sorted = SortedRows::new(&rows, false, None);
            let bytes = std::mem::size_of_val(records) + sorted.heap_bytes();
            eprintln!(
                "table_rows/{name}: {} of {} rows, {} B a record, {:.1} B a row kept with the view's",
                records.len(),
                rows.total(),
                std::mem::size_of::<Record>(),
                bytes as f64 / records.len().max(1) as f64
            );
        } else {
            eprintln!(
                "table_rows/{name}: {} of {} rows",
                rows.kept(),
                rows.total()
            );
        }
        group.bench_function(BenchmarkId::new(name, size_mb()), |b| {
            b.iter(|| TableRows::build(&log, &parser, &query, usize::MAX, &never, |_| {}).unwrap())
        });
    }
    // Following: the pass read on by the last 1% of the lines, sorted.
    let query = sort(4);
    let first = count - count / 100;
    let start = TableRows::build(&log, &parser, &query, first, &never, |_| {}).unwrap();
    group.throughput(Throughput::Elements((count - first) as u64));
    group.bench_function(
        BenchmarkId::new("extend_last_1pct_sorted", size_mb()),
        |b| {
            b.iter_batched(
                || start.clone(),
                |mut rows| {
                    rows.extend(&log, &parser, &query, usize::MAX, &never, |_| {})
                        .unwrap();
                    rows
                },
                BatchSize::LargeInput,
            )
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    table_rows,
    hidden,
    records,
    within,
    filter_groups,
    follow,
    open_last
);
criterion_main!(benches);
