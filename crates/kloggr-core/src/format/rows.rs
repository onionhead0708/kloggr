//! The rows of table mode (#53) once a search, the column filters or a sort
//! apply: one pass over the file that finds each row's lines (its first
//! line and the stack trace lines after it), which rows are kept, and, for
//! a sort, their order. klogg has no table mode (klogg#510).
//!
//! - A row is kept when its first line passes every column filter and, with
//!   a search, when **any** of its lines matches (the owner's choice A).
//!   The lines of the rows left out are [`TableRows::left_out`]: the view
//!   hides them, as it hides the lines of Hide Matching Lines (#10).
//! - Sorting by a column keeps at most `limit` rows (Options, 100,000 by
//!   default): all of them when there are no more, else the first `limit`
//!   in that order (the top N), so memory stays bounded. Cells that are
//!   empty or can't be read sort last both ways, and ties keep the file's
//!   order.
//! - Newest first (the time column) needs no pass: see [`reversed_line`].
//! - A growing file is read on from where the pass stopped
//!   ([`TableRows::extend`]): new rows are filtered and slot into the sort.
//!
//! The pass reads each line's first [`PARSE_LIMIT`] bytes only, in blocks
//! on rayon's threads, like the search.

use std::cmp::Ordering;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use rayon::prelude::*;

use super::filter::RowFilter;
use super::table::PARSE_LIMIT;
use super::{Fields, Kind, Parser, RECORD_LIMIT};
use crate::file::LogFile;
use crate::line_index::Cancelled;
use crate::search::LineSet;

/// The default sort limit, in rows.
pub const DEFAULT_SORT_LIMIT: usize = 100_000;
/// The sort limits Options accepts.
pub const SORT_LIMITS: std::ops::RangeInclusive<usize> = 1_000..=10_000_000;
/// Bytes of a text cell kept as its sort key: cells equal that far keep
/// the file's order.
pub const TEXT_KEY: usize = 64;
/// Lines read by one job.
const BLOCK_LINES: usize = 16 * 1024;

/// Sorting by a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// The parser's column.
    pub column: usize,
    pub descending: bool,
    /// The most rows kept.
    pub limit: usize,
}

/// What the rows are asked for.
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub filter: RowFilter,
    /// The search's matching lines: rows without one are left out.
    pub matches: Option<std::sync::Arc<LineSet>>,
    /// Lines hidden by Hide Matching Lines (#10): a row whose first line is
    /// hidden is left out, and its other hidden lines aren't shown.
    pub hidden: Option<std::sync::Arc<LineSet>>,
    pub sort: Option<Sort>,
}

impl Query {
    /// Whether the rows are the file's: no pass is needed.
    pub fn is_plain(&self) -> bool {
        self.filter.is_empty() && self.matches.is_none() && self.sort.is_none()
    }
}

/// A row kept by a sort, in 16 bytes (the owner's bound on a sort's
/// memory, #53): its sort key as 8 bytes that compare in order, and its
/// lines `head..end`.
///
/// - Times and numbers are mapped to `u64`s in the same order.
/// - Text keeps its first 8 bytes; a longer cell is marked "long", and
///   long cells with the same 8 bytes are read again to compare their
///   first [`TEXT_KEY`] bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    key: u64,
    /// The first line (bits 0–47), the line count (48–62), long (63).
    at: u64,
}

/// A sort key: 8 ordered bytes, and whether the text is longer.
type KeyBytes = (u64, bool);

const HEAD_BITS: u32 = 48;
const LONG: u64 = 1 << 63;
/// No key (an empty cell, or one that can't be read): last both ways.
const NO_KEY: u64 = u64::MAX;

impl Record {
    fn new(lines: Range<usize>, key: Option<KeyBytes>) -> Self {
        // At most RECORD_LIMIT + 1 lines: fits its 15 bits.
        let len = (lines.end - lines.start) as u64;
        let (key, long) = key.unwrap_or((NO_KEY, false));
        Self {
            key,
            at: lines.start as u64 | len << HEAD_BITS | if long { LONG } else { 0 },
        }
    }

    /// The row's first line.
    pub fn head(&self) -> usize {
        (self.at & ((1 << HEAD_BITS) - 1)) as usize
    }

    /// The line after the row's last.
    pub fn end(&self) -> usize {
        self.head() + ((self.at & !LONG) >> HEAD_BITS) as usize
    }

    fn long(&self) -> bool {
        self.at & LONG != 0
    }

    /// Whether `other` has the same 8 bytes and both are long: only their
    /// text read again orders them.
    fn ties(&self, other: &Record) -> bool {
        self.key == other.key && self.key != NO_KEY && self.long() && other.long()
    }
}

/// The row being read when the pass stopped: the next lines may belong to
/// it.
#[derive(Clone, Debug)]
struct Open {
    head: usize,
    end: usize,
    /// Its first line passes the filters (and isn't hidden).
    head_passes: bool,
    key: Option<KeyBytes>,
    /// It is a line alone (no first line within [`RECORD_LIMIT`]): no line
    /// joins it.
    alone: bool,
}

/// A first line found by a block's job.
#[derive(Debug)]
struct Head {
    line: usize,
    passes: bool,
    key: Option<KeyBytes>,
}

