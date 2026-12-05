//! Small custom widgets: tree guide lines and a cursor tracker.

pub mod guides;
pub mod tracker;

pub use guides::Guides;
pub use tracker::Tracker;

/// Which way a tab sticks out from behind the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    /// From behind the main menu card's right edge.
    Right,
    /// Hanging down from under an edge (sidebar bottom, project bar).
    Down,
}
