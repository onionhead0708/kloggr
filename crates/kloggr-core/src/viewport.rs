//! Scroll state of a log view, independent of pixels.
//!
//! Vertical position is a fractional line number rather than a pixel offset:
//! with tens of millions of lines a pixel offset would exceed what `f32`
//! layout can represent exactly. Horizontal position is a whole display
//! column, since text is drawn in a fixed-width grid (as in klogg).
//!
//! With frozen columns (klogg: `frozenColumn_`), the first columns of every
//! line stay on screen and only the rest scrolls: screen column `c` shows
//! file column `c` below [`Viewport::frozen`], and `c + left` from there on.

use std::ops::Range;

/// Columns that always stay scrollable when columns are frozen (klogg:
/// `MinScrollableColumns`).
pub const MIN_SCROLLABLE_COLUMNS: usize = 5;

/// Visible area and scroll position, in lines and columns.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Viewport {
    /// First visible line; the fraction is how much of it is scrolled out.
    top: f64,
    /// First visible display column.
    left: usize,
    /// Visible lines (fractional: a partially visible last row counts).
    rows: f64,
    /// Visible columns.
    cols: usize,
    line_count: usize,
    /// Widest line seen, in columns: bounds horizontal scrolling.
    max_cols: usize,
    /// Frozen columns asked for; [`frozen`](Self::frozen) is what fits.
    freeze: usize,
    /// A row of a wrapped line: nothing past the right edge.
    wrapped: bool,
}

impl Viewport {
    pub fn top(&self) -> f64 {
        self.top
    }

    pub fn first_line(&self) -> usize {
        self.top as usize
    }

    /// Lines with at least one visible pixel.
    pub fn visible_lines(&self) -> std::ops::Range<usize> {
        let first = self.first_line();
        let last = (self.top + self.rows).ceil() as usize;
        first..last.min(self.line_count)
    }

    pub fn left(&self) -> usize {
        self.left
    }