/// The rows of a query, read up to [`line_count`](Self::line_count).
#[derive(Clone, Debug, Default)]
pub struct TableRows {
    /// The lines of the rows left out (file order; a sort shows only its
    /// records).
    left_out: LineSet,
    /// The lines that belong to the row above (a stack trace's), for
    /// folding.
    continuations: LineSet,
    /// With a sort: the kept rows, in order once [`extend`](Self::extend)
    /// returns. Shared with [`SortedRows`], not copied.
    records: Option<std::sync::Arc<Vec<Record>>>,
    /// With a sort at its limit: the last row kept. A new row after it in
    /// the order is left out at once, so the records stay near the limit.
    cutoff: Option<Record>,
    /// Rows kept, sorted or not.
    kept: usize,
    /// Rows read, kept or left out.
    total: usize,
    /// Lines read.
    lines: usize,
    open: Option<Open>,
    /// Whether the open row was counted (kept) or left out when the last
    /// pass ended, to undo before reading on.
    open_counted: Option<bool>,
    sort: Option<Sort>,
}

/// Progress of a pass: lines read of `total`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

impl TableRows {
    /// Reads `log`'s lines for `query`, from the start up to line `upto`
    /// (the lines the query's inputs cover: complete lines, searched and
    /// checked by the hide pattern).
    pub fn build(
        log: &LogFile,
        parser: &Parser,
        query: &Query,
        upto: usize,
        cancel: &AtomicBool,
        progress: impl FnMut(Progress),
    ) -> Result<Self, Cancelled> {
        let mut rows = TableRows {
            records: query.sort.map(|_| std::sync::Arc::default()),
            sort: query.sort,
            ..TableRows::default()
        };
        rows.extend(log, parser, query, upto, cancel, progress)?;
        Ok(rows)
    }

    /// Lines read: the rest of a growing file is read by
    /// [`extend`](Self::extend).
    pub fn line_count(&self) -> usize {
        self.lines
    }

    /// Rows kept, including those a sort's limit leaves out.
    pub fn kept(&self) -> usize {
        self.kept
    }

    /// Rows read, kept or left out.
    pub fn total(&self) -> usize {
        self.total
    }

    /// Whether a sort keeps fewer rows than were kept: the top N.
    pub fn is_top(&self) -> bool {
        self.records.as_ref().is_some_and(|r| r.len() < self.kept)
    }

    pub fn sort(&self) -> Option<Sort> {
        self.sort
    }

    /// The lines of the rows left out.
    pub fn left_out(&self) -> &LineSet {
        &self.left_out
    }

    /// The lines that belong to the row above.
    pub fn continuations(&self) -> &LineSet {
        &self.continuations
    }

    /// With a sort: the rows shown, in order.
    pub fn records(&self) -> Option<&[Record]> {
        self.records.as_deref().map(Vec::as_slice)
    }

    /// Reads on up to line `upto` (a growing file, or inputs covering more
    /// lines): the new lines join the last row, or are new rows, filtered
    /// and sorted in. The last row is read again from its first line, as
    /// the query's inputs may know more of it now.
    pub fn extend(
        &mut self,
        log: &LogFile,
        parser: &Parser,
        query: &Query,
        upto: usize,
        cancel: &AtomicBool,
        mut progress: impl FnMut(Progress),
    ) -> Result<(), Cancelled> {
        let count = upto.min(log.line_count());
        if count <= self.lines && self.lines > 0 {
            // Nothing new (a truncated file is read again by the caller).
            return Ok(());
        }
        self.reopen();
        let total = count - self.lines;
        let batch = BLOCK_LINES * rayon::current_num_threads().max(1) * 4;
        let start = self.lines;
        let mut from = self.lines;
        while from < count {
            if cancel.load(AtomicOrdering::Relaxed) {
                return Err(Cancelled);
            }
            let to = from.saturating_add(batch).min(count);
            let heads: Vec<Head> = (from..to)
                .step_by(BLOCK_LINES)
                .collect::<Vec<_>>()
                .into_par_iter()
                .map(|b| scan(log, parser, query, b..(b + BLOCK_LINES).min(to)))
                .flatten()
                .collect();
            self.feed(parser, query, heads, to);
            self.prune(log, parser);
            from = to;
            progress(Progress {
                done: from - start,
                total,
            });
        }
        self.close_open(query);
        self.finish(log, parser);
        Ok(())
    }

    /// Undoes what the last pass counted for its open row, and goes back
    /// to its first line: the next pass reads the whole row again, with
    /// the lines that may join it.
    fn reopen(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        if let Some(counted) = self.open_counted.take() {
            self.total -= 1;
            if counted {
                self.kept -= 1;
                if let Some(records) = &mut self.records
                    && let Some(i) = records.iter().rposition(|r| r.head() == open.head)
                {
                    std::sync::Arc::make_mut(records).remove(i);
                }
            } else {
                self.left_out.remove_range(open.head..open.end);
            }
        }
        self.continuations.remove_range(open.head..open.end);
        self.lines = open.head;
    }

