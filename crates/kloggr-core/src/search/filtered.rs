//! Rows of the filtered view: search matches, the lines around them
//! (context, like `grep -B/-A`; not in klogg) and marks (klogg:
//! `LogFilteredData`, `Marks`).

use std::sync::Arc;

use super::{HiddenLines, LineSet};

/// Which lines the filtered view shows (klogg: `LogFilteredData::Visibility`,
/// in the order of klogg's visibility box and its 1/2/3 shortcuts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    MarksAndMatches,
    Marks,
    Matches,
}

impl Visibility {
    pub const ALL: [Self; 3] = [Self::MarksAndMatches, Self::Marks, Self::Matches];

    pub fn label(self) -> &'static str {
        match self {
            Self::MarksAndMatches => "Marks and matches",
            Self::Marks => "Marks",
            Self::Matches => "Matches",
        }
    }

    /// The next entry, wrapping (klogg: `v`).
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 3]
    }

    /// The previous entry, wrapping (klogg: `shift-v`).
    pub fn prev(self) -> Self {
        Self::ALL[(self as usize + 2) % 3]
    }

    fn shows_matches(self) -> bool {
        self != Self::Marks
    }
}

/// How a line is drawn in the bullet margin (klogg: `LineTypeFlags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LineKind {
    pub matched: bool,
    pub marked: bool,
    /// Shown only as context: a line before or after a match, or another
    /// line of a match's record (#16).
    pub context: bool,
}

/// Search matches and marks of one file, and the rows they make in the
/// filtered view.
#[derive(Debug, Clone, Default)]
pub struct FilteredLines {
    matches: LineSet,
    marks: LineSet,
    /// `matches ∪ marks`, kept up to date (klogg: `marks_and_matches_`).
    both: LineSet,
    /// Context lines before and after each match (`grep -B`, `-A`).
    before: usize,
    after: usize,
    /// The file's line count, which context lines stay below.
    line_count: usize,
    /// Whole records (#16): the lines of the matches' records.
    whole_records: bool,
    records: LineSet,
    /// With context or whole records: the matches, the lines around them
    /// and their records; else empty.
    with_context: LineSet,
    /// With context or whole records: `with_context ∪ marks`; else empty.
    all: LineSet,
    visibility: Visibility,
    /// Lines hidden in the main view (#10): context lines leave them out
    /// and count only shown lines (#194).
    hidden: Option<Arc<HiddenLines>>,
    /// Bumped on every change of matches or marks, to let views cache what
    /// they compute from them.
    generation: u64,
}

impl FilteredLines {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    pub fn set_visibility(&mut self, visibility: Visibility) {
        self.visibility = visibility;
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn matches(&self) -> &LineSet {
        &self.matches
    }

    pub fn marks(&self) -> &LineSet {
        &self.marks
    }

    /// The lines shown, one per row, with the current visibility. Context
    /// lines come with the matches, not with the marks alone.
    pub fn rows(&self) -> &LineSet {
        let context = self.has_extra();
        match self.visibility {
            Visibility::MarksAndMatches if context => &self.all,
            Visibility::MarksAndMatches => &self.both,
            Visibility::Marks => &self.marks,
            Visibility::Matches if context => &self.with_context,
            Visibility::Matches => &self.matches,
        }
    }

    /// Context lines before and after each match.
    pub fn context(&self) -> (usize, usize) {
        (self.before, self.after)
    }

    pub fn has_context(&self) -> bool {
        self.before > 0 || self.after > 0
    }

    /// Rows beyond the matches: context lines or whole records. Then a
    /// line separates the groups of rows that aren't next to each other.
    pub fn has_extra(&self) -> bool {
        self.has_context() || self.whole_records
    }

    pub fn whole_records(&self) -> bool {
        self.whole_records
    }

    /// Shows each match's whole record (#16), as added with
    /// [`add_records`](Self::add_records); off drops them.
    pub fn set_whole_records(&mut self, on: bool) {
        if on == self.whole_records {
            return;
        }
        self.whole_records = on;
        self.records.clear();
        self.rebuild_context();
    }

