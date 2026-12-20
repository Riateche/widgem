//! Render pass: expands widgets by rendering them
//! and reconciles the persistent tree with the output.

use {
    super::{Tree, WidgetId},
    crate::declarative::{render_context::RenderContext, system::System},
    anyhow::bail,
    std::{collections::HashSet, mem},
    tracing::warn,
};

#[cfg(test)]
mod tests;

impl Tree {
    /// Brings the part of the tree below `start` up to date with the current state of `start`.
    ///
    /// A non-atomic widget is rendered, and its child widgets are reconciled
    /// with the output. For an atomic widget, its child widgets are reconciled
    /// with the children stored in it. Then the same is done for each child
    /// that was created or modified by the reconciliation (see `Widget::update`);
    /// what is below an unmodified child is already up to date.
    ///
    /// If `render` of a widget fails, the error is logged as a warning,
    /// and the widgets derived from that widget are left unchanged.
    /// The rest of the tree is still updated.
    ///
    /// Event handlers registered by `render` of a widget are called on that widget
    /// through the event queue of this tree.
    ///
    /// The work is driven by an explicit list of pending widgets instead of recursion,
    /// so the depth of the tree is not limited by the size of the call stack.
    ///
    /// An error is returned only if `start` does not exist.
    pub fn expand(&mut self, system: &mut System, start: WidgetId) -> anyhow::Result<()> {
        self.expand_with_hook(system, start, |_| {})
    }

    /// Calls `expand` for each of the specified widgets, shallowest first.
    ///
    /// Widgets that do not exist (possibly because an earlier expansion has removed them)
    /// and widgets that have already been expanded as a part of an earlier expansion
    /// are skipped, so every widget is expanded at most once.
    pub fn expand_many(
        &mut self,
        system: &mut System,
        starts: impl IntoIterator<Item = WidgetId>,
    ) -> anyhow::Result<()> {
        let mut starts: Vec<(usize, WidgetId)> = starts
            .into_iter()
            .filter_map(|id| Some((self.nodes.get(&id)?.depth, id)))
            .collect();
        starts.sort_unstable();
        let mut expanded = HashSet::new();
        for (_, id) in starts {
            if self.contains(id) && !expanded.contains(&id) {
                self.expand_with_hook(system, id, |id| {
                    expanded.insert(id);
                })?;
            }
        }
        Ok(())
    }

    /// Implements `expand`. Calls `on_expand` for every expanded widget.
    fn expand_with_hook(
        &mut self,
        system: &mut System,
        start: WidgetId,
        mut on_expand: impl FnMut(WidgetId),
    ) -> anyhow::Result<()> {
        let queue = self.event_sender.clone();
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            let Some(node) = self.nodes.get_mut(&id) else {
                bail!("widget {id} not found");
            };
            on_expand(id);
            let child_depth = node.depth + 1;
            // The widgets that the children are reconciled with, ordered by key.
            let stored;
            let rendered;
            let new_children = if node.is_atomic {
                stored = node.widget.children().unwrap_or_default();
                stored.iter()
            } else {
                if let Some(hook) = &mut self.hooks.on_render {
                    hook(id);
                }
                match node.widget.render(&mut RenderContext::new(id, &queue)) {
                    Ok(output) => {
                        node.is_rendered = true;
                        rendered = output;
                        rendered.children().iter()
                    }
                    Err(error) => {
                        let path = self.path_of(id)?;
                        warn!(%path, %id, "failed to render widget: {error:#}");
                        continue;
                    }
                }
            };
            let old_children = mem::take(&mut node.children);
            let first = pending.len();
            self.reconcile_children_with(
                system,
                id,
                child_depth,
                old_children,
                new_children,
                &mut pending,
            )?;
            // Reversed, so that the children are expanded in the order of their keys.
            pending[first..].reverse();
        }
        Ok(())
    }
}