    /// Takes the first lines found in the lines up to `to`, in order.
    fn feed(&mut self, parser: &Parser, query: &Query, heads: Vec<Head>, to: usize) {
        let alone_passes = query.filter.accepts(parser, b"", None);
        let joins = parser.joins_continuations();
        let mut next = self.lines;
        let mut heads = heads.into_iter().peekable();
        while next < to {
            let head_at = heads.peek().map_or(to, |h| h.line);
            // Lines before the next first line: the open row's, or alone.
            while next < head_at {
                let joins_open = joins
                    && self
                        .open
                        .as_ref()
                        .is_some_and(|o| !o.alone && next - o.head <= RECORD_LIMIT);
                if joins_open {
                    let open = self.open.as_mut().expect("open row");
                    let end = head_at.min(open.head + RECORD_LIMIT + 1);
                    for l in next..end {
                        self.continuations.insert(l);
                    }
                    open.end = end;
                    next = end;
                } else {
                    self.close_open(query);
                    let hidden = query.hidden.as_ref().is_some_and(|h| h.contains(next));
                    self.open = Some(Open {
                        head: next,
                        end: next + 1,
                        head_passes: alone_passes && !hidden,
                        key: None,
                        alone: true,
                    });
                    next += 1;
                }
            }
            if let Some(h) = heads.next() {
                self.close_open(query);
                self.open = Some(Open {
                    head: h.line,
                    end: h.line + 1,
                    head_passes: h.passes,
                    key: h.key,
                    alone: false,
                });
                next = h.line + 1;
            }
        }
        self.lines = to;
    }

    /// Counts the open row as kept or left out.
    fn close_open(&mut self, query: &Query) {
        let Some(open) = self.open.take() else {
            return;
        };
        self.total += 1;
        let lines = open.head..open.end;
        let keep = open.head_passes
            && query.matches.as_ref().is_none_or(|m| {
                m.iter_from(lines.start)
                    .next()
                    .is_some_and(|l| l < lines.end)
            });
        if keep {
            self.kept += 1;
            if let (Some(records), Some(sort)) = (&mut self.records, self.sort) {
                let record = Record::new(lines.clone(), open.key);
                // Past the last row a full sort keeps: left out now.
                let after = self.cutoff.is_some_and(|c| {
                    !record.ties(&c) && quick(&record, &c, sort.descending) == Ordering::Greater
                });
                if !after {
                    std::sync::Arc::make_mut(records).push(record);
                }
            }
        } else {
            self.left_out.insert_range(lines.start..=lines.end - 1);
        }
        // The last row read may still grow: remember how it was counted.
        self.open = Some(open);
        self.open_counted = Some(keep);
    }

    /// Keeps a sort's records at its limit while reading.
    fn prune(&mut self, log: &LogFile, parser: &Parser) {
        let (Some(records), Some(sort)) = (&mut self.records, self.sort) else {
            return;
        };
        if records.len() > sort.limit {
            let records = std::sync::Arc::make_mut(records);
            keep_top(records, sort, &|head| {
                full_key(log, parser, sort.column, head)
            });
            self.cutoff = records
                .iter()
                .copied()
                .max_by(|a, b| quick(a, b, sort.descending));
        }
    }

    /// Sorts the records and keeps the limit.
    fn finish(&mut self, log: &LogFile, parser: &Parser) {
        let (Some(records), Some(sort)) = (&mut self.records, self.sort) else {
            return;
        };
        let records = std::sync::Arc::make_mut(records);
        let full = |head| full_key(log, parser, sort.column, head);
        keep_top(records, sort, &full);
        sort_records(records, sort.descending, &full);
        // A vector grown by doubling can hold twice its rows.
        records.shrink_to_fit();
    }

    /// A file that grew: whether its open row was counted, for tests.
    #[cfg(test)]
    fn open_head(&self) -> Option<usize> {
        self.open.as_ref().map(|o| o.head)
    }
}

/// The order of two records by their 8 bytes, empty keys last both ways;
/// then a shorter text first (it ends where the other goes on); then by
/// line. Records that [tie](Record::ties) need their text read again.
fn quick(a: &Record, b: &Record, descending: bool) -> Ordering {
    let by_key = match (a.key == NO_KEY, b.key == NO_KEY) {
        (false, false) => {
            let o = a.key.cmp(&b.key).then(a.long().cmp(&b.long()));
            if descending { o.reverse() } else { o }
        }
        (false, true) => Ordering::Less,
        (true, false) => Ordering::Greater,
        (true, true) => Ordering::Equal,
    };
    by_key.then(a.head().cmp(&b.head()))
}

/// The first [`TEXT_KEY`] bytes of the sorted column's cell in line `head`.
fn full_key(log: &LogFile, parser: &Parser, column: usize, head: usize) -> Vec<u8> {
    let Some(line) = log.text_line_head(head, PARSE_LIMIT) else {
        return Vec::new();
    };
    let text = log.encoding().decode(&line);
    let text = text.as_bytes();
    let mut fields: Fields = Vec::new();
    if parser.fields_with(text, &mut parser.scratch(), &mut fields)
        && let Some(Some(range)) = fields.get(column)
    {
        let cell = &text[range.clone()];
        return cell[..cell.len().min(TEXT_KEY)].to_vec();
    }
    Vec::new()
}

/// Orders `tied` (records that [tie](Record::ties)) by their text read
/// again, then by line.
fn order_ties(tied: &mut [Record], descending: bool, full: &dyn Fn(usize) -> Vec<u8>) {
    let mut keyed: Vec<(Vec<u8>, Record)> = tied.iter().map(|r| (full(r.head()), *r)).collect();
    keyed.sort_by(|(x, a), (y, b)| {
        let o = if descending { y.cmp(x) } else { x.cmp(y) };
        o.then(a.head().cmp(&b.head()))
    });
    for (slot, (_, r)) in tied.iter_mut().zip(keyed) {
        *slot = r;
    }
}

