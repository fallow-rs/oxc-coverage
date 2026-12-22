//! Opt-in wall-time sections: the hot-function table on every index and
//! detail page that has sampled functions below it.
//!
//! The section lives in its own module, stylesheet and script. A report
//! without a matching sample never builds a [`WallTimeIndex`], so its pages
//! and assets hold no trace of this module.

mod index;
mod section;
mod store;

pub(super) use index::WallTimeIndex;
pub(super) use section::{render_file_section, render_folder_section};
pub use store::WallTimeStore;

/// Embedded stylesheet copied to `<output_dir>/wall-time.css`.
pub(super) const WALL_TIME_CSS: &str = include_str!("wall-time.css");

/// Embedded script copied to `<output_dir>/wall-time.js`. It sorts and
/// filters the wall-time tables under the same rules as `base.js`: DOM API
/// only, no HTML strings, no network.
pub(super) const WALL_TIME_JS: &str = include_str!("wall-time.js");

/// Files a report with wall-time data writes at its root.
pub(super) const ASSETS: [(&str, &str); 2] =
    [("wall-time.css", WALL_TIME_CSS), ("wall-time.js", WALL_TIME_JS)];

#[cfg(test)]
mod tests;
