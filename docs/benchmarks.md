# Benchmarks

How to reproduce:

```bash
scripts/bench-vs-klogg.sh 1024           # kloggr vs klogg, 1 GiB files, best of 3
COLD=1 scripts/bench-vs-klogg.sh 10240   # the same, each file dropped from the page cache first
KLOGG_GREP=… scripts/bench-grep-vs-klogg.sh 1024   # search: kloggr-grep vs klogg_grep
cargo bench -p kloggr-core                # criterion suites (1 GiB files)
KLOGGR_BENCH_SIZE_MB=10240 cargo bench -p kloggr-core -- index   # 10 GB
cargo bench -p kloggr-core --bench features   # hidden lines, records, filter groups… (v0.7.0), table_rows (#53)
cargo run --release -p kloggr-core --example remote_poll -- 30   # the URL follower, per check
KLOGGR_INDEX=…/index KLOGGR_GREP=…/kloggr-grep   # the scripts time another build (an older version)
```

Test files are generated deterministically (`crates/kloggr-core/benches/support/generate.rs`)
and cached in `target/bench-data`:

| profile | lines |
|---|---|
| typical | timestamp, level, thread, 3–20 words, ids: 60–200 bytes |
| short | 1–4 words: 8–30 bytes, i.e. many lines per byte |
| long | 1–16 KiB of words, about 1 in 8 separated by a tab |
| utf16 | typical, encoded as UTF-16LE with a BOM |

Both tools run with a warm page cache, so the numbers measure CPU work, not disk,
except with `COLD=1`.

## 2026-11-08: 1 GiB, kloggr 4862bee + index shrink, klogg 24.11.0.0

Machine: Intel Core i7-7500U (2 cores / 4 threads, 2017 laptop), 14 GB RAM, NVMe,
Ubuntu 26.04, Rust 1.99.1 release build.

### Full indexing vs klogg

kloggr: `LogFile::open` (mmap, encoding detection, parallel index). klogg: the
"Indexing done, took …" time from its own log, headless (`QT_QPA_PLATFORM=offscreen`),
which excludes startup. Best of 3 runs.

| file | kloggr | klogg | speedup | kloggr index | klogg index |
|---|---|---|---|---|---|
| typical, 1 GiB | 274 ms (3.65 GiB/s) | 856 ms (1.17 GiB/s) | 3.1× | 12.3 MiB | 9.6 MiB |
| short, 1 GiB | 911 ms (1.10 GiB/s) | 2743 ms (0.36 GiB/s) | 3.0× | 60.3 MiB | 74.2 MiB |
| long, 1 GiB | 53 ms (18.8 GiB/s) | 158 s (0.01 GiB/s) | not comparable, see below | 0.2 MiB | 0.3 MiB |
| utf16, 1 GiB | 223 ms (4.48 GiB/s) | 666 ms (1.50 GiB/s) | 3.0× | 7.4 MiB | 7.1 MiB |

Notes:
- **long**: klogg expands tabs while indexing (`expandTabsInLine`) to get each line's
  display width, and on tab-heavy long lines this dominates. kloggr doesn't expand tabs
  during indexing yet (the view widens its scroll range as it meets wider lines), so this
  row isn't a like-for-like comparison. Recheck once kloggr computes expanded widths.
- **Index size**: kloggr stores 128-line blocks as a u64 base plus varint deltas (1–2
  bytes per line); klogg uses stream-vbyte relative to the block start. kloggr's index is
  about 25% larger on typical lines, smaller on short ones.

### Criterion (kloggr only)

| benchmark | time |
|---|---|
| index/typical 1 GiB | 298 ms (3.35 GiB/s) |
| index/short 1 GiB | 826 ms (1.21 GiB/s) |
| index/long 1 GiB | 89 ms (11.3 GiB/s) |
| index/utf16 1 GiB | 229 ms (4.36 GiB/s) |
| extend: append 1 MiB to a 63 MiB index (follow mode) | 299 µs (3.26 GiB/s) |
| 60 decoded lines at a random position (one screen) | 4.5 µs |
| one raw line at a random position | 0.79 µs |
| compressed index: `get` / `range(60)`, 10M lines | 252 ns / 638 ns |
| window of 200 columns in a 10 MB line: start / middle / end | 1.3 µs / 24 ms / 48 ms |
| encoding detection, 1 MiB: UTF-8 / UTF-16 BOM / Latin-1 (chardetng) | 0.65 ms / 3 ns / 123 ms |