/// Keeps the first `sort.limit` records in the order (the top N).
fn keep_top(records: &mut Vec<Record>, sort: Sort, full: &dyn Fn(usize) -> Vec<u8>) {
    let limit = sort.limit;
    if limit == 0 {
        records.clear();
        return;
    }
    if records.len() <= limit {
        return;
    }
    records.select_nth_unstable_by(limit - 1, |a, b| quick(a, b, sort.descending));
    // Records tying with the last one kept may belong on either side:
    // their text decides.
    let pivot = records[limit - 1];
    if pivot.long() && pivot.key != NO_KEY {
        let slots: Vec<usize> = (0..records.len())
            .filter(|&i| records[i].ties(&pivot))
            .collect();
        let mut tied: Vec<Record> = slots.iter().map(|&i| records[i]).collect();
        order_ties(&mut tied, sort.descending, full);
        // The slots are in order: those below the limit get the first.
        for (&i, r) in slots.iter().zip(tied) {
            records[i] = r;
        }
    }
    records.truncate(limit);
}

/// Sorts records: by their 8 bytes, then runs that tie by their text.
fn sort_records(records: &mut [Record], descending: bool, full: &dyn Fn(usize) -> Vec<u8>) {
    records.sort_unstable_by(|a, b| quick(a, b, descending));
    let mut start = 0;
    while start < records.len() {
        let mut end = start + 1;
        while end < records.len() && records[end].ties(&records[start]) {
            end += 1;
        }
        if end - start > 1 {
            order_ties(&mut records[start..end], descending, full);
        }
        start = end;
    }
}

/// The first lines in `lines`, with whether each passes the filters and
/// its key for the sort. With continuations kept apart, a line that doesn't
/// split isn't a first line; otherwise every line is one.
fn scan(log: &LogFile, parser: &Parser, query: &Query, lines: Range<usize>) -> Vec<Head> {
    let block = log.text_block(lines.clone());
    let encoding = log.encoding();
    let joins = parser.joins_continuations();
    let needs_fields = !query.filter.is_empty() || query.sort.is_some();
    let mut scratch = parser.scratch();
    let mut fields: Fields = Vec::new();
    let mut out = Vec::new();
    for (k, bytes) in block.iter_heads(PARSE_LIMIT).enumerate() {
        let line = lines.start + k;
        let text = encoding.decode(&bytes);
        let text = text.as_bytes();
        let hidden = query.hidden.as_ref().is_some_and(|h| h.contains(line));
        let split = if needs_fields {
            parser.fields_with(text, &mut scratch, &mut fields)
        } else {
            parser.is_match(text)
        };
        if joins && !split {
            continue;
        }
        let fields = split.then_some(&fields);
        let passes = !hidden
            && query.filter.line_may_pass(text)
            && query.filter.accepts(parser, text, fields);
        let key = match (query.sort, passes) {
            (Some(sort), true) => key_of(parser, sort.column, text, fields),
            _ => None,
        };
        out.push(Head { line, passes, key });
    }
    out
}

/// A row's sort key in `column`: 8 bytes that compare in the column's
/// order.
fn key_of(
    parser: &Parser,
    column: usize,
    text: &[u8],
    fields: Option<&Fields>,
) -> Option<KeyBytes> {
    let cell = &text[fields?.get(column)?.clone()?];
    let c = parser.columns().get(column)?;
    let (key, long) = match c.kind {
        Kind::Time => ((c.time_key(cell)? as u64) ^ (1 << 63), false),
        Kind::Number => {
            let bits = c.number(cell).filter(|x| !x.is_nan())?.to_bits();
            // Negative numbers reversed, positive ones above them.
            let key = if bits >> 63 == 1 {
                !bits
            } else {
                bits | 1 << 63
            };
            (key, false)
        }
        Kind::Text => {
            let mut bytes = [0u8; 8];
            let n = cell.len().min(8);
            bytes[..n].copy_from_slice(&cell[..n]);
            (u64::from_be_bytes(bytes), cell.len() > 8)
        }
    };
    Some((key.min(NO_KEY - 1), long))
}

/// The rows of a sort as the view shows them: each record's lines one
/// after the other, or only their first lines when folded. The records are
/// the pass's, shared.
#[derive(Clone, Debug, Default)]
pub struct SortedRows {
    records: std::sync::Arc<Vec<Record>>,
    /// Unfolded: the first view row of each record, then the row count.
    /// Folded, row `i` is record `i`.
    starts: Vec<usize>,
    /// Record indices by first line.
    by_head: Vec<u32>,
    folded: bool,
    hidden: Option<std::sync::Arc<LineSet>>,
}

impl SortedRows {
    pub fn new(rows: &TableRows, folded: bool, hidden: Option<std::sync::Arc<LineSet>>) -> Self {
        let records = rows.records.clone().unwrap_or_default();
        let mut sorted = Self {
            records,
            starts: Vec::new(),
            by_head: Vec::new(),
            folded,
            hidden,
        };
        if !folded {
            let mut starts = Vec::with_capacity(sorted.records.len() + 1);
            let mut at = 0;
            for r in sorted.records.iter() {
                starts.push(at);
                at += sorted.shown(r).max(1);
            }
            starts.push(at);
            sorted.starts = starts;
        }
        // At most SORT_LIMITS' 10 M records: they fit in a u32.
        let mut by_head: Vec<u32> = (0..sorted.records.len() as u32).collect();
        by_head.sort_unstable_by_key(|&i| sorted.records[i as usize].head());
        sorted.by_head = by_head;
        sorted
    }