    /// Adds the lines of records, shown with whole records on.
    pub fn add_records(&mut self, records: &[std::ops::Range<usize>]) {
        if !self.whole_records || records.is_empty() {
            return;
        }
        self.generation += 1;
        for r in records.iter().filter(|r| !r.is_empty()) {
            let range = r.start..=r.end - 1;
            self.records.insert_range(range.clone());
            self.with_context.insert_range(range.clone());
            self.all.insert_range(range);
        }
    }

    /// The lines shown with the matches: context lines, records and the
    /// matches themselves.
    pub fn shown_with_matches(&self) -> usize {
        if self.has_extra() {
            self.with_context.len()
        } else {
            self.matches.len()
        }
    }

    /// Shows `before` lines before and `after` lines after each match, in a
    /// file of `line_count` lines; 0 and 0 show the matches alone.
    pub fn set_context(&mut self, before: usize, after: usize, line_count: usize) {
        if (before, after, line_count) == (self.before, self.after, self.line_count) {
            return;
        }
        self.before = before;
        self.after = after;
        self.line_count = line_count;
        self.rebuild_context();
    }

    /// The file now has `line_count` lines: the context after the last
    /// matches can reach the new ones. Call before adding their matches.
    pub fn set_line_count(&mut self, line_count: usize) {
        let old = self.line_count;
        if line_count == old {
            return;
        }
        self.line_count = line_count;
        if !self.has_context() {
            return;
        }
        if line_count < old {
            self.rebuild_context();
            return;
        }
        // With hidden lines the context after a match can reach further
        // back than `after` lines: the tail is done again.
        if self.hidden.is_some() {
            self.rebuild_from(old);
            return;
        }
        // Only matches within `after` lines of the old end gain context.
        self.generation += 1;
        let mut next = match old.checked_sub(self.after + 1) {
            Some(from) => self.matches.next_after(from),
            None => self.matches.min(),
        };
        while let Some(m) = next {
            self.add_context_of(m);
            next = self.matches.next_after(m);
        }
    }

    /// Leaves the lines of `hidden` out of the context lines (#194): the
    /// lines before and after a match are the shown ones, as in the main
    /// view. `None` (nothing hidden, or Search hidden lines) counts every
    /// line.
    pub fn set_hidden(&mut self, hidden: Option<Arc<HiddenLines>>) {
        let same = match (&hidden, &self.hidden) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if same {
            return;
        }
        self.hidden = hidden;
        if self.has_context() {
            self.rebuild_context();
        }
    }

    /// [`set_hidden`](Self::set_hidden) for a set that differs from the
    /// current one only at `from` and after: the file grew, and its new
    /// lines were checked (following). Only the context that can reach
    /// those lines is done again.
    pub fn set_hidden_from(&mut self, hidden: Option<Arc<HiddenLines>>, from: usize) {
        if hidden.is_none() || self.hidden.is_none() {
            return self.set_hidden(hidden);
        }
        self.hidden = hidden;
        if self.has_context() {
            self.rebuild_from(from);
        }
    }

    /// The lines from `from` on changed (grown, or hidden differently):
    /// does the context of the matches whose windows reach them again.
    fn rebuild_from(&mut self, from: usize) {
        let Some(h) = self.hidden.clone() else {
            return self.rebuild_context();
        };
        if !self.has_context() {
            return;
        }
        self.generation += 1;
        // The line `n` shown lines before `line` (0 when there are fewer).
        let back = |line: usize, n: usize| {
            let mut l = line;
            for _ in 0..n {
                match h.prev_shown(l) {
                    Some(p) => l = p,
                    None => return 0,
                }
            }
            l
        };
        // Only lines from `from` on can have changed: they are dropped, and
        // done again with the matches whose windows reach them, from
        // `reach` on (the earlier ones end `after` shown lines before).
        let reach = back(from, self.after);
        self.with_context.remove_from(from);
        self.all.remove_from(from);
        let mut tail = LineSet::new();
        for m in self.matches.iter_from(reach) {
            self.context_into(m, &mut tail);
        }
        self.with_context.union_with(&tail);
        self.with_context.union_with(&self.records);
        self.all.union_with(&self.with_context);
        self.all.union_with(&self.marks);
    }