Observations for later work:
- Drawing a 10 MB line scrolled to its end costs 48 ms per frame, because the window is
  decoded from the line start. Caching column checkpoints per long line would fix this.
- `chardetng` takes 123 ms on a 1 MiB non-UTF-8 sample. That's acceptable once per open,
  but a smaller sample would do.
- Short lines are the slowest case (1.1 GiB/s): the sequential append into the
  compressed index is the bottleneck, not the parallel scan.

## 2026-11-09: search, 1 GiB, kloggr feat/search

Same machine and files. `search::search_all` over the whole file: parallel per-line
matching with the `regex` crate, results in a Roaring bitmap. Criterion, warm cache.

| benchmark | time | throughput |
|---|---|---|
| plain, rare (`id=123456 `) | 286 ms | 3.50 GiB/s |
| plain, ~20% of lines (`ERROR`) | 301 ms | 3.32 GiB/s |
| plain, case-insensitive (`error`) | 406 ms | 2.46 GiB/s |
| regex (`took=\d{4}ms`) | 549 ms | 1.82 GiB/s |
| exclude (`DEBUG`, inverse) | 334 ms | 2.99 GiB/s |
| boolean (`"ERROR" and "timeout" and not("worker-1\b")`) | 412 ms | 2.43 GiB/s |
| plain, short lines (`cache`) | 1996 ms | 0.51 GiB/s |
| plain, UTF-16LE (`ERROR`, decoded per line) | 431 ms | 2.32 GiB/s |

Notes:
- **Boolean**: sub-patterns are matched lazily while the expression is evaluated, so
  `and`/`or` short-circuit. A `RegexSet` that runs every sub-pattern on every line took
  1187 ms.
- **Short lines** are bound by per-line overhead (~55M lines). A possible speed-up for
  UTF-8 files: run the regex over whole blocks and check only the lines where a
  candidate match starts (care needed with `\A`/`\z` and matches that cross lines).
- No klogg comparison yet: klogg has no headless search mode to time it the way
  `scripts/bench-vs-klogg.sh` times indexing.

### Quick find (2026-11-09)

`search::find::find` with no occurrence after the start, i.e. a scan of the whole
1 GiB typical file (klogg: "Reached end of file, no occurrence found").

| benchmark | time | throughput |
|---|---|---|
| forward, line 0 to the end | 291 ms | 3.43 GiB/s |
| backward, the end to line 0 | 289 ms | 3.46 GiB/s |

Blocks of rows are checked in parallel and the first (last) block with a match wins.
Decoding each block's line offsets once, instead of one index lookup per line,
took this from 1383 ms to 291 ms. klogg scans line by line on one thread.

### Overview bar (2026-11-09)

`search::overview::Overview::new`: the ticks for a 1000-pixel bar over 10 M lines,
with marks on every 1000th line.

| matches | time |
|---|---|
| every line (10 M) | 0.33 ms |
| 1 line in 100 (100 k) | 0.56 ms |

Once a pixel row holds 3 lines (the darkest tick), the iterator jumps to the next
row, so the cost depends on the bar height, not the match count. klogg walks every
match and mark. The view caches the ticks until the matches, marks, file or bar
height change.

## 2026-11-11: block search, and 10 GiB runs, kloggr feat/phase-6

Same machine, Rust 1.99.1 release build, criterion.

### Search over whole blocks (1 GiB)

`search_all` now runs a single UTF-8 pattern over a whole block of lines with a
multi-line copy of the regex, and checks a line on its own only when a match runs
past its end (`Matcher::match_block`). When most lines match, the rest of the block
is tested line by line instead, which is cheaper. Boolean patterns, UTF-16 files,
hidden ANSI sequences and blocks with carriage returns keep the per-line path.