    pub fn rows(&self) -> f64 {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn line_count(&self) -> usize {
        self.line_count
    }

    pub fn max_cols(&self) -> usize {
        self.max_cols
    }

    /// Freezes the first `cols` columns (0: none).
    pub fn set_freeze(&mut self, cols: usize) {
        self.freeze = cols;
    }

    /// Frozen columns on screen: as asked, but leaving
    /// [`MIN_SCROLLABLE_COLUMNS`] to scroll (klogg: `getNbFrozenCols`).
    pub fn frozen(&self) -> usize {
        self.freeze
            .min(self.cols.saturating_sub(MIN_SCROLLABLE_COLUMNS))
    }

    /// Columns scrolled by a page left or right.
    pub fn scroll_page_cols(&self) -> usize {
        (self.cols - self.frozen()).max(1)
    }

    /// The file column shown at screen column `screen`.
    pub fn file_col(&self, screen: usize) -> usize {
        if screen < self.frozen() {
            screen
        } else {
            screen + self.left
        }
    }

    /// End (exclusive) of the file columns drawn: one more than fit, for a
    /// partly visible last column.
    pub fn window_end(&self) -> usize {
        // A wrapped row's next column is the first of the next row.
        self.left + self.cols + usize::from(!self.wrapped)
    }

    /// The visible parts of file columns `cols`, as screen column ranges:
    /// up to two, the frozen part and the scrolled part.
    pub fn screen_ranges(&self, cols: Range<usize>) -> Vec<(usize, usize)> {
        let frozen = self.frozen();
        let mut out = Vec::with_capacity(2);
        let (start, end) = (cols.start, cols.end.min(frozen));
        if start < end {
            out.push((start, end));
        }
        let (start, end) = (
            cols.start.max(frozen + self.left),
            cols.end.min(self.window_end()),
        );
        if start < end {
            out.push((start - self.left, end - self.left));
        }
        out
    }

    /// Updates the size of the content and of the visible area.
    pub fn set_size(&mut self, line_count: usize, rows: f64, cols: usize) {
        self.line_count = line_count;
        self.rows = rows.max(0.0);
        self.cols = cols;
        self.clamp();
    }

    /// Updates the number of lines only, before the next layout (rows
    /// added since the last one can then be revealed).
    pub fn set_line_count(&mut self, line_count: usize) {
        self.line_count = line_count;
        self.clamp();
    }

    /// Raises the horizontal scroll limit to `cols` (the widest line known).
    pub fn grow_max_cols(&mut self, cols: usize) {
        self.max_cols = self.max_cols.max(cols);
    }

    /// Forgets the widest line (the lines are drawn differently): it is
    /// measured again as rows are drawn.
    pub fn reset_max_cols(&mut self) {
        self.max_cols = 0;
    }

    /// Like [`reset_max_cols`](Self::reset_max_cols) when the lines' widths
    /// changed but the view should stay where it is (a table's columns
    /// resized or moved): the width starts at what is shown, and the rows
    /// drawn next grow it.
    pub fn reset_max_cols_keeping_left(&mut self) {
        self.max_cols = self.left + self.cols;
    }

    /// Largest valid `top`: the last line is at the bottom of the view.
    pub fn max_top(&self) -> f64 {
        (self.line_count as f64 - self.rows.floor()).max(0.0)
    }

    pub fn max_left(&self) -> usize {
        self.max_cols.saturating_sub(self.cols)
    }

    pub fn set_top(&mut self, top: f64) {
        self.top = top;
        self.clamp();
    }

    pub fn set_left(&mut self, left: usize) {
        self.left = left;
        self.clamp();
    }

    pub fn scroll_lines(&mut self, delta: f64) {
        self.set_top(self.top + delta);
    }

    pub fn scroll_cols(&mut self, delta: isize) {
        self.set_left(self.left.saturating_add_signed(delta));
    }

    /// One page: the number of fully visible lines, at least 1.
    pub fn page(&self) -> f64 {
        self.rows.floor().max(1.0)
    }

    /// Brings `line` into view, centering it if it is off screen (klogg:
    /// `displayLine` / `jumpToLine`).
    pub fn reveal_line(&mut self, line: usize) {
        let first = self.top.ceil() as usize;
        let last_full = (self.top + self.rows).floor() as usize;
        if line < first || line >= last_full {
            self.set_top(line as f64 - (self.rows / 2.0).floor());
        }
    }

    /// Scrolls horizontally so that column `col` is visible (klogg shows the
    /// end of a selected portion this way).
    pub fn reveal_col(&mut self, col: usize) {
        let frozen = self.frozen();
        if col < frozen {
            // Always visible.
        } else if col < frozen + self.left {
            self.set_left(col - frozen);
        } else if col >= self.left + self.cols {
            self.grow_max_cols(col + 1);
            self.set_left(col + 1 - self.cols);
        }
    }

    /// With text wrap (klogg: `useTextWrap_`): the `sub`-th screen row of a
    /// wrapped line, as a viewport scrolled to its first column. Frozen
    /// columns don't apply.
    pub fn wrapped(&self, sub: usize) -> Self {
        Self {
            left: sub * self.cols,
            freeze: 0,
            max_cols: usize::MAX,
            wrapped: true,
            ..*self
        }
    }

    /// Screen rows a line of `width` columns takes when wrapped.
    pub fn wrapped_rows(&self, width: usize) -> usize {
        width.div_ceil(self.cols.max(1)).max(1)
    }

    fn clamp(&mut self) {
        self.top = self.top.clamp(0.0, self.max_top());
        self.left = self.left.min(self.max_left());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_keeping_left() {
        let mut v = Viewport::default();
        v.set_size(10, 5.0, 80);
        v.grow_max_cols(500);
        v.set_left(100);
        v.reset_max_cols_keeping_left();
        v.set_size(10, 5.0, 80);
        assert_eq!(v.left(), 100);
        v.reset_max_cols();
        v.set_size(10, 5.0, 80);
        assert_eq!(v.left(), 0);
    }

    fn vp(lines: usize, rows: f64) -> Viewport {
        let mut v = Viewport::default();
        v.set_size(lines, rows, 80);
        v
    }

    #[test]
    fn scrolling_is_clamped() {
        let mut v = vp(100, 10.5);
        v.scroll_lines(-5.0);
        assert_eq!(v.top(), 0.0);
        v.scroll_lines(1000.0);
        assert_eq!(v.top(), 90.0);
        assert_eq!(v.visible_lines(), 90..100);
        v.scroll_lines(-0.25);
        assert_eq!(v.visible_lines(), 89..100);
        // Fewer lines than rows: no scrolling.
        let mut v = vp(3, 10.0);
        v.scroll_lines(5.0);
        assert_eq!((v.top(), v.visible_lines()), (0.0, 0..3));
    }

    #[test]
    fn shrinking_content_clamps_position() {
        let mut v = vp(1000, 10.0);
        v.set_top(900.0);
        v.set_size(50, 10.0, 80);
        assert_eq!(v.top(), 40.0);
    }

    #[test]
    fn horizontal_scroll_bounded_by_widest_line() {
        let mut v = vp(10, 5.0);
        v.scroll_cols(10);
        assert_eq!(v.left(), 0);
        v.grow_max_cols(100);
        v.scroll_cols(500);
        assert_eq!(v.left(), 20);
        v.scroll_cols(-7);
        assert_eq!(v.left(), 13);
        v.reveal_col(5);
        assert_eq!(v.left(), 5);
        v.reveal_col(200);
        assert_eq!(v.left(), 121);
    }

    #[test]
    fn reveal_centers_off_screen_lines() {
        let mut v = vp(1000, 20.0);
        v.reveal_line(10);
        assert_eq!(v.top(), 0.0);
        v.reveal_line(20);
        assert_eq!(v.top(), 10.0);
        v.reveal_line(15);
        assert_eq!(v.top(), 10.0);
        v.reveal_line(999);
        assert_eq!(v.top(), 980.0);
    }

    #[test]
    fn frozen_columns() {
        let mut v = vp(10, 5.0);
        v.grow_max_cols(1000);
        assert_eq!(v.frozen(), 0);
        assert_eq!(v.screen_ranges(3..8), [(3, 8)]);
        v.set_freeze(20);
        v.set_left(100);
        assert_eq!(v.frozen(), 20);
        assert_eq!(v.scroll_page_cols(), 60);
        // Screen columns 0..20 show file columns 0..20, then 120.. on.
        assert_eq!(v.file_col(19), 19);
        assert_eq!(v.file_col(20), 120);
        assert_eq!(v.screen_ranges(10..30), [(10, 20)]);
        assert_eq!(v.screen_ranges(110..125), [(20, 25)]);
        assert_eq!(v.screen_ranges(15..125), [(15, 20), (20, 25)]);
        assert_eq!(v.screen_ranges(500..510), []);
        assert_eq!(v.screen_ranges(178..200), [(78, 81)]);
        // Revealing a column hidden behind the frozen part scrolls left.
        v.reveal_col(110);
        assert_eq!(v.left(), 90);
        v.reveal_col(5);
        assert_eq!(v.left(), 90);
        v.reveal_col(300);
        assert_eq!(v.left(), 300 + 1 - 80);
        // At least 5 columns stay scrollable.
        v.set_freeze(500);
        assert_eq!(v.frozen(), 75);
        v.set_size(10, 5.0, 3);
        assert_eq!(v.frozen(), 0);
    }

    #[test]
    fn wrapping() {
        let mut vp = Viewport::default();
        vp.set_size(10, 5.0, 8);
        vp.set_freeze(3);
        vp.grow_max_cols(100);
        vp.set_left(4);
        let second = vp.wrapped(1);
        assert_eq!(
            (second.left(), second.frozen(), second.file_col(0)),
            (8, 0, 8)
        );
        // The column past the edge is the next row's first: not drawn.
        assert_eq!(second.screen_ranges(6..20), [(0, 8)]);
        assert_eq!(vp.wrapped_rows(0), 1);
        assert_eq!(vp.wrapped_rows(8), 1);
        assert_eq!(vp.wrapped_rows(9), 2);
    }
}
