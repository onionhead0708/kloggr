//! The part of a file shown (#57 File > Open Last, #61 Clear Before):
//! a tab can show only the end of a file, or the lines from one on. Line
//! numbers count from 1 at the start of the part. The views draw a header
//! saying what is left out, with a Show whole file link.
//!
//! Marks and line colours move with the lines: on Clear Before those above
//! the cut are kept aside by byte offset, and Show Whole File puts them
//! back, with the others, by byte offset in the whole file.

use std::sync::Arc;

use gpui::{Context, actions};
use kloggr_core::LogFile;
use kloggr_core::file::Start;
use kloggr_core::highlight::ColorLines;
use kloggr_core::settings::SavedPart;

use crate::crawler::{Crawler, CrawlerEvent};
use crate::shortcuts::Shortcut;
use crate::{msg, tr};

actions!(
    part,
    [
        /// Edit > Clear All Lines So Far (#61).
        ClearAllLines,
        /// View > Show Whole File, the undo of Open Last and Clear Before.
        ShowWholeFile
    ]
);

/// No default keys (owner's decision, 2026-12-29).
pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        Shortcut::new(
            "mainwindow.clear_all_lines",
            msg!("Clear all lines so far"),
            None,
            &[],
            ClearAllLines,
        ),
        Shortcut::new(
            "mainwindow.show_whole_file",
            msg!("Show whole file"),
            None,
            &[],
            ShowWholeFile,
        ),
    ]
}

/// Marks and line colours, by byte offset of their line's start.
#[derive(Debug, Default, Clone)]
struct ByOffset {
    marks: Vec<u64>,
    colors: Vec<(u64, u8)>,
}

/// A crawler's state about the part of its file shown.
#[derive(Debug, Default)]
pub(crate) struct PartState {
    /// Marks and line colours above a Clear Before, back with Show Whole
    /// File.
    aside: ByOffset,
    /// Lines before the part, when known (Clear Before on the whole file),
    /// for "from line N".
    pub(crate) hidden_lines: Option<usize>,
    /// The start of the next reindex, instead of the snapshot's own.
    pub(crate) next_start: Option<Start>,
    /// State to place by offset in the next snapshot (Show Whole File).
    remap: Option<ByOffset>,
    /// Marks and line colours for the next snapshot, by line (Clear Before).
    carry: Option<(Vec<usize>, ColorLines)>,
    /// Search limits and separators for the next snapshot (Clear Before).
    pub(crate) carry_limits: Option<std::ops::Range<usize>>,
    pub(crate) carry_separators: Option<Arc<[usize]>>,
    /// From the session, until the file is indexed.
    pub(crate) pending: Option<SavedPart>,
    /// A part kept in the session no longer matched the file, which is
    /// shown whole (said in the status line until the next change).
    pub(crate) dropped: bool,
}

impl PartState {
    /// The marks and line colours for `log`, if they were set aside for it
    /// (Clear Before, Show Whole File); `None`: keep the usual rule.
    pub(crate) fn take_for(&mut self, log: &LogFile) -> Option<(Vec<usize>, ColorLines)> {
        if let Some(carry) = self.carry.take() {
            return Some(carry);
        }
        let remap = self.remap.take()?;
        let index = log.index();
        let marks = remap
            .marks
            .iter()
            .filter_map(|&o| index.line_at_offset(o))
            .collect();
        let colors = ColorLines::from_pairs(
            remap
                .colors
                .iter()
                .filter_map(|&(o, c)| Some((index.line_at_offset(o)? as u64, c))),
        );
        Some((marks, colors))
    }

    /// A reindex failed or was stopped: the snapshot shown stays.
    pub(crate) fn take_for_cancelled(&mut self) {
        // What was set aside stays aside; the rest is still on the
        // snapshot's lines.
        self.remap = None;
        self.carry = None;
        self.carry_limits = None;
        self.carry_separators = None;
    }

    /// After a new snapshot: forgets what only applied to a part when the
    /// whole file is shown again (also after a rotation dropped the cut).
    pub(crate) fn snapshot_changed(&mut self, log: &LogFile) {
        if log.start() == Start::Whole {
            self.aside = ByOffset::default();
            self.hidden_lines = None;
        }
    }