    fn context_of(&self, line: usize) -> std::ops::RangeInclusive<usize> {
        let last = self.line_count.saturating_sub(1).max(line);
        line.saturating_sub(self.before)..=(line + self.after).min(last)
    }

    /// Adds the context lines of the match on `line` to `out`.
    fn context_into(&self, line: usize, out: &mut LineSet) {
        let range = self.context_of(line);
        let Some(h) = self.hidden.as_ref().filter(|h| {
            line < h.line_count()
                // Nothing hidden in the window: the plain range (cheap).
                && h.lines()
                    .iter_from(*range.start())
                    .next()
                    .is_some_and(|l| l <= *range.end())
        }) else {
            out.insert_range(range);
            return;
        };
        // The shown lines next to it, as rows of the main view are.
        out.insert(line);
        let mut l = line;
        for _ in 0..self.before {
            let Some(p) = h.prev_shown(l) else { break };
            out.insert(p);
            l = p;
        }
        let end = self.line_count.max(line + 1);
        let mut l = line + 1;
        for _ in 0..self.after {
            match h.next_shown(l) {
                Some(n) if n < end => {
                    out.insert(n);
                    l = n + 1;
                }
                _ => break,
            }
        }
    }

    fn add_context_of(&mut self, line: usize) {
        let mut lines = LineSet::new();
        self.context_into(line, &mut lines);
        self.with_context.union_with(&lines);
        self.all.union_with(&lines);
    }

    fn rebuild_context(&mut self) {
        self.generation += 1;
        self.with_context.clear();
        self.all.clear();
        if !self.has_extra() {
            return;
        }
        let matches = std::mem::take(&mut self.matches);
        let mut with_context = LineSet::new();
        for m in matches.iter() {
            self.context_into(m, &mut with_context);
        }
        self.matches = matches;
        self.with_context = with_context;
        self.with_context = self.with_context.union(&self.records);
        self.all = self.with_context.union(&self.marks);
    }

    pub fn row_count(&self) -> usize {
        self.rows().len()
    }

    /// The file line shown in `row` (klogg: `getMatchingLineNumber`).
    pub fn line_at(&self, row: usize) -> Option<usize> {
        self.rows().nth(row)
    }

    /// The row showing `line`, or else the row of the closest line before
    /// it, or 0 (klogg: `getLineIndexNumber`).
    pub fn row_of(&self, line: usize) -> usize {
        self.rows().rank(line + 1).saturating_sub(1)
    }

    pub fn kind(&self, line: usize) -> LineKind {
        let matched = self.matches.contains(line);
        LineKind {
            matched,
            marked: self.marks.contains(line),
            context: !matched && self.has_extra() && self.with_context.contains(line),
        }
    }

    /// Drops the matches, keeping the marks (klogg: `clearSearch`). A new
    /// search in "Marks" visibility switches back to show its matches.
    pub fn clear_matches(&mut self) {
        self.generation += 1;
        self.matches.clear();
        self.records.clear();
        self.both = self.marks.clone();
        self.with_context.clear();
        self.all = if self.has_extra() {
            self.marks.clone()
        } else {
            LineSet::new()
        };
        if !self.visibility.shows_matches() {
            self.visibility = Visibility::MarksAndMatches;
        }
    }

    /// Adds a batch of matches: sorted, and after those already added.
    pub fn add_matches(&mut self, lines: &[usize]) {
        self.generation += 1;
        self.matches.append_sorted(lines);
        self.both.extend(lines.iter().copied());
        if self.has_extra() {
            for &l in lines {
                self.add_context_of(l);
            }
        }
    }

    /// Marks `lines`, or unmarks them if they are all marked already (klogg:
    /// `markLinesFromMain`). Lines `>= line_count` are ignored.
    pub fn toggle_marks(&mut self, lines: impl IntoIterator<Item = usize>, line_count: usize) {
        let lines: Vec<usize> = lines.into_iter().filter(|&l| l < line_count).collect();
        self.generation += 1;
        if lines.iter().all(|&l| self.marks.contains(l)) {
            for l in lines {
                self.marks.remove(l);
                if !self.matches.contains(l) {
                    self.both.remove(l);
                }
                if self.has_extra() && !self.with_context.contains(l) {
                    self.all.remove(l);
                }
            }
        } else {
            for l in lines {
                self.marks.insert(l);
                self.both.insert(l);
                if self.has_extra() {
                    self.all.insert(l);
                }
            }
        }
    }