| benchmark | 2026-11-09 | now | |
|---|---|---|---|
| plain, rare | 286 ms | 118 ms (8.49 GiB/s) | 2.4× |
| plain, ~20% of lines | 301 ms | 191 ms (5.24 GiB/s) | 1.6× |
| plain, case-insensitive | 406 ms | 290 ms (3.45 GiB/s) | 1.4× |
| regex (`took=\d{4}ms`, dense) | 549 ms | 556 ms (1.80 GiB/s) | same |
| exclude | 334 ms | 253 ms (3.95 GiB/s) | 1.3× |
| boolean | 412 ms | 431 ms | same path |
| plain, short lines | 1996 ms | 664 ms (1.51 GiB/s) | 3.0× |
| plain, UTF-16LE | 431 ms | 478 ms | same path |
| quick find, forward / backward | 291 / 289 ms | 305 / 306 ms | same path |

The "same path" rows didn't change code; their differences are run-to-run noise
on a laptop (quick find also reads lines through `LogFile::text_block` now).

### Reading instead of mapping (Windows)

On Windows the file is no longer kept mapped after indexing (`Access::Read`,
`docs/decisions.md`). With `KLOGGR_READ_FILES=1` on this machine, 256 MiB files
before the block search: search 7–32% slower, quick find about 40%, 60 lines at a
random position 8.1 µs instead of 4.9 µs.

### 10 GiB

`KLOGGR_BENCH_SIZE_MB=10240`. The files are close to this machine's 14 GB of RAM,
so part of each run reads from disk (NVMe); indexing, which touches every byte
once per sample, shows it most.

| benchmark | time | throughput |
|---|---|---|
| index, typical | 5.31 s | 1.88 GiB/s |
| index, short | 12.06 s | 0.83 GiB/s |
| index, long | 0.85 s | 11.8 GiB/s |
| index, UTF-16 | 2.90 s | 3.45 GiB/s |
| search, plain rare | 1.14 s | 8.80 GiB/s |
| search, plain ~20% | 1.95 s | 5.14 GiB/s |
| search, regex | 5.57 s | 1.80 GiB/s |
| search, short lines | 10.75 s | 0.93 GiB/s |

Search scales linearly from 1 GiB.

### Indexing vs klogg, 10 GiB

`KLOGG=~/dev/klogg/build_root/output/klogg PROFILES="typical short utf16" RUNS=2
scripts/bench-vs-klogg.sh 10240` (klogg 24.11 built from source, RelWithDebInfo).
Best of 2. The long-line file is left out: klogg needs about 2.5 minutes per GiB on it.

| file | kloggr | klogg | speedup | kloggr index | klogg index |
|---|---|---|---|---|---|
| typical, 10 GiB | 9.02 s (1.11 GiB/s) | 10.08 s (0.99 GiB/s) | 1.1× | 123.0 MiB | 96.4 MiB |
| short, 10 GiB | 16.45 s (0.61 GiB/s) | 26.91 s (0.37 GiB/s) | 1.6× | 603.1 MiB | 742.3 MiB |
| utf16, 10 GiB | 8.53 s (1.17 GiB/s) | 7.25 s (1.38 GiB/s) | 0.8× | 74.0 MiB | 70.6 MiB |

Unlike the 1 GiB runs (3× faster), these are mostly disk-bound: a 10 GiB file
doesn't stay in the page cache of a 14 GB machine, so both tools wait for the
NVMe drive, and the CPU work where kloggr is ahead matters less. kloggr's times
are also slower than criterion's (5.3 s for typical), which repeats each run with
whatever the previous one left cached.

To investigate: on the UTF-16 file klogg wins. It reads the file sequentially in
blocks, so the kernel's read-ahead keeps the drive busy; kloggr maps the file and
its threads fault pages in at several places at once. Advising the kernel
(`madvise(MADV_SEQUENTIAL)`/`MADV_WILLNEED` on the chunk ahead) or reading
batches with `read` while indexing may close the gap when the file isn't cached.

