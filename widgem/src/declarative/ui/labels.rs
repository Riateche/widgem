//! Links between labels and the widgets that they describe (see `LabelSlot`).

use {
    crate::declarative::{
        accessibility::LabelSlotId,
        tree::{Change, Tree, WidgetId},
        widget::UpdateFlags,
    },
    std::collections::{BTreeSet, HashMap, HashSet},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// The label slots of a widget (see `Accessibility`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct WidgetSlots {
    /// The slot that the widget is a label of.
    label_for: Option<LabelSlotId>,
    /// The slot whose labels describe the widget.
    labelled_by: Option<LabelSlotId>,
}

/// The links between labels and the widgets that they describe, derived from
/// the label slots of the widgets of the tree.
///
/// A widget that is a label of a slot is linked to every widget that is labelled
/// by the same slot. The windows of the widgets are not taken into account here:
/// whoever uses a link checks that both widgets are in the same window.
/// A link between widgets in different windows is ignored, and a warning
/// is logged when it appears.
#[derive(Debug, Default)]
pub(super) struct Labels {
    /// The slots of the widgets that have any.
    slots: HashMap<WidgetId, WidgetSlots>,
    /// The widgets that are labels of a slot. There are no empty sets.
    labels: HashMap<LabelSlotId, BTreeSet<WidgetId>>,
    /// The widgets that are labelled by a slot. There are no empty sets.
    targets: HashMap<LabelSlotId, BTreeSet<WidgetId>>,
    /// The links (a label and the widget that it describes) between widgets
    /// in different windows that a warning has been logged for. A link is forgotten
    /// when one of its widgets is removed.
    warned: HashSet<(WidgetId, WidgetId)>,
}

impl Labels {
    /// Brings the links up to date with what has happened in the tree.
    pub(super) fn apply_changes(&mut self, tree: &Tree, changes: &[Change]) {
        // The slots that have got a label or a labelled widget.
        let mut touched = BTreeSet::new();
        for change in changes {
            match change {
                Change::Added { id, .. } => self.refresh(tree, *id, &mut touched),
                Change::Modified { id, flags } => {
                    if flags.contains(UpdateFlags::accessibility_modified) {
                        self.refresh(tree, *id, &mut touched);
                    }
                }
                Change::Removed { id, .. } => {
                    self.set_slots(*id, WidgetSlots::default(), &mut touched);
                    self.warned
                        .retain(|(label, target)| label != id && target != id);
                }
            }
        }
        // The links are checked when all changes are applied: a slot gets a new id
        // in its label and in the labelled widget one after another.
        for slot in touched {
            self.warn_about_other_windows(tree, slot);
        }
    }

    /// Logs a warning for each link of a slot between widgets in different windows,
    /// unless it has been logged for the same widgets before.
    fn warn_about_other_windows(&mut self, tree: &Tree, slot: LabelSlotId) {
        let (Some(labels), Some(targets)) = (self.labels.get(&slot), self.targets.get(&slot))
        else {
            return;
        };
        let window = |id: WidgetId| tree.get(id).and_then(|node| node.window());
        for label in labels {
            for target in targets {
                if label == target || window(*label) == window(*target) {
                    continue;
                }
                if self.warned.insert((*label, *target)) {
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

    /// Returns the labels that describe the widget, ordered by id: the widgets
    /// that are labels of the slot that the widget is labelled by.
    pub(super) fn labels_of(&self, id: WidgetId) -> impl Iterator<Item = WidgetId> + '_ {
        let slot = self.slots.get(&id).and_then(|slots| slots.labelled_by);
        linked(&self.labels, slot, id)
    }

    /// Returns the widgets that the widget describes, ordered by id: the widgets
    /// that are labelled by the slot that the widget is a label of.
    pub(super) fn targets_of(&self, id: WidgetId) -> impl Iterator<Item = WidgetId> + '_ {
        let slot = self.slots.get(&id).and_then(|slots| slots.label_for);
        linked(&self.targets, slot, id)
    }

    /// Reads the slots of a widget from the tree. A widget that no longer exists
    /// has no slots.
    fn refresh(&mut self, tree: &Tree, id: WidgetId, touched: &mut BTreeSet<LabelSlotId>) {
        let accessibility = tree
            .get(id)
            .and_then(|node| node.widget().as_widget_with_accessibility())
            .map(|widget| widget.accessibility());
        let slots = match accessibility {
            Some(accessibility) => WidgetSlots {
                label_for: accessibility.label_for(),
                labelled_by: accessibility.labelled_by(),
            },
            None => WidgetSlots::default(),
        };
        self.set_slots(id, slots, touched);
    }

    /// Sets the slots of a widget. The slots that the widget is added to
    /// are added to `touched`.
    fn set_slots(&mut self, id: WidgetId, new: WidgetSlots, touched: &mut BTreeSet<LabelSlotId>) {
        let old = self.slots.get(&id).copied().unwrap_or_default();
        if old == new {
            return;
        }
        if old.label_for != new.label_for {
            touched.extend(new.label_for);
        }
        if old.labelled_by != new.labelled_by {
            touched.extend(new.labelled_by);
        }
        update_members(&mut self.labels, id, old.label_for, new.label_for);
        update_members(&mut self.targets, id, old.labelled_by, new.labelled_by);
        if new == WidgetSlots::default() {
            self.slots.remove(&id);
        } else {
            self.slots.insert(id, new);
        }
    }
}

/// Returns the widgets of a slot except `id`: a widget is not linked to itself.
fn linked(
    members: &HashMap<LabelSlotId, BTreeSet<WidgetId>>,
    slot: Option<LabelSlotId>,
    id: WidgetId,
) -> impl Iterator<Item = WidgetId> + '_ {
    slot.and_then(|slot| members.get(&slot))
        .into_iter()
        .flatten()
        .copied()
        .filter(move |member| *member != id)
}

/// Moves a widget from the widgets of the slot `old` to the widgets of the slot `new`.
fn update_members(
    members: &mut HashMap<LabelSlotId, BTreeSet<WidgetId>>,
    id: WidgetId,
    old: Option<LabelSlotId>,
    new: Option<LabelSlotId>,
) {
    if old == new {
        return;
    }
    if let Some(old) = old
        && let Some(set) = members.get_mut(&old)
    {
        set.remove(&id);
        if set.is_empty() {
            members.remove(&old);
        }
    }
    if let Some(new) = new {
        members.entry(new).or_default().insert(id);
    }
}