    pub fn row_count(&self) -> usize {
        if self.folded {
            self.records.len()
        } else {
            *self.starts.last().unwrap_or(&0)
        }
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// The bytes the view's index takes, the records aside (they are the
    /// pass's, shared).
    pub fn heap_bytes(&self) -> usize {
        self.starts.capacity() * std::mem::size_of::<usize>()
            + self.by_head.capacity() * std::mem::size_of::<u32>()
    }

    fn is_hidden(&self, line: usize) -> bool {
        self.hidden.as_ref().is_some_and(|h| h.contains(line))
    }

    /// Whether some of `r`'s lines are hidden.
    fn has_hidden(&self, r: &Record) -> bool {
        self.hidden
            .as_ref()
            .is_some_and(|h| h.iter_from(r.head()).next().is_some_and(|l| l < r.end()))
    }

    /// The lines of `r` shown: those not hidden.
    fn shown(&self, r: &Record) -> usize {
        if !self.has_hidden(r) {
            return r.end() - r.head();
        }
        (r.head()..r.end()).filter(|&l| !self.is_hidden(l)).count()
    }

    /// The record in view row `row`, and the row its first line is in.
    fn index_of(&self, row: usize) -> Option<(usize, usize)> {
        if row >= self.row_count() {
            return None;
        }
        if self.folded {
            return Some((row, row));
        }
        let i = self.starts.partition_point(|&s| s <= row) - 1;
        Some((i, self.starts[i]))
    }

    /// The line shown in view row `row`.
    pub fn line_at(&self, row: usize) -> Option<usize> {
        let (i, start) = self.index_of(row)?;
        let r = &self.records[i];
        let k = row - start;
        if !self.has_hidden(r) {
            return Some(r.head() + k);
        }
        (r.head()..r.end()).filter(|&l| !self.is_hidden(l)).nth(k)
    }

    /// The view row showing `line`, or of the row it is in when it isn't
    /// shown (folded, or hidden); `None` when its row isn't kept.
    pub fn row_of(&self, line: usize) -> Option<usize> {
        let pos = self
            .by_head
            .partition_point(|&i| self.records[i as usize].head() <= line);
        let i = *self.by_head.get(pos.checked_sub(1)?)? as usize;
        let r = &self.records[i];
        if line >= r.end() {
            return None;
        }
        if self.folded {
            return Some(i);
        }
        let before = (r.head()..line).filter(|&l| !self.is_hidden(l)).count();
        Some(self.starts[i] + before.min(self.shown(r).saturating_sub(1)))
    }

    /// The record shown in view row `row`, and whether the row is its first
    /// line.
    pub fn record_at(&self, row: usize) -> Option<(&Record, bool)> {
        let (i, start) = self.index_of(row)?;
        Some((&self.records[i], start == row))
    }
}

/// The values of a column, for Values… (#53).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    /// Each value and how many rows have it, the most common first.
    pub values: Vec<(String, usize)>,
    /// Lines read (from the start).
    pub lines: usize,
    /// Every line was read, and no value was left out.
    pub complete: bool,
}

/// Counts parser column `column`'s values in the rows of the first
/// `max_lines` lines, keeping at most `max_values` different ones. Lines
/// that don't split (stack traces) are skipped.
pub fn column_values(
    log: &LogFile,
    parser: &Parser,
    column: usize,
    max_lines: usize,
    max_values: usize,
    cancel: &AtomicBool,
) -> Result<Values, Cancelled> {
    let lines = log.line_count().min(max_lines);
    let mut counts: std::collections::HashMap<Vec<u8>, usize> = Default::default();
    let mut complete = lines == log.line_count();
    let mut scratch = parser.scratch();
    let mut fields = Fields::new();
    for n in 0..lines {
        if n % BLOCK_LINES == 0 && cancel.load(AtomicOrdering::Relaxed) {
            return Err(Cancelled);
        }
        let Some(line) = log.text_line_head(n, PARSE_LIMIT) else {
            continue;
        };
        if !parser.fields_with(&line, &mut scratch, &mut fields) {
            continue;
        }
        let Some(range) = fields.get(column).cloned().flatten() else {
            continue;
        };
        let value = line[range].trim_ascii();
        if let Some(c) = counts.get_mut(value) {
            *c += 1;
        } else if counts.len() < max_values {
            counts.insert(value.to_vec(), 1);
        } else {
            complete = false;
        }
    }
    let mut values: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(v, c)| (String::from_utf8_lossy(&v).into_owned(), c))
        .collect();
    values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(Values {
        values,
        lines,
        complete,
    })
}