## 2026-11-13: search vs klogg_grep, 1 GiB, kloggr feat/phase-7-optional

`KLOGG_GREP=~/dev/klogg/build_root/output/klogg_grep scripts/bench-grep-vs-klogg.sh 1024`
(klogg 24.11 built from source, RelWithDebInfo; Intel i7-7500U, 4 threads). Best of 3,
wall clock of the whole process: start, index, search, and write the matching
lines to a file, with a warm page cache. Both tools printed the same lines, byte
for byte, except on UTF-16.

| search | file | kloggr-grep | (index + search) | klogg_grep | speedup | matches |
|---|---|---|---|---|---|---|
| plain, rare (`id=123456`) | typical | 417 ms | 290 + 115 ms | 1726 ms | 4.1× | 3 |
| plain, ~20% (`ERROR`) | typical | 1184 ms | 290 + 878 ms | 5002 ms | 4.2× | 1,470,710 |
| regex (`took=\d{4}ms`, dense) | typical | 2995 ms | 290 + 2667 ms | 14783 ms | 4.9× | 5,884,992 |
| plain, short lines (`cache`) | short | 3391 ms | 933 + 2413 ms | 40944 ms | 12.1× | 8,305,705 |
| plain, UTF-16LE (`ERROR`) | utf16 | 1123 ms | 230 + 852 ms | 1550 ms | – | 735,513 |

kloggr-grep's search time includes writing the lines, which is most of it when
many lines match (criterion's `search_all`, which only collects them, takes 191 ms
for `ERROR`). klogg_grep doesn't decode UTF-16: it found no line with `ERROR` in
that file, so its time there isn't comparable.

## 2026-11-13: read-ahead and tab widths while indexing, kloggr feat/phase-7-optional

Same machine. `scripts/bench-vs-klogg.sh` against klogg 24.11 built from source.

Two changes to indexing:
- **Read-ahead** (Linux and macOS): a thread reads the file sequentially, at
  most 512 MiB ahead of the indexer, and the indexer waits until the next
  128 MiB are read before each batch, so it finds the pages in memory instead of
  faulting them in from the drive. Blocks already in the page cache are skipped
  (`mincore`), so a cached file costs nothing more. `madvise(MADV_WILLNEED)` and
  `MADV_SEQUENTIAL` were tried first and gained under 10%.
- **Tab widths**: the longest line's width now expands tabs, as klogg's does.
  Each chunk measures its lines in the same `memchr2` pass that finds line feeds,
  so this moved per-line work out of the sequential loop and made indexing faster.

### Cold, 10 GiB

`COLD=1 PROFILES="typical short utf16" RUNS=2 scripts/bench-vs-klogg.sh 10240`: the
file is dropped from the page cache before each run. The NVMe drive reads 1.8 GB/s
(1.68 GiB/s) with `dd`.

| file | kloggr before | kloggr now | klogg | now vs klogg |
|---|---|---|---|---|
| typical | 13.4 s | 7.59 s (1.32 GiB/s) | 8.10 s (1.24 GiB/s) | 1.1× |
| short | 19.3 s | 9.24 s (1.08 GiB/s) | 24.29 s (0.41 GiB/s) | 2.6× |
| utf16 | 12.6 s | 7.01 s (1.43 GiB/s) | 6.37 s (1.57 GiB/s) | 0.9× |

"Before" is master's indexer, one cold run each. On UTF-16 klogg is still a little
ahead; both are close to the drive's speed.

### Warm, 1 GiB

`RUNS=3 scripts/bench-vs-klogg.sh 1024`, now with tab widths on both sides, so the
long-line row compares like with like.

| file | kloggr | klogg | speedup |
|---|---|---|---|
| typical | 167 ms (5.99 GiB/s) | 771 ms (1.30 GiB/s) | 4.6× |
| short | 711 ms (1.41 GiB/s) | 2354 ms (0.42 GiB/s) | 3.3× |
| long (tabs) | 173 ms (5.77 GiB/s) | 143.8 s (0.01 GiB/s) | 830× (one run) |
| utf16 | 115 ms (8.70 GiB/s) | 622 ms (1.61 GiB/s) | 5.4× |

