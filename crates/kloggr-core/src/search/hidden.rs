//! Hidden lines (#10): the main view leaves out the lines matching a hide
//! pattern. Not in klogg (klogg issues #22, #73, #472, #538, #717).
//!
//! The rows of the main view are the file's lines minus the hidden ones.
//! Only the hidden set is kept; rows and lines are converted with rank
//! arithmetic, so no set of the shown lines is ever built.

use super::LineSet;

/// Lines stepped one by one before a run is jumped over with ranks.
const STEPS: usize = 256;

/// The hidden lines of a file of `line_count` lines, and the rows they
/// leave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HiddenLines {
    hidden: LineSet,
    line_count: usize,
}

impl HiddenLines {
    /// `hidden` lines at or past `line_count` are ignored.
    pub fn new(hidden: LineSet, line_count: usize) -> Self {
        Self { hidden, line_count }
    }

    pub fn line_count(&self) -> usize {
        self.line_count
    }

    pub fn set_line_count(&mut self, line_count: usize) {
        self.line_count = line_count;
    }

    pub fn lines(&self) -> &LineSet {
        &self.hidden
    }

    /// Adds hidden lines, in any order (new lines of a growing file).
    pub fn add(&mut self, lines: &[usize]) {
        self.hidden.extend(lines.iter().copied());
    }

    /// Shows `line` although it matches (a match on it was opened).
    pub fn unhide(&mut self, line: usize) {
        self.hidden.remove(line);
    }

    /// The hidden lines below the line count.
    pub fn hidden_count(&self) -> usize {
        self.hidden.rank(self.line_count)
    }

    pub fn is_hidden(&self, line: usize) -> bool {
        self.hidden.contains(line)
    }

    /// The rows: the lines that are shown.
    pub fn row_count(&self) -> usize {
        self.line_count - self.hidden_count()
    }

    /// Shown lines before `line`.
    pub fn shown_before(&self, line: usize) -> usize {
        line - self.hidden.rank(line)
    }

    /// The line shown in `row`.
    pub fn line_at(&self, row: usize) -> Option<usize> {
        if row >= self.row_count() {
            return None;
        }
        // The smallest line with `row + 1` shown lines up to it: between
        // `row` and `row` plus every hidden line.
        let (mut lo, mut hi) = (row, (row + self.hidden.len()).min(self.line_count - 1));
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.shown_before(mid + 1) > row {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        Some(lo)
    }

    /// The first shown line from `from` on, below the line count.
    ///
    /// Steps over hidden lines with an iterator, and jumps over long runs:
    /// a handful of cheap steps for context lines (#196), where a rank per
    /// row grows with the file.
    pub fn next_shown(&self, from: usize) -> Option<usize> {
        let mut c = from;
        loop {
            let mut it = self.hidden.iter_from(c);
            for _ in 0..STEPS {
                if c >= self.line_count {
                    return None;
                }
                match it.next() {
                    Some(h) if h == c => c += 1,
                    _ => return Some(c),
                }
            }
            c = self.run_end(c);
        }
    }

    /// The last shown line before `before`.
    pub fn prev_shown(&self, before: usize) -> Option<usize> {
        let mut c = before.min(self.line_count);
        loop {
            let mut it = self.hidden.iter_back_before(c);
            for _ in 0..STEPS {
                let last = c.checked_sub(1)?;
                match it.next() {
                    Some(h) if h == last => c = last,
                    _ => return Some(last),
                }
            }
            if let Some(last) = c.checked_sub(1)
                && self.hidden.contains(last)
            {
                c = self.run_start(last);
            }
        }
    }

    /// The first line from `line` on that isn't hidden.
    fn run_end(&self, line: usize) -> usize {
        if !self.hidden.contains(line) {
            return line;
        }
        let base = self.hidden.rank(line);
        // All of `line..=e` hidden: rank(e + 1) - base == e + 1 - line.
        let (mut lo, mut hi) = (line, line + (self.hidden.len() - base));
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.hidden.rank(mid + 1) - base < mid + 1 - line {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    }

    /// The row showing `line`, or the next shown line's if it is hidden
    /// (the last row past the end).
    pub fn row_of(&self, line: usize) -> usize {
        let line = line.min(self.line_count);
        self.shown_before(line)
            .min(self.row_count().saturating_sub(1))
    }

    /// The hidden lines just before `line`: those after the shown line
    /// before it (all of them from the start for the first shown line).
    pub fn hidden_before(&self, line: usize) -> usize {
        let mut n = 0;
        let mut l = line;
        // Runs of hidden lines: jump with ranks, not line by line.
        while l > 0 && self.hidden.contains(l - 1) {
            let run_start = self.run_start(l - 1);
            n += l - run_start;
            l = run_start;
        }
        n
    }

    /// The first line of the run of hidden lines holding `line`.
    fn run_start(&self, line: usize) -> usize {
        // In a run, line - rank(line) is constant: find where it changes.
        let key = self.shown_before(line);
        let (mut lo, mut hi) = (line.saturating_sub(self.hidden.rank(line)), line);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.hidden.contains(mid) && self.shown_before(mid) == key {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(lines: &[usize]) -> LineSet {
        let mut s = LineSet::new();
        s.extend(lines.iter().copied());
        s
    }

    /// Every row and line, checked against a plain list of shown lines.
    fn check(h: &HiddenLines) {
        let shown: Vec<usize> = (0..h.line_count()).filter(|&l| !h.is_hidden(l)).collect();
        assert_eq!(h.row_count(), shown.len());
        for (row, &line) in shown.iter().enumerate() {
            assert_eq!(h.line_at(row), Some(line), "row {row}");
            assert_eq!(h.row_of(line), row, "line {line}");
            let before = shown
                .get(row.wrapping_sub(1))
                .map_or(line, |&p| line - p - 1);
            assert_eq!(h.hidden_before(line), before, "before {line}");
        }
        assert_eq!(h.line_at(shown.len()), None);
        for line in 0..h.line_count() {
            if h.is_hidden(line) {
                let next = shown.iter().position(|&s| s > line);
                assert_eq!(
                    h.row_of(line),
                    next.unwrap_or(shown.len().saturating_sub(1))
                );
            }
        }
    }

    #[test]
    fn rows_and_lines() {
        // Nothing hidden.
        check(&HiddenLines::new(LineSet::new(), 10));
        // Runs, the first and last lines, single lines.
        check(&HiddenLines::new(set(&[0, 1, 4, 6, 7, 8, 11]), 12));
        // A whole range in the middle.
        let mut range = LineSet::new();
        range.insert_range(100..=899);
        check(&HiddenLines::new(range, 1000));
        // Everything hidden: no rows.
        let all = HiddenLines::new(set(&[0, 1, 2]), 3);
        assert_eq!(all.row_count(), 0);
        assert_eq!(all.line_at(0), None);
        assert_eq!(all.row_of(1), 0);
    }

    #[test]
    fn growth_and_unhide() {
        let mut h = HiddenLines::new(set(&[1, 2]), 4);
        check(&h);
        // The file grows; then its new lines are checked.
        h.set_line_count(8);
        check(&h);
        h.add(&[6, 5]);
        check(&h);
        assert_eq!(h.hidden_count(), 4);
        // Lines past the count don't count.
        h.set_line_count(6);
        assert_eq!(h.hidden_count(), 3);
        check(&h);
        h.set_line_count(8);
        h.unhide(5);
        assert!(!h.is_hidden(5));
        check(&h);
    }
}