    /// The first snapshot of a file from the session: whether its part
    /// still applies.
    pub(crate) fn first_snapshot(&mut self, log: &LogFile) {
        if let Some(saved) = self.pending.take() {
            self.dropped = saved.last_bytes.is_none() && log.start() == Start::Whole;
            self.hidden_lines = if self.dropped {
                None
            } else {
                saved.hidden_lines.map(|h| h as usize)
            };
        }
    }
}

/// The start to open a file with, from the session.
pub(crate) fn start_of(saved: &SavedPart) -> Start {
    match saved.last_bytes {
        Some(n) => Start::LastBytes(n),
        None => Start::At {
            offset: saved.offset,
            check: saved.check,
        },
    }
}

/// "100 MB", for Open Last's sizes (MB of 2^20 bytes, as in the menu).
pub(crate) fn mb_label(bytes: u64) -> String {
    let mb = bytes as f64 / (1u64 << 20) as f64;
    if mb.fract() == 0.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

/// `n` with thousands separators: 2,481.
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Crawler {
    /// Clear Before (#61): shows the file from line `line` on, which
    /// becomes line 1. Nothing is read again. The marks and line colours
    /// below move with their lines; those above are set aside for Show
    /// Whole File. The current search runs again on the part.
    pub(crate) fn clear_before(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else { return };
        if self.reindex.is_some() {
            return;
        }
        let part = log.starting_at_line(line);
        let k = log.line_count() - part.line_count();
        if k == 0 {
            return;
        }
        let offset_of = |l: usize| log.index().line_span(l).map(|s| s.start as u64);
        let (mut marks, mut aside) = (Vec::new(), ByOffset::default());
        for m in self.filter.read(cx).marks().iter() {
            if m >= k {
                marks.push(m - k);
            } else {
                aside.marks.extend(offset_of(m));
            }
        }
        let mut colors = Vec::new();
        for (l, c) in self.color_lines.to_pairs() {
            let l = l as usize;
            if l >= k {
                colors.push(((l - k) as u64, c));
            } else if let Some(o) = offset_of(l) {
                aside.colors.push((o, c));
            }
        }
        self.part.aside.marks.extend(aside.marks);
        self.part.aside.colors.extend(aside.colors);
        self.part.hidden_lines = match log.start() {
            Start::Whole => Some(k),
            Start::At { .. } => self.part.hidden_lines.map(|h| h + k),
            Start::LastBytes(_) => None,
        };
        self.part.dropped = false;
        self.part.carry = Some((marks, ColorLines::from_pairs(colors)));
        // Limits and separators move with their lines; those above go.
        let limits = &self.search_limits;
        let shift = |l: usize| {
            if l == usize::MAX {
                l
            } else {
                l.saturating_sub(k)
            }
        };
        let (start, end) = (shift(limits.start), shift(limits.end));
        self.part.carry_limits = Some(if limits.end != usize::MAX && limits.end <= k {
            0..usize::MAX
        } else {
            start..end
        });
        self.part.carry_separators = Some(
            self.separators
                .iter()
                .filter(|&&s| s >= k)
                .map(|&s| s - k)
                .collect(),
        );
        self.apply_replaced(Arc::new(part), true, cx);
        cx.emit(CrawlerEvent::NewData);
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    /// Edit > Clear All Lines So Far (#61): the view starts after the last
    /// line; new lines show as they come.
    pub(crate) fn clear_all_lines(&mut self, cx: &mut Context<Self>) {
        if let Some(count) = self.log.as_ref().map(|l| l.line_count()) {
            self.clear_before(count, cx);
        }
    }

    /// Whether only part of the file is shown.
    pub(crate) fn is_part(&self) -> bool {
        self.log.as_ref().is_some_and(|l| l.start() != Start::Whole)
    }

    /// Show Whole File: indexes the whole file again, with progress; the
    /// marks and line colours, also those set aside, stay on their lines.
    pub(crate) fn show_whole_file(&mut self, cx: &mut Context<Self>) {
        self.open_part(Start::Whole, cx);
    }

    /// Shows `start`'s part of the file instead (Open Last of a file
    /// already open, Show Whole File), indexing it again.
    pub(crate) fn open_part(&mut self, start: Start, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else { return };
        let mut remap = self.part.aside.clone();
        let offset_of = |l: usize| log.index().line_span(l).map(|s| s.start as u64);
        remap
            .marks
            .extend(self.filter.read(cx).marks().iter().filter_map(offset_of));
        remap.colors.extend(
            self.color_lines
                .to_pairs()
                .into_iter()
                .filter_map(|(l, c)| Some((offset_of(l as usize)?, c))),
        );
        self.part.remap = Some(remap);
        self.part.dropped = false;
        self.part.next_start = Some(start);
        self.reload_file(cx);
    }

    /// The session's part, see [`PartState`].
    pub(crate) fn saved_part(&self) -> Option<SavedPart> {
        let Some(log) = &self.log else {
            return self.part.pending;
        };
        match log.start() {
            Start::Whole => None,
            // The offset tells whether the marks still fit after a restart.
            Start::LastBytes(n) => Some(SavedPart {
                last_bytes: Some(n),
                offset: log.index().origin(),
                ..SavedPart::default()
            }),
            Start::At { offset, check } => Some(SavedPart {
                last_bytes: None,
                offset,
                check,
                hidden_lines: self.part.hidden_lines.map(|h| h as u64),
            }),
        }
    }

    /// The tab's suffix: "last 100 MB", "from line 2,482", "part".
    pub(crate) fn part_label(&self) -> Option<String> {
        let log = self.log.as_ref()?;
        Some(match log.start() {
            Start::Whole => return None,
            Start::LastBytes(n) => tr!("last {size}", size = mb_label(n)).to_string(),
            Start::At { .. } => match self.part.hidden_lines {
                Some(h) => tr!("from line {line}", line = grouped(h + 1)).to_string(),
                None => tr!("part").to_string(),
            },
        })
    }

    /// Shows [`part_header`](Self::part_header) in the main view and in
    /// each results tab's view.
    pub(crate) fn show_part_header(&mut self, cx: &mut Context<Self>) {
        let header: Option<gpui::SharedString> = self.part_header().map(Into::into);
        let views = std::iter::once(self.main.clone())
            .chain(self.results.iter().map(|r| r.view.clone()))
            .chain(std::iter::once(self.filtered.clone()));
        for view in views {
            let header = header.clone();
            view.update(cx, |v, cx| v.set_part_header(header, cx));
        }
    }

    /// The header of the views: what is left out.
    pub(crate) fn part_header(&self) -> Option<String> {
        let log = self.log.as_ref()?;
        let skipped = || {
            tr!(
                "{size} skipped",
                size = crate::archives::human_size(log.skipped_bytes())
            )
            .to_string()
        };
        Some(match log.start() {
            Start::Whole => return None,
            Start::LastBytes(_) => skipped(),
            Start::At { .. } => match self.part.hidden_lines {
                // "Not shown", kept apart from the lines hidden by a
                // pattern (#10).
                Some(h) => tr!("{count} earlier lines not shown", count = grouped(h)).to_string(),
                None => skipped(),
            },
        })
    }

    /// For the status line: "last 100 MB of 9.8 GiB", "from line 2,482",
    /// or that the session's part no longer matched.
    pub(crate) fn part_status(&self) -> Option<String> {
        if self.part.dropped {
            return Some(
                tr!("the part shown before no longer matches the file, showing the whole file")
                    .to_string(),
            );
        }
        let log = self.log.as_ref()?;
        let total = crate::archives::human_size(log.byte_len() as u64);
        Some(match log.start() {
            Start::Whole => return None,
            Start::LastBytes(n) => tr!(
                "showing the last {size} of {total}",
                size = crate::archives::human_size(n),
                total = total
            )
            .to_string(),
            Start::At { .. } => match self.part.hidden_lines {
                Some(h) => tr!(
                    "showing from line {line} (earlier lines not shown)",
                    line = grouped(h + 1)
                )
                .to_string(),
                None => tr!(
                    "showing from {size} of {total}",
                    size = crate::archives::human_size(log.skipped_bytes()),
                    total = total
                )
                .to_string(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(mb_label(100 << 20), "100 MB");
        assert_eq!(mb_label(3 << 19), "1.5 MB");
        assert_eq!(grouped(2481), "2,481");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000_000), "1,000,000");
    }
}