Before these changes kloggr took 274 / 911 / 53 / 223 ms. The long file got slower
(53 to 173 ms) because its tabs are now counted; the others got faster.
Windows keeps indexing through the mapping without read-ahead: it has no
`mincore`, and reading a cached file again would cost about a fifth.

## 2027-01-02: v0.7.0, against v0.6.0 and klogg

Before the v0.7.0 release: indexing and search against v0.6.0 and klogg on
1 GiB and 10 GiB files, peak memory, and the features new in v0.7.0
(`benches/features.rs`, `examples/remote_poll.rs`).

**Machine:** a cloud VM, Intel Xeon @ 2.10 GHz, 4 vCPUs (one thread per core,
AVX-512), 15.7 GiB RAM, no swap, virtio disk reading 2.2 GB/s sequentially
(`dd` after `drop_caches`); Ubuntu 24.04 userland, Linux 6.18, Rust 1.99.1
release builds.

**Builds:** kloggr 0.7.0 is master at 6694b4a (every v0.7.0 feature merged);
0.6.0 is the `v0.6.0` tag (460caa4); klogg is 24.11.0, master 25c7de6, built
from source (RelWithDebInfo, no LTO, Vectorscan, the system's uchardet).

**Noise:** the VM has neighbours. The same binary varies by up to 20% between
criterion runs (regex search: 443 to 679 ms), so v0.6.0 and v0.7.0 were run
alternately, and differences under about 10% are noise. "Warm" means the file
was read once before timing; "cold" means it was dropped from the page cache
first (`COLD=1`, or `echo 3 > /proc/sys/vm/drop_caches`). A 10 GiB file only
just fits in this machine's page cache: another tool's run evicts part of it.

### Indexing, 1 GiB, warm

`scripts/bench-vs-klogg.sh 1024`, best of 3 (klogg on the long-line file: one
run). v0.6.0 and v0.7.0: the `index` example run alternately, best of 6.

| file | kloggr 0.7.0 | 0.6.0 / 0.7.0, alternating | klogg | 0.7.0 vs klogg |
|---|---|---|---|---|
| typical | 174 ms (5.74 GiB/s) | 143 / 140 ms | 657 ms (1.52 GiB/s) | 3.8× |
| short | 496 ms (2.02 GiB/s) | 449 / 457 ms | 1543 ms (0.65 GiB/s) | 3.1× |
| long (tabs) | 145 ms (6.91 GiB/s) | 119 / 119 ms | 64.6 s (0.02 GiB/s) | 446× |
| utf16 | 111 ms (9.04 GiB/s) | 87 / 84 ms | 500 ms (2.00 GiB/s) | 4.5× |

The script's kloggr column runs between klogg runs, which leave less of the
file cached than the alternating runs; v0.6.0 and v0.7.0 are the same
(criterion: 166 / 462 / 142 / 106 ms for v0.7.0, 177 / 470 / 152 / 116 ms
for v0.6.0).

### Indexing, 10 GiB

Best of 2.

| file | kloggr 0.7.0 cold | klogg cold | | kloggr 0.7.0 warm | klogg warm | |
|---|---|---|---|---|---|---|
| typical | 6.38 s (1.57 GiB/s) | 5.65 s (1.77 GiB/s) | 0.9× | 1.62 s (6.19 GiB/s) | 4.61 s | 2.9× |
| short | 5.67 s (1.76 GiB/s) | 15.37 s (0.65 GiB/s) | 2.7× | 4.26 s (2.35 GiB/s) | 14.95 s | 3.5× |
| utf16 | 5.64 s (1.77 GiB/s) | 4.36 s (2.29 GiB/s) | 0.8× | 1.24 s (8.07 GiB/s) | 4.03 s | 3.3× |

v0.6.0 against v0.7.0, alternating: cold (`drop_caches` before each run, best
of 2) typical 4.75 / 5.52 s, short 5.80 / 5.86 s, utf16 5.30 / 5.19 s; warm
(three pairs) utf16 1.10–1.16 / 1.04–1.10 s, typical 1.64–1.80 / 1.71–1.85 s,
short 4.80 / 4.27 s (best of 2). The first run after reading the file, v0.7.0's
both times, took 4.18 s (utf16) and 2.21 s (typical), still reading from the
disk, and is left out. The cold typical pair spread from 4.7 to 5.6 s on both
versions: the disk's noise, no change.

Cold, both tools are close to the disk's 2.2 GB/s, and klogg is ahead by
10–25% on typical and UTF-16 lines: it reads blocks sequentially, where
kloggr's read-ahead thread and the indexer share the mapping. On short lines
kloggr is still 2.7× faster: klogg is CPU-bound there even from disk.

### Peak memory while indexing

Sampled from `/proc/<pid>/status` every 5 ms (the tool's process tree):
`RssAnon` (heap) and `RssFile` (mapped file pages). kloggr maps the file, so
every page it reads counts in its RSS; those pages are the page cache,
shared and dropped first under memory pressure, not memory kloggr allocated.
klogg reads into buffers. Warm files; klogg is the whole app (Qt, offscreen),
stopped after its "Indexing done".

| file | kloggr 0.7.0 heap | kloggr mapped | klogg heap | klogg mapped |
|---|---|---|---|---|
| typical, 1 GiB | 14 MiB | 1026 MiB | 118 MiB | 45 MiB |
| short, 1 GiB | 70 MiB | 1026 MiB | 232 MiB | 46 MiB |
| utf16, 1 GiB | 9 MiB | 989 MiB | 116 MiB | 46 MiB |
| typical, 10 GiB | 127 MiB | 10030 MiB | 256 MiB | 45 MiB |

v0.6.0 is the same (14, 73 and 9 MiB of heap on the 1 GiB files). The heap is
mostly the line index (12.3 MiB for 7.35 M typical lines, 60 MiB for 55 M
short lines).

### Search vs klogg_grep, 1 GiB, warm

`scripts/bench-grep-vs-klogg.sh 1024`, best of 3: wall clock of the whole
process, writing the matching lines to a file. The boolean search is
kloggr-grep's only (klogg_grep has no boolean mode). The v0.6.0 column is a
separate run alternating the two kloggr-grep builds (v0.7.0's time in that run
in brackets).

| search | kloggr-grep 0.7.0 | (index + search) | kloggr-grep 0.6.0 | klogg_grep | vs klogg | matches |
|---|---|---|---|---|---|---|
| plain, rare (`id=123456`) | 231 ms | 160 + 62 ms | 223 ms (235) | 911 ms | 3.9× | 3 |
| plain, ~20% (`ERROR`) | 1007 ms | 165 + 742 ms | 1018 ms (969) | 3048 ms | 3.0× | 1,470,710 |
| case-insensitive (`(?i)error`) | 1078 ms | 160 + 767 ms | 1074 ms (1077) | 2901 ms | 2.7× | 1,470,710 |
| regex (`took=\d{4}ms`, 80%) | 2750 ms | 153 + 2158 ms | 2893 ms (2734) | 8582 ms | 3.1× | 5,884,992 |
| boolean (`"ERROR" and "timeout" and not("worker-1\b")`) | 1109 ms | 166 + 888 ms | 1104 ms (1228) | – | – | 707,758 |
| plain, short lines (`cache`) | 2503 ms | 500 + 1892 ms | 2507 ms (2547) | 22689 ms | 9.1× | 8,305,705 |
| plain, UTF-16LE (`ERROR`) | 829 ms | 106 + 670 ms | 829 ms (863) | 766 ms | – | 735,513 |

Both tools printed the same lines, except on UTF-16, which klogg_grep doesn't
decode (it finds nothing). With many matches, most of kloggr-grep's search
time is writing the lines: criterion's `search_all`, which only collects them,
takes 137 ms for `ERROR`.

### Search vs klogg_grep, 10 GiB

One run each. Each klogg_grep run evicts part of the file from the page
cache, so kloggr-grep's indexing part reads some of it from the disk again
(1.6–8 s instead of 1.6 s).

| search | kloggr-grep 0.7.0 | (index + search) | klogg_grep | vs klogg | matches |
|---|---|---|---|---|---|
| plain, rare | 2.35 s | 1.63 + 0.63 s | 8.93 s | 3.8× | 75 |
| plain, ~20% | 9.52 s | 1.63 + 7.77 s | 54.7 s | 5.7× | 14,704,490 |
| case-insensitive | 11.6 s | 2.09 + 8.30 s | 58.8 s | 5.1× | 14,704,490 |
| regex, 80% | 26.3 s | 2.13 + 22.8 s | 206.8 s | 7.9× | 58,828,085 |
| boolean | 14.7 s | 2.59 + 10.2 s | – | – | 7,076,720 |
| plain, short lines | 31.3 s | 7.88 + 22.9 s | 4222 s (70 min) | 135× | 83,089,492 |
| plain, UTF-16LE | 17.1 s | 8.03 + 8.32 s | 8.2 s | – | 7,352,176 (klogg_grep: 0) |

klogg_grep's output slowed down as it went on the short-line file (to
0.35 MB/s near the end, with 0.9 GiB resident), so its time there grows
faster than the file.

### Criterion, v0.7.0 against v0.6.0

`cargo bench -p kloggr-core --bench core` on each version, one after the
other; the rows with a large difference were run twice more, alternating.

| benchmark | v0.7.0 | v0.6.0 | |
|---|---|---|---|
| index, typical / short / long / utf16 | 166 / 462 / 142 / 106 ms | 177 / 470 / 152 / 116 ms | same |
| search, plain rare / ~20% | 69 / 137 ms | 81 / 163 ms | same |
| search, case-insensitive / exclude | 204 / 190 ms | 229 / 211 ms | same |
| search, short lines / UTF-16 | 502 / 274 ms | 592 / 297 ms | same |
| search, regex (three runs) | 679, 615, 443 ms | 553, 458, 508 ms | noise |
| search, boolean (three runs) | 530, 526, 455 ms | 493, 441, 425 ms | see below |
| quick find, forward / backward | 191 / 214 ms | 204 / 206 ms | same |
| 60 lines at a random position | 4.8 µs | 4.6 µs | same |
| extend: append 1 MiB to 63 MiB (three runs) | 237, 209, 208 µs | 213, 205, 201 µs | same |

The indexing and search code didn't change between the versions (`search()`,
the matcher, the boolean evaluator and the line index are the same, and so are
the `regex`, `memchr` and `rayon` versions). The boolean search looks 5–20%
slower in criterion, but kloggr-grep, alternating seven times, searched in a
median 487 ms (v0.7.0) against 472 ms (v0.6.0): 3%, inside the noise. If it
is real, it comes from code generation (the search module grew by the hidden
lines and records code), not from a change to the search.