    /// Replaces the marks with `marks`, e.g. those of another results tab
    /// of the same file: marks are shared by the tabs, unlike klogg's.
    pub fn set_marks(&mut self, marks: &LineSet) {
        if self.marks == *marks {
            return;
        }
        self.generation += 1;
        self.marks = marks.clone();
        self.both = self.matches.union(&self.marks);
        if self.has_extra() {
            self.all = self.with_context.union(&self.marks);
        }
    }

    pub fn clear_marks(&mut self) {
        self.generation += 1;
        self.marks.clear();
        self.both = self.matches.clone();
        if self.has_extra() {
            self.all = self.with_context.clone();
        }
    }

    /// First mark after `line` (klogg: `getMarkAfter`, `]`).
    pub fn next_mark(&self, line: usize) -> Option<usize> {
        self.marks.next_after(line)
    }

    /// Last mark before `line` (klogg: `getMarkBefore`, `[`).
    pub fn prev_mark(&self, line: usize) -> Option<usize> {
        self.marks.prev_before(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(f: &FilteredLines) -> Vec<usize> {
        f.rows().iter().collect()
    }

    #[test]
    fn visibility_cycles() {
        use Visibility::*;
        assert_eq!(MarksAndMatches.next(), Marks);
        assert_eq!(Matches.next(), MarksAndMatches);
        assert_eq!(MarksAndMatches.prev(), Matches);
        assert_eq!(Marks.prev(), MarksAndMatches);
    }

    #[test]
    fn rows_follow_visibility() {
        let mut f = FilteredLines::new();
        f.add_matches(&[2, 5]);
        f.add_matches(&[9]);
        f.toggle_marks([5, 7], 100);
        assert_eq!(rows(&f), [2, 5, 7, 9]);
        f.set_visibility(Visibility::Marks);
        assert_eq!(rows(&f), [5, 7]);
        f.set_visibility(Visibility::Matches);
        assert_eq!(rows(&f), [2, 5, 9]);
        assert_eq!(f.row_count(), 3);
        assert_eq!(f.line_at(1), Some(5));
        assert_eq!(f.line_at(3), None);
    }

    #[test]
    fn row_of_finds_nearest_row_before() {
        let mut f = FilteredLines::new();
        f.add_matches(&[10, 20, 30]);
        assert_eq!(f.row_of(20), 1);
        assert_eq!(f.row_of(25), 1);
        assert_eq!(f.row_of(5), 0);
        assert_eq!(f.row_of(1000), 2);
    }

    #[test]
    fn kinds() {
        let mut f = FilteredLines::new();
        f.add_matches(&[1, 2]);
        f.toggle_marks([2, 3], 10);
        assert_eq!(f.kind(0), LineKind::default());
        assert_eq!(
            f.kind(1),
            LineKind {
                matched: true,
                marked: false,
                context: false
            }
        );
        assert_eq!(
            f.kind(2),
            LineKind {
                matched: true,
                marked: true,
                context: false
            }
        );
        assert_eq!(
            f.kind(3),
            LineKind {
                matched: false,
                marked: true,
                context: false
            }
        );
    }

    #[test]
    fn toggle_marks_like_klogg() {
        let mut f = FilteredLines::new();
        f.add_matches(&[4]);
        // Some unmarked: mark them all.
        f.toggle_marks([3, 4], 10);
        f.toggle_marks([4, 5], 10);
        assert_eq!(f.marks().iter().collect::<Vec<_>>(), [3, 4, 5]);
        // All marked: unmark them all. A matched line stays visible.
        f.toggle_marks([3, 4], 10);
        assert_eq!(f.marks().iter().collect::<Vec<_>>(), [5]);
        assert_eq!(rows(&f), [4, 5]);
        // Out of range lines are ignored.
        f.toggle_marks([10, 11], 10);
        assert_eq!(f.marks().len(), 1);
    }

    #[test]
    fn clear_matches_keeps_marks() {
        let mut f = FilteredLines::new();
        f.add_matches(&[1, 2]);
        f.toggle_marks([7], 10);
        f.set_visibility(Visibility::Marks);
        f.clear_matches();
        assert!(f.matches().is_empty());
        assert_eq!(f.visibility(), Visibility::MarksAndMatches);
        assert_eq!(rows(&f), [7]);
        f.add_matches(&[3]);
        assert_eq!(rows(&f), [3, 7]);
        f.clear_marks();
        assert_eq!(rows(&f), [3]);
    }

    #[test]
    fn mark_navigation() {
        let mut f = FilteredLines::new();
        f.toggle_marks([3, 8], 10);
        assert_eq!(f.next_mark(0), Some(3));
        assert_eq!(f.next_mark(3), Some(8));
        assert_eq!(f.next_mark(8), None);
        assert_eq!(f.prev_mark(8), Some(3));
        assert_eq!(f.prev_mark(3), None);
    }

    #[test]
    fn set_marks_from_another_tab() {
        let mut other = FilteredLines::new();
        other.toggle_marks([2, 9], 10);
        let mut f = FilteredLines::new();
        f.add_matches(&[1, 2]);
        f.toggle_marks([5], 10);
        let generation = f.generation();
        f.set_marks(other.marks());
        assert!(f.generation() > generation);
        assert_eq!(rows(&f), [1, 2, 9]);
        assert_eq!(
            f.kind(2),
            LineKind {
                matched: true,
                marked: true,
                context: false
            }
        );
        // The same marks again change nothing.
        let generation = f.generation();
        f.set_marks(other.marks());
        assert_eq!(f.generation(), generation);
    }

    #[test]
    fn context_lines_around_matches() {
        let mut f = FilteredLines::new();
        f.set_context(1, 2, 20);
        f.add_matches(&[0, 5, 7, 19]);
        // Clamped at 0 and at the last line; overlapping contexts merge.
        assert_eq!(rows(&f), [0, 1, 2, 4, 5, 6, 7, 8, 9, 18, 19]);
        assert_eq!(f.row_count(), 11);
        assert_eq!(f.line_at(3), Some(4));
        assert_eq!(f.row_of(6), 5);
        let k = f.kind(6);
        assert!(k.context && !k.matched);
        assert!(!f.kind(5).context && f.kind(5).matched);
        assert!(!f.kind(12).context);
        // Matches alone: the same rows; marks alone: no context.
        f.set_visibility(Visibility::Matches);
        assert_eq!(f.row_count(), 11);
        f.toggle_marks([12], 20);
        assert_eq!(f.row_count(), 11);
        f.set_visibility(Visibility::MarksAndMatches);
        assert_eq!(f.row_count(), 12);
        f.set_visibility(Visibility::Marks);
        assert_eq!(rows(&f), [12]);
        f.set_visibility(Visibility::MarksAndMatches);
        // Unmarking a context line keeps it as context.
        f.toggle_marks([6], 20);
        f.toggle_marks([6], 20);
        assert!(f.rows().contains(6));
        f.toggle_marks([12], 20);
        assert!(!f.rows().contains(12));
    }

    #[test]
    fn context_changes_and_growth() {
        let mut f = FilteredLines::new();
        f.add_matches(&[3, 9]);
        f.set_context(0, 0, 10);
        assert_eq!(rows(&f), [3, 9]);
        f.set_context(2, 0, 10);
        assert_eq!(rows(&f), [1, 2, 3, 7, 8, 9]);
        f.set_context(0, 3, 10);
        assert_eq!(rows(&f), [3, 4, 5, 6, 9]);
        // The file grows: the context after the last match follows.
        f.set_line_count(12);
        assert_eq!(rows(&f), [3, 4, 5, 6, 9, 10, 11]);
        f.set_line_count(20);
        f.add_matches(&[15]);
        assert_eq!(rows(&f), [3, 4, 5, 6, 9, 10, 11, 12, 15, 16, 17, 18]);
        // A new search starts empty; off shows the matches alone.
        f.clear_matches();
        assert_eq!(f.row_count(), 0);
        f.add_matches(&[1]);
        f.set_context(0, 0, 20);
        assert_eq!(rows(&f), [1]);
        assert!(!f.kind(2).context);
    }

    /// #194: context lines are the shown ones, as in the main view.
    /// Context with hidden lines against a model (`before` shown lines
    /// before each match, `after` after), built at once, as a followed file
    /// grows (the real order: line count, hidden set, then matches), and
    /// with hidden runs longer than the steps walked one by one (#196).
    #[test]
    fn hidden_context_matches_a_model() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rand = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        let model = |count: usize, hidden: &[bool], matches: &[usize], b: usize, a: usize| {
            let shown: Vec<usize> = (0..count).filter(|&l| !hidden[l]).collect();
            let mut out = std::collections::BTreeSet::new();
            for &m in matches {
                out.insert(m);
                out.extend(shown.iter().rev().filter(|&&l| l < m).take(b));
                out.extend(shown.iter().filter(|&&l| l > m).take(a));
            }
            out.into_iter().collect::<Vec<_>>()
        };
        let set = |hidden: &[bool], count: usize| {
            let lines: LineSet = (0..count).filter(|&l| hidden[l]).collect();
            Some(Arc::new(HiddenLines::new(lines, count)))
        };
        for case in 0..400 {
            let count = 1 + rand(300);
            // Runs: sometimes long, to go past the stepped lines.
            let run = if case % 3 == 0 { 80 } else { 4 };
            let mut hidden = vec![false; count];
            let mut l = 0;
            while l < count {
                let len = 1 + rand(run);
                let on = rand(3) != 0;
                for h in hidden.iter_mut().skip(l).take(len) {
                    *h = on;
                }
                l += len;
            }
            let matches: Vec<usize> = (0..count).filter(|&l| !hidden[l] && rand(8) == 0).collect();
            let (b, a) = (rand(5), rand(5));
            // At once.
            let mut f = FilteredLines::new();
            f.set_context(b, a, count);
            f.set_hidden(set(&hidden, count));
            f.add_matches(&matches);
            let want = model(count, &hidden, &matches, b, a);
            assert_eq!(rows(&f), want, "case {case}: at once");
            // Growing in steps, the new lines shown first, then checked.
            let mut g = FilteredLines::new();
            g.set_context(b, a, 0);
            let mut at = 0;
            while at < count {
                let next = (at + 1 + rand(60)).min(count);
                g.set_line_count(next);
                let unchecked: Vec<bool> = (0..next).map(|l| l < at && hidden[l]).collect();
                g.set_hidden_from(set(&unchecked, next), at);
                g.set_hidden_from(set(&hidden[..next], next), at);
                let new: Vec<usize> = matches
                    .iter()
                    .copied()
                    .filter(|&m| m >= at && m < next)
                    .collect();
                g.add_matches(&new);
                let seen: Vec<usize> = matches.iter().copied().filter(|&m| m < next).collect();
                assert_eq!(
                    rows(&g),
                    model(next, &hidden[..next], &seen, b, a),
                    "case {case}: grown to {next}"
                );
                at = next;
            }
        }
    }

    #[test]
    fn context_leaves_out_hidden_lines() {
        let hidden = |lines: &[usize], count| {
            Some(Arc::new(HiddenLines::new(
                lines.iter().copied().collect(),
                count,
            )))
        };
        let mut f = FilteredLines::new();
        f.add_matches(&[5]);
        f.set_context(2, 2, 20);
        assert_eq!(rows(&f), [3, 4, 5, 6, 7]);
        // 4 and 6 hidden: two shown lines on each side.
        f.set_hidden(hidden(&[4, 6], 20));
        assert_eq!(rows(&f), [2, 3, 5, 7, 8]);
        assert_eq!(f.shown_with_matches(), 5);
        // A match on a hidden line (Search hidden lines, then hidden).
        f.add_matches(&[12]);
        f.set_hidden(hidden(&[4, 6, 11, 12, 13], 20));
        assert_eq!(rows(&f), [2, 3, 5, 7, 8, 9, 10, 12, 14, 15]);
        // Clamped at the start and the end.
        f.clear_matches();
        f.add_matches(&[1, 18]);
        f.set_hidden(hidden(&[0, 19], 20));
        assert_eq!(rows(&f), [1, 2, 3, 16, 17, 18]);
        // Growth: the context after the last match reaches the new lines.
        f.set_line_count(22);
        f.set_hidden(hidden(&[0, 19, 20], 22));
        assert_eq!(rows(&f), [1, 2, 3, 16, 17, 18, 21]);
        // Nothing hidden: every line counts again.
        f.set_hidden(None);
        assert_eq!(rows(&f), [0, 1, 2, 3, 16, 17, 18, 19, 20]);
    }

    #[test]
    fn whole_records() {
        let mut f = FilteredLines::new();
        f.add_matches(&[2, 9]);
        // Off: records are ignored.
        f.add_records(std::slice::from_ref(&(1..5)));
        assert_eq!(rows(&f), [2, 9]);
        f.set_whole_records(true);
        f.add_records(&[1..5, 9..10]);
        assert_eq!(rows(&f), [1, 2, 3, 4, 9]);
        assert!(f.kind(1).context && f.kind(4).context);
        assert!(f.kind(2).matched && !f.kind(2).context);
        assert_eq!(f.shown_with_matches(), 5);
        // With marks, and with context lines too.
        f.toggle_marks([12], 20);
        assert_eq!(rows(&f), [1, 2, 3, 4, 9, 12]);
        f.set_context(0, 1, 20);
        assert_eq!(rows(&f), [1, 2, 3, 4, 9, 10, 12]);
        f.set_visibility(Visibility::Matches);
        assert_eq!(rows(&f), [1, 2, 3, 4, 9, 10]);
        // A new search drops the records; off drops them too.
        f.set_visibility(Visibility::MarksAndMatches);
        f.clear_matches();
        f.set_context(0, 0, 20);
        assert_eq!(rows(&f), [12]);
        f.add_matches(&[2]);
        f.add_records(std::slice::from_ref(&(1..4)));
        f.set_whole_records(false);
        assert_eq!(rows(&f), [2, 12]);
        assert_eq!(f.shown_with_matches(), 1);
    }
}

/// How long context with hidden lines takes on big files (#196). Run it in
/// a release build:
/// `cargo test --release -p kloggr-core --lib hidden_context_time -- --ignored --nocapture`
#[cfg(test)]
mod timing {
    use super::*;

