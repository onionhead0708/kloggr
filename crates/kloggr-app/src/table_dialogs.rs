//! Table mode's dialogs (#53): Table Columns (the current tab's column
//! order, shown columns and widths) and Table Formats (the formats).

use gpui::{App, Entity, Window};

use crate::crawler::Crawler;

/// Tools > Table Columns….
pub fn open_columns(_crawler: Entity<Crawler>, _window: &mut Window, _cx: &mut App) {}

/// Tools > Table Formats…, on format `id` if given.
pub fn open_formats(
    _id: Option<String>,
    _crawler: Option<Entity<Crawler>>,
    _window: &mut Window,
    _cx: &mut App,
) {
}