/// Newest first without a pass: the rows in reverse, each row's lines
/// still in the file's order (a stack trace under its line).
///
/// `row` counts from the top of `count` rows; `splits(k)` says whether row
/// `k` of the file order is a first line. Only the rows around `row` are
/// read: the row it falls in, at most [`RECORD_LIMIT`] lines each way.
/// Returns the file-order row shown.
pub fn reversed_line(
    parser: &Parser,
    row: usize,
    count: usize,
    splits: impl FnMut(usize) -> bool,
) -> Option<usize> {
    if row >= count {
        return None;
    }
    // The rows of the reversed order are the file's rows from the end, so
    // view row `row` falls in the file row holding line `count - 1 - row`,
    // at the same distance from that row's end as from its start.
    let q = count - 1 - row;
    let r = parser.record_of(q, count, splits);
    Some(r.start + (r.end - 1 - q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::filter::ColumnFilter;
    use crate::format::{ColumnSpec, Format};
    use std::io::Write as _;
    use std::sync::Arc;

    const LOG: &str = "\
2027-01-02 10:00:00 INFO 120 started
2027-01-02 10:00:01 ERROR 30 failed
\tat a.B(B.java:1)
\tat c.D(D.java:2)
2027-01-02 10:00:02 WARN 7 slow
2027-01-02 10:00:03 INFO 300 done
java.lang.Exception: NullPointer here
2027-01-02 10:00:04 DEBUG - idle
";

    fn parser() -> Parser {
        Parser::new(Format {
            name: "t".into(),
            pattern: Some(r"^(?P<time>\S+ \S+) (?P<level>\S+) (?P<ms>\S+) (?P<message>.*)$".into()),
            columns: vec![
                ColumnSpec {
                    name: "time".into(),
                    kind: Kind::Time,
                    ..ColumnSpec::default()
                },
                ColumnSpec {
                    name: "ms".into(),
                    kind: Kind::Number,
                    ..ColumnSpec::default()
                },
            ],
            ..Format::default()
        })
        .unwrap()
    }

    fn log_of(name: &str, text: &str) -> (std::path::PathBuf, LogFile) {
        let path =
            std::env::temp_dir().join(format!("kloggr-rows-{}-{name}.log", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let log = LogFile::open(&path).unwrap();
        (path, log)
    }

    fn rows(log: &LogFile, query: &Query) -> TableRows {
        TableRows::build(
            log,
            &parser(),
            query,
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap()
    }

    fn filter(column: usize, text: &str) -> RowFilter {
        RowFilter::new(vec![
            ColumnFilter::new(&parser(), column, text, true).unwrap(),
        ])
    }

    fn sorted_heads(rows: &TableRows) -> Vec<usize> {
        rows.records().unwrap().iter().map(|r| r.head()).collect()
    }

    #[test]
    fn values_of_a_column() {
        let (path, log) = log_of("values", LOG);
        let cancel = AtomicBool::new(false);
        let v = column_values(&log, &parser(), 1, usize::MAX, 100, &cancel).unwrap();
        assert!(v.complete);
        assert!(v.values[0].1 >= v.values.last().unwrap().1);
        let total: usize = v.values.iter().map(|v| v.1).sum();
        assert!(
            total > 0 && total < log.line_count(),
            "stack traces skipped"
        );
        // A cap on the values, or on the lines: not complete.
        let v = column_values(&log, &parser(), 1, usize::MAX, 1, &cancel).unwrap();
        assert_eq!(v.values.len(), 1);
        assert!(!v.complete);
        let v = column_values(&log, &parser(), 1, 2, 100, &cancel).unwrap();
        assert_eq!(v.lines, 2);
        assert!(!v.complete);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn filters_keep_whole_rows() {
        let (path, log) = log_of("filter", LOG);
        let r = rows(
            &log,
            &Query {
                filter: filter(1, "ERROR|WARN"),
                ..Query::default()
            },
        );
        assert_eq!(r.kept(), 2);
        assert_eq!(r.left_out().iter().collect::<Vec<_>>(), vec![0, 5, 6, 7]);
        assert_eq!(r.continuations().iter().collect::<Vec<_>>(), vec![2, 3, 6]);
        assert!(!r.is_top() && r.records().is_none());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_search_keeps_rows_with_any_matching_line() {
        let (path, log) = log_of("search", LOG);
        // Line 3 is a stack trace line of the row at line 1; line 6 of 5.
        let matches: LineSet = [3usize, 6].into_iter().collect();
        let r = rows(
            &log,
            &Query {
                matches: Some(Arc::new(matches)),
                ..Query::default()
            },
        );
        assert_eq!(r.kept(), 2);
        assert_eq!(r.left_out().iter().collect::<Vec<_>>(), vec![0, 4, 7]);
        // With a filter too: AND.
        let matches: LineSet = [3usize, 6].into_iter().collect();
        let r = rows(
            &log,
            &Query {
                matches: Some(Arc::new(matches)),
                filter: filter(1, "INFO"),
                ..Query::default()
            },
        );
        assert_eq!(r.kept(), 1);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn sorting_by_number_keeps_stack_traces_and_puts_empty_last() {
        let (path, log) = log_of("sort", LOG);
        let sort = |descending, limit| Query {
            sort: Some(Sort {
                column: 2,
                descending,
                limit,
            }),
            ..Query::default()
        };
        let up = rows(&log, &sort(false, 100));
        // 7, 30, 120, 300, then "-" (not a number) last.
        assert_eq!(sorted_heads(&up), vec![4, 1, 0, 5, 7]);
        let down = rows(&log, &sort(true, 100));
        assert_eq!(sorted_heads(&down), vec![5, 0, 1, 4, 7]);
        // The view shows each row's lines together.
        let view = SortedRows::new(&down, false, None);
        let shown: Vec<usize> = (0..view.row_count())
            .map(|r| view.line_at(r).unwrap())
            .collect();
        assert_eq!(shown, vec![5, 6, 0, 1, 2, 3, 4, 7]);
        for (row, &line) in shown.iter().enumerate() {
            assert_eq!(view.row_of(line), Some(row));
        }
        // Folded: first lines only; a stack trace line gives its row's.
        let folded = SortedRows::new(&down, true, None);
        assert_eq!(folded.row_count(), 5);
        assert_eq!(folded.line_at(2), Some(1));
        assert_eq!(folded.row_of(3), Some(2));
        // The top 2.
        let top = rows(&log, &sort(true, 2));
        assert_eq!(sorted_heads(&top), vec![5, 0]);
        assert!(top.is_top() && top.kept() == 5);
        assert_eq!(SortedRows::new(&top, false, None).row_of(4), None);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn sorting_text_and_time_is_stable() {
        let (path, log) = log_of("sort-text", LOG);
        let by = |column| {
            rows(
                &log,
                &Query {
                    sort: Some(Sort {
                        column,
                        descending: false,
                        limit: 100,
                    }),
                    ..Query::default()
                },
            )
        };
        // DEBUG, ERROR, INFO (0, then 5: the file's order), WARN.
        assert_eq!(sorted_heads(&by(1)), vec![7, 1, 0, 5, 4]);
        assert_eq!(sorted_heads(&by(0)), vec![0, 1, 4, 5, 7]);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn hidden_lines_and_rows() {
        let (path, log) = log_of("hidden", LOG);
        // Line 4 (a first line) and 2 (a stack trace line) are hidden.
        let hidden: Arc<LineSet> = Arc::new([2usize, 4].into_iter().collect());
        let q = Query {
            hidden: Some(hidden.clone()),
            sort: Some(Sort {
                column: 0,
                descending: true,
                limit: 100,
            }),
            ..Query::default()
        };
        let r = rows(&log, &q);
        assert_eq!(sorted_heads(&r), vec![7, 5, 1, 0]);
        let view = SortedRows::new(&r, false, Some(hidden));
        let shown: Vec<usize> = (0..view.row_count())
            .map(|r| view.line_at(r).unwrap())
            .collect();
        assert_eq!(shown, vec![7, 5, 6, 1, 3, 0]);
        assert_eq!(
            view.row_of(2),
            Some(4),
            "a hidden line gives the next shown"
        );
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn a_growing_file_is_read_on() {
        let (path, log) = log_of("grow", LOG);
        let matches = |lines: &[usize]| Some(Arc::new(lines.iter().copied().collect::<LineSet>()));
        let q = Query {
            // Only line 9 (added later) matches, a stack trace line of the
            // last row read (line 7).
            matches: matches(&[9]),
            ..Query::default()
        };
        let mut r = rows(&log, &q);
        assert_eq!(r.kept(), 0);
        assert_eq!(r.open_head(), Some(7));
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        f.write_all(b"\tat x.Y\n\tat NullPointer\n2027-01-02 10:00:05 INFO 1 next\n")
            .unwrap();
        drop(f);
        let grown = LogFile::open(&path).unwrap();
        r.extend(
            &grown,
            &parser(),
            &q,
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert_eq!(r.line_count(), 11);
        assert_eq!(r.kept(), 1, "the last row took the new lines");
        assert_eq!(r.total(), rows(&grown, &Query::default()).total());
        assert!(!r.left_out().contains(7) && !r.left_out().contains(9));
        assert!(r.left_out().contains(10));

        // A sort slots the new rows in.
        let q = Query {
            sort: Some(Sort {
                column: 2,
                descending: true,
                limit: 100,
            }),
            ..Query::default()
        };
        let mut r = rows(&log, &q);
        r.extend(
            &grown,
            &parser(),
            &q,
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert_eq!(sorted_heads(&r), vec![5, 0, 1, 4, 10, 7]);
        assert_eq!(
            r.records().unwrap().last().unwrap().end(),
            10,
            "line 7's row grew"
        );
        std::fs::remove_file(path).ok();
    }

    /// Lines, kept, total, left out, continuations and the sorted rows.
    type Summary = (
        usize,
        usize,
        usize,
        Vec<usize>,
        Vec<usize>,
        Vec<(usize, usize)>,
    );

    /// What a pass found, to compare a pass read on with a fresh one.
    fn summary(r: &TableRows) -> Summary {
        (
            r.line_count(),
            r.kept(),
            r.total(),
            r.left_out().iter().collect(),
            r.continuations().iter().collect(),
            r.records()
                .map(|rs| rs.iter().map(|x| (x.head(), x.end())).collect())
                .unwrap_or_default(),
        )
    }

    /// Reads `log` up to `first`, then on up to `second` with `later`'s
    /// inputs, and compares with a fresh pass of `later` up to `second`.
    fn read_on_is_fresh(
        log: &LogFile,
        grown: &LogFile,
        early: &Query,
        later: &Query,
        first: usize,
        second: usize,
    ) {
        let no = AtomicBool::new(false);
        let mut r = TableRows::build(log, &parser(), early, first, &no, |_| {}).unwrap();
        assert_eq!(r.line_count(), first);
        r.extend(grown, &parser(), later, second, &no, |_| {})
            .unwrap();
        let fresh = TableRows::build(grown, &parser(), later, second, &no, |_| {}).unwrap();
        assert_eq!(summary(&r), summary(&fresh));
    }

    /// #216 review (a): an incomplete last line isn't read until it ends,
    /// so text appended to it makes a row, as a fresh pass does.
    #[test]
    fn an_incomplete_last_line_waits() {
        let text = "2027-01-02 10:00:00 INFO 1 a\n2027-01-02 10:00:01 ER";
        let (path, log) = log_of("partial", text);
        let q = Query {
            filter: filter(1, "ERROR"),
            ..Query::default()
        };
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        f.write_all(b"ROR 2 b\n").unwrap();
        drop(f);
        let grown = LogFile::open(&path).unwrap();
        // The caller's limit: the complete lines.
        read_on_is_fresh(&log, &grown, &q, &q, 1, 2);
        let fresh = rows(&grown, &q);
        assert_eq!(fresh.kept(), 1);
        std::fs::remove_file(path).ok();
    }

    /// #216 review (b, c): a pass reads only the lines the search and the
    /// hide pattern cover; read on once they cover more, it gives what a
    /// fresh pass does, the last row read again from its first line.
    #[test]
    fn a_pass_reads_only_what_the_search_and_hide_cover() {
        let (path, log) = log_of("cover", LOG);
        let set = |lines: &[usize]| Some(Arc::new(lines.iter().copied().collect::<LineSet>()));
        // The search covered lines 0..3 (line 1 matches), then all (line 6
        // matches too, a stack trace line of row 5).
        let early = Query {
            matches: set(&[1]),
            ..Query::default()
        };
        let later = Query {
            matches: set(&[1, 6]),
            ..Query::default()
        };
        read_on_is_fresh(&log, &log, &early, &later, 3, LOG.lines().count());
        read_on_is_fresh(&log, &log, &early, &later, 6, LOG.lines().count());
        // Hidden lines checked up to 5, then all: line 7 is hidden later.
        let early = Query {
            hidden: set(&[2]),
            sort: Some(Sort {
                column: 2,
                descending: false,
                limit: 100,
            }),
            ..Query::default()
        };
        let later = Query {
            hidden: set(&[2, 7]),
            ..early.clone()
        };
        read_on_is_fresh(&log, &log, &early, &later, 5, LOG.lines().count());
        read_on_is_fresh(&log, &log, &early, &later, 7, LOG.lines().count());
        std::fs::remove_file(path).ok();
    }

    /// #216 review: a record is 16 bytes. Numbers keep their order with
    /// negative ones; text cells that share their first 8 bytes are read
    /// again, at the top N's cut too.
    #[test]
    fn compact_records_keep_the_order() {
        assert_eq!(std::mem::size_of::<Record>(), 16);
        let text = "\
2027-01-02 10:00:00 INFO -5 com.example.api.Zeta
2027-01-02 10:00:01 INFO 3.5 com.example.api.Alpha
2027-01-02 10:00:02 INFO -0.25 com.example
2027-01-02 10:00:03 INFO 12 com.example.api.Beta
2027-01-02 10:00:04 INFO 0 com.example.api.Alpha
";
        let (path, log) = log_of("compact", text);
        let sorted = |column: usize, descending: bool, limit: usize| {
            let q = Query {
                sort: Some(Sort {
                    column,
                    descending,
                    limit,
                }),
                ..Query::default()
            };
            sorted_heads(&rows(&log, &q))
        };
        assert_eq!(sorted(2, false, 100), [0, 2, 4, 1, 3], "ms, with negatives");
        assert_eq!(sorted(2, true, 100), [3, 1, 4, 2, 0]);
        // The message: "com.exam" for all, then their whole text (ties keep
        // the file's order).
        assert_eq!(sorted(3, false, 100), [2, 1, 4, 3, 0]);
        assert_eq!(sorted(3, true, 100), [0, 3, 1, 4, 2]);
        // The top 2 and top 3: the cut falls among the ties.
        assert_eq!(sorted(3, false, 2), [2, 1]);
        assert_eq!(sorted(3, false, 3), [2, 1, 4]);
        assert_eq!(sorted(3, true, 2), [0, 3]);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn cancel_and_progress() {
        let (path, log) = log_of("cancel", LOG);
        let cancel = AtomicBool::new(true);
        let q = Query {
            filter: filter(1, "INFO"),
            ..Query::default()
        };
        assert!(TableRows::build(&log, &parser(), &q, usize::MAX, &cancel, |_| {}).is_err());
        let mut seen = Vec::new();
        TableRows::build(
            &log,
            &parser(),
            &q,
            usize::MAX,
            &AtomicBool::new(false),
            |p| seen.push(p),
        )
        .unwrap();
        assert_eq!(seen.last(), Some(&Progress { done: 8, total: 8 }));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn reversed_keeps_stack_traces_under_their_row() {
        let p = parser();
        let lines: Vec<&str> = LOG.lines().collect();
        let splits = |k: usize| p.is_match(lines[k].as_bytes());
        let shown: Vec<usize> = (0..lines.len())
            .map(|r| reversed_line(&p, r, lines.len(), splits).unwrap())
            .collect();
        assert_eq!(shown, vec![7, 5, 6, 4, 1, 2, 3, 0]);
        assert_eq!(reversed_line(&p, 8, 8, splits), None);
    }

    #[test]
    fn huge_lines_are_read_by_their_head() {
        let mut text = String::from(LOG);
        let long = format!("2027-01-02 10:00:09 ERROR 5 {}\n", "x".repeat(20_000_000));
        text.push_str(&long);
        let (path, log) = log_of("huge", &text);
        let start = std::time::Instant::now();
        let r = rows(
            &log,
            &Query {
                filter: filter(1, "=ERROR"),
                ..Query::default()
            },
        );
        assert_eq!(r.kept(), 2);
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        let head = log.text_line_head(8, PARSE_LIMIT).unwrap();
        assert_eq!(head.len(), PARSE_LIMIT);
        assert_eq!(
            log.text_line_head(0, PARSE_LIMIT).unwrap(),
            log.text_line(0).unwrap()
        );
        std::fs::remove_file(path).ok();
    }
}