### v0.7.0 features

`cargo bench -p kloggr-core --bench features` on the typical file, 1 GiB
(7.35 M lines) and 10 GiB (73.5 M lines). Engine work only; drawing isn't
included.

| benchmark | 1 GiB | 10 GiB |
|---|---|---|
| Hide matching lines: the search for the lines to hide, 99% hidden (#10) | 141 ms (7.1 GiB/s) | 1.76 s |
| Context lines 3 + 3, rebuilt with 99% hidden: 14,659 / 147,134 shown ERROR matches (#194, #196) | 112 ms | 1.84 s |
| Context lines 3 + 3, rebuilt with nothing hidden: 1.47 M / 14.7 M matches | 59 ms | 761 ms |
| Follow tick with 99% hidden and context lines: 1,000 new lines | 0.33 ms | 2.95 ms |
| Follow tick, the same: 100,000 new lines | 7.0 ms | 13.7 ms |
| Whole records (#16): the records of 1.47 M ERROR matches, default start (a record per line) | 895 ms | |
| Whole records: records starting at ERROR lines, for 230,500 `[worker-7]` matches (176,335 records, 1.73 M lines) | 748 ms | |
| Search within results (#20): `timeout` within the ERROR results (20% of the lines) | 197 ms | |
| Search within results: within the `[worker-7]` results (3%) | 46 ms | |
| (the same search over the whole file) | 349 ms | |
| Filter groups (#22): 3 groups of 3 filters, all ticked, regex mode (one alternation) | 498 ms (2.0 GiB/s) | |
| Filter groups: the same 9 filters in boolean mode (`or`) | 1306 ms (0.78 GiB/s) | |
| Open Last (#57): the last 10 MiB | 2.6 ms | 3.1 ms |
| Open Last: the last 100 MiB | 15.2 ms | 19.5 ms |

A followed file that grew: `check` (reads 2 × 64 KiB) and `reload_grown` (maps
again, indexes the new bytes), on a 64 MiB file:

| growth | time | lines per second into the index |
|---|---|---|
| 64 KiB (455 lines) | 302 µs | 1.5 M |
| 1 MiB (7,190 lines) | 565 µs | 12.7 M |
| 16 MiB (115,000 lines) | 2.8 ms | 41 M |

The URL follower (#74), `remote_poll 30`: a local server in another process,
an 8 MiB file, the shortest check interval (10 ms), for 30 s.

| served file | checks | time per check | CPU per check |
|---|---|---|---|
| not growing | 2,881 | 10.42 ms (0.42 ms over the interval) | 142 µs |
| growing by 10,000 lines/s (23 MB in 30 s) | 2,873 | 10.44 ms | 164 µs |

At the default interval of 5 s that is about 0.003% of one core. The first
download of 8 MiB took 20 ms.

Notes:
- **Context lines with hidden lines** cost about 7.6 µs per shown match with
  99% hidden, against 0.04 µs with nothing hidden: each context line is found
  by stepping over the hidden run before or after it (about 100 lines here).
  The rebuild runs on the UI thread (`Crawler::push_hidden_to_results_from`),
  so hiding 99% of a 10 GiB file while context lines are on freezes the window
  for about 2 s; 1 GiB, about 0.1 s. Matches on hidden lines would cost more
  (12.5 s for 1.47 M at 1 GiB), but the results never hold them: applying a
  hide pattern searches again without them, and with Search hidden lines on,
  the results get no hidden set.
- **The follow tick** grows with the file: each tick copies the hidden set
  (`Arc::make_mut`, as the views share it), 9 MB at 10 GiB with 99% hidden.
  3 ms per tick is fine; at 100 GB it would be about 30 ms.
- **Filter groups in boolean mode** are 2.6× slower than the same filters as
  one regex: each filter is its own matcher, tried line by line, where a
  regex alternation runs over whole blocks.
- **Open Last** costs the same on 1 and 10 GiB (the index of the part only),
  against 1.6 s (warm) to 5.5 s (cold) for the whole 10 GiB file.

## 2027-01-02: table mode's pass (#53, PR 3)

`cargo bench -p kloggr-core --bench features -- table_rows` on the typical
file, 1 GiB (7.35 M lines), warm, in the cloud VM (4 cores): the pass the
app runs on a worker when a sort or a column filter changes. The format is a
regex with five columns (time, level, thread, message, ms). The pass reads
the lines in order on one thread; parsing the line with the regex is most of
its time.

| benchmark | 1 GiB | rows a second |
|---|---|---|
| Sort by time, descending: the top 100,000 | 7.4 s | 0.99 M |
| Sort by the message (text), descending: the top 100,000 | 9.4 s | 0.79 M |
| Column filter `/timeout.*retry/` on the message (1.24 M rows kept) | 6.9 s | 1.07 M |
| Following: the pass read on by the last 1% (73,546 lines), sorted by ms | 130 ms | 0.57 M |

A kept row of a sort takes 16 bytes (its key as 8 ordered bytes, its first
line and line count); the view's index of the rows adds 12 (folded: 4), so
28 bytes a row: 2.8 MB for the default 100,000 rows, 280 MB at the maximum of
10,000,000. Text keys that share their first 8 bytes are read again to be
ordered.
