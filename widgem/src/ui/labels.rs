//! Links between labels and the widgets that they describe
//! (see `WidgetWithAccessibility::with_labelled_by`).

use {
    crate::{
        tree::{Change, Tree, WidgetId},
        ui::refs::Refs,
        widget::UpdateFlags,
        widget_ref::WidgetRefId,
    },
    std::collections::{BTreeSet, HashMap, HashSet},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// The links between labels and the widgets that they describe, derived from
/// the references to labels that the widgets of the tree have (see `Accessibility`)
/// and from what the references are attached to (see `Refs`).
///
/// A widget that a reference is attached to is a label of every widget that
/// is labelled by that reference. The windows of the widgets are not taken
/// into account here: whoever uses a link checks that both widgets are
/// in the same window. A link between widgets in different windows is ignored,
/// and a warning is logged when it appears.
#[derive(Debug, Default)]
pub(super) struct Labels {
    /// The references to the labels of the widgets that have any.
    labelled_by: HashMap<WidgetId, Vec<WidgetRefId>>,
    /// The widgets that are labelled by a reference. There are no empty sets.
    targets: HashMap<WidgetRefId, BTreeSet<WidgetId>>,
    /// The links (a label and the widget that it describes) between widgets
    /// in different windows that a warning has been logged for. A link is forgotten
    /// when one of its widgets is removed.
    warned: HashSet<(WidgetId, WidgetId)>,
}

impl Labels {
    /// Brings the links up to date with what has happened in the tree.
    /// `refs` must be up to date already.
    pub(super) fn apply_changes(&mut self, tree: &Tree, refs: &Refs, changes: &[Change]) {
        // The references that could have got a label or a labelled widget.
        let mut touched = BTreeSet::new();
        for change in changes {
            match change {
                Change::Added { id, .. } => {
                    self.refresh(tree, *id);
                    self.touch(refs, *id, &mut touched);
                }
                Change::Modified { id, flags } => {
                    if flags.contains(UpdateFlags::accessibility_modified) {
                        self.refresh(tree, *id);
                    }
                    if flags.intersects(
                        UpdateFlags::accessibility_modified | UpdateFlags::refs_modified,
                    ) {
                        self.touch(refs, *id, &mut touched);
                    }
                }
                Change::Removed { id, .. } => {
                    self.set_labelled_by(*id, &[]);
                    self.warned
                        .retain(|(label, target)| label != id && target != id);
                }
                Change::Moved { .. } => {}
            }
        }
        // The links are checked when all changes are applied: a reference is replaced
        // in its label and in the labelled widget one after another.
        for widget_ref in touched {
            self.warn_about_other_windows(tree, refs, widget_ref);
        }
    }

    /// Adds the references that the widget is a part of to `touched`.
    fn touch(&self, refs: &Refs, id: WidgetId, touched: &mut BTreeSet<WidgetRefId>) {
        touched.extend(refs.refs_of(id));
        touched.extend(self.labelled_by.get(&id).into_iter().flatten());
    }

    /// Logs a warning for each link of a reference between widgets in different windows,
    /// unless it has been logged for the same widgets before.
    fn warn_about_other_windows(&mut self, tree: &Tree, refs: &Refs, widget_ref: WidgetRefId) {
        let Some(targets) = self.targets.get(&widget_ref) else {
            return;
        };
        let window = |id: WidgetId| tree.get(id).and_then(|node| node.window());
        for label in refs.widgets_of(widget_ref) {
            for target in targets {
                if label == *target || window(label) == window(*target) {
                    continue;
                }
                if self.warned.insert((label, *target)) {
                    warn!(
                        %label,
                        %target,
                        "label and the widget that it describes are in different windows, \
                         the link is ignored"
                    );
                }
            }
        }
    }

    /// Returns the links as they are with what the references are attached to.
    pub(super) fn links<'a>(&'a self, refs: &'a Refs) -> LabelLinks<'a> {
        LabelLinks { labels: self, refs }
    }

    /// Reads the references to the labels of a widget from the tree.
    /// A widget that no longer exists has none.
    fn refresh(&mut self, tree: &Tree, id: WidgetId) {
        let labelled_by = tree
            .get(id)
            .and_then(|node| node.widget().as_widget_with_accessibility())
            .map(|widget| widget.as_ref().labelled_by());
        self.set_labelled_by(id, labelled_by.unwrap_or_default());
    }

    /// Sets the references to the labels of a widget.
    fn set_labelled_by(&mut self, id: WidgetId, new: &[WidgetRefId]) {
        let old = self.labelled_by.remove(&id).unwrap_or_default();
        if old == new {
            if !old.is_empty() {
                self.labelled_by.insert(id, old);
            }
            return;
        }
        for widget_ref in &old {
            if let Some(set) = self.targets.get_mut(widget_ref) {
                set.remove(&id);
                if set.is_empty() {
                    self.targets.remove(widget_ref);
                }
            }
        }
        for widget_ref in new {
            self.targets.entry(*widget_ref).or_default().insert(id);
        }
        if !new.is_empty() {
            self.labelled_by.insert(id, new.to_vec());
        }
    }
}

/// The links between labels and the widgets that they describe (see `Labels`).
#[derive(Debug, Clone, Copy)]
pub(super) struct LabelLinks<'a> {
    labels: &'a Labels,
    refs: &'a Refs,
}

impl LabelLinks<'_> {
    /// Returns the labels that describe the widget: the widgets that the references
    /// to its labels are attached to. They go in the order of the references;
    /// the widgets of one reference are ordered by id.
    pub(super) fn labels_of(&self, id: WidgetId) -> impl Iterator<Item = WidgetId> + use<> {
        let mut labels = Vec::new();
        for widget_ref in self.labels.labelled_by.get(&id).into_iter().flatten() {
            for label in self.refs.widgets_of(*widget_ref) {
                // A widget is not linked to itself.
                if label != id && !labels.contains(&label) {
                    labels.push(label);
                }
            }
        }
        labels.into_iter()
    }

    /// Returns the widgets that the widget describes, ordered by id: the widgets
    /// that are labelled by a reference attached to the widget.
    pub(super) fn targets_of(&self, id: WidgetId) -> impl Iterator<Item = WidgetId> + use<> {
        let mut targets = BTreeSet::new();
        for widget_ref in self.refs.refs_of(id) {
            let widgets = self.labels.targets.get(widget_ref);
            targets.extend(widgets.into_iter().flatten().copied());
        }
        // A widget is not linked to itself.
        targets.remove(&id);
        targets.into_iter()
    }
}