    #[test]
    #[ignore = "timing: run in a release build"]
    fn hidden_context_time() {
        for lines in [1_000_000usize, 10_000_000] {
            // 99% hidden: one shown line in 100; a match every 10 shown.
            let mut hidden = Vec::with_capacity(lines);
            let mut matches = Vec::new();
            for l in 0..lines {
                if l % 100 != 0 {
                    hidden.push(l);
                } else if (l / 100) % 10 == 0 {
                    matches.push(l);
                }
            }
            let mut set = LineSet::new();
            set.append_sorted(&hidden);
            let h = Arc::new(HiddenLines::new(set, lines));
            let mut f = FilteredLines::new();
            f.set_context(3, 3, lines);
            f.add_matches(&matches);
            let t = std::time::Instant::now();
            f.set_hidden(Some(h.clone()));
            let full = t.elapsed();
            // A follow tick: 100 new lines, then the hidden set grows.
            let t = std::time::Instant::now();
            f.set_line_count(lines + 100);
            let mut grown = (*h).clone();
            grown.set_line_count(lines + 100);
            let new: Vec<usize> = (lines..lines + 100).filter(|l| l % 100 != 0).collect();
            let h2 = Arc::new(grown.clone());
            f.set_hidden_from(Some(h2), lines);
            grown.add(&new);
            f.set_hidden_from(Some(Arc::new(grown)), lines);
            let tick = t.elapsed();
            eprintln!(
                "{lines} lines, {} matches: rebuild {full:?}, follow tick {tick:?}",
                matches.len()
            );
            if !cfg!(debug_assertions) && lines == 10_000_000 {
                // Measured 45 ms and 2 ms (0.73 s for both before).
                assert!(full.as_millis() < 200, "{full:?}");
                assert!(tick.as_millis() < 50, "{tick:?}");
            }
        }
    }
}
