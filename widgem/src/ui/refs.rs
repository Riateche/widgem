//! The widgets that references are attached to (see `WidgetRef`).

use {
    crate::{
        tree::{Change, Tree, WidgetId},
        widget::UpdateFlags,
        widget_ref::WidgetRefId,
    },
    std::collections::{BTreeSet, HashMap},
};

#[cfg(test)]
mod tests;

/// What the references are attached to, derived from the widgets of the tree
/// (see `Widget::with_ref`).
#[derive(Debug, Default)]
pub(super) struct Refs {
    /// The references attached to the widgets that have any.
    attached: HashMap<WidgetId, Vec<WidgetRefId>>,
    /// The widgets that a reference is attached to. There are no empty sets.
    widgets: HashMap<WidgetRefId, BTreeSet<WidgetId>>,
}

impl Refs {
    /// Brings the data up to date with what has happened in the tree.
    pub(super) fn apply_changes(&mut self, tree: &Tree, changes: &[Change]) {
        for change in changes {
            match change {
                Change::Added { id, .. } => self.refresh(tree, *id),
                Change::Modified { id, flags } => {
                    if flags.contains(UpdateFlags::refs_modified) {
                        self.refresh(tree, *id);
                    }
                }
                Change::Removed { id, .. } => self.set_attached(*id, &[]),
                Change::Moved { .. } => {}
            }
        }
    }

    /// Returns the widgets that the reference is attached to, ordered by id.
    pub(super) fn widgets_of(&self, id: WidgetRefId) -> impl Iterator<Item = WidgetId> + '_ {
        self.widgets.get(&id).into_iter().flatten().copied()
    }

    /// Returns the references attached to the widget.
    pub(super) fn refs_of(&self, id: WidgetId) -> &[WidgetRefId] {
        self.attached.get(&id).map_or(&[], |refs| refs.as_slice())
    }

    /// Numbers of the widgets with references and of the references attached to widgets
    /// that are remembered.
    #[cfg(test)]
    pub(super) fn sizes(&self) -> (usize, usize) {
        (self.attached.len(), self.widgets.len())
    }

    /// Reads the references of a widget from the tree. A widget that no longer exists
    /// has no references.
    fn refresh(&mut self, tree: &Tree, id: WidgetId) {
        let refs = tree.get(id).map(|node| node.widget().common().refs());
        self.set_attached(id, refs.unwrap_or_default());
    }

    /// Sets the references attached to a widget.
    fn set_attached(&mut self, id: WidgetId, new: &[WidgetRefId]) {
        let old = self.attached.remove(&id).unwrap_or_default();
        if old == new {
            if !old.is_empty() {
                self.attached.insert(id, old);
            }
            return;
        }
        for widget_ref in &old {
            if let Some(set) = self.widgets.get_mut(widget_ref) {
                set.remove(&id);
                if set.is_empty() {
                    self.widgets.remove(widget_ref);
                }
            }
        }
        for widget_ref in new {
            self.widgets.entry(*widget_ref).or_default().insert(id);
        }
        if !new.is_empty() {
            self.attached.insert(id, new.to_vec());
        }
    }
}
