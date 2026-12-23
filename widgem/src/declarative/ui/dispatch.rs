//! What the dispatch of input events to widgets works with.

use crate::declarative::{
    system::System,
    tree::{Tree, WidgetId},
};

/// What is borrowed for the time of the dispatch of an input event, besides the state
/// of what dispatches it.
pub(super) struct InputContext<'a> {
    pub tree: &'a mut Tree,
    pub system: &'a mut System,
    /// The widgets that the event has been dispatched to. They could have changed,
    /// so they must be expanded (see `Tree::expand_many`).
    pub touched: &'a mut Vec<WidgetId>,
}
