//! Log of what happens to the widgets of a `Tree`.

use crate::{tree::WidgetId, widget::UpdateFlags};

/// Something that has happened to a widget of a `Tree`.
///
/// The tree records the changes in the order they happen (see `Tree::take_changes`).
///
/// A widget referenced by a change record may no longer exist by the time
/// the change record is observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// The widget was added to the tree (see `Widget::added`).
    Added {
        id: WidgetId,
        /// `None` for the root widget.
        parent: Option<WidgetId>,
        /// The window that contains the widget (see `Node::window`).
        /// It's the widget itself if the widget is a `Window`.
        window: Option<WidgetId>,
        /// Whether the widget calculates its size hints (see `WidgetWithSizeHint`).
        has_size_hint_extension: bool,
        /// Whether the widget takes part in arranging the widgets it contains
        /// or reacts to its size being chosen (see `WidgetWithLayout`).
        has_layout_extension: bool,
    },
    /// The widget was modified or could have been modified.
    Modified {
        id: WidgetId,
        /// What could have been modified. When the widget is updated from a newly
        /// built widget, it's what `Widget::update` has reported. When an event
        /// handler is called on the widget or mutable access to it is given
        /// (see `Tree::widget_mut`), it's not known, so all flags are set.
        flags: UpdateFlags,
    },
    /// The widget was removed from the tree (see `Widget::removed`). When a widget
    /// is removed with its successors, the successors of a widget go before the widget.
    Removed {
        id: WidgetId,
        /// The widget that still exists and has lost this widget as a child.
        /// `None` if the parent of the widget is removed too, and for the root widget.
        parent: Option<WidgetId>,
        /// The window that contained the widget (see `Node::window`).
        /// It's the widget itself if the widget was a `Window`.
        window: Option<WidgetId>,
    },
    /// The widget was moved among the children of its parent: its place among
    /// the children that stay is not the same as before, because its sorting key
    /// (see `Widget::with_sorting_key`) or the order in which the children are added
    /// was changed. A widget is not moved when other children are added or removed.
    /// When widgets change places, the smallest possible number of them is moved.
    /// It goes after the `Modified` records of the same update of the children.
    Moved {
        id: WidgetId,
        parent: WidgetId,
        /// The window that contains the parent (see `Node::window`).
        window: Option<WidgetId>,
    },
}
