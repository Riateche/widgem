//! Render pass: expands widgets by rendering them
//! and reconciles the persistent tree with the output.

use {
    super::{Successors, Tree, WidgetId},
    crate::declarative::render_context::RenderContext,
    std::mem,
    tracing::warn,
};

#[cfg(test)]
mod tests;

impl Tree {
    /// Brings the part of the tree below `start` up to date with the current state of `start`.
    ///
    /// A non-atomic widget is rendered, and the output is reconciled
    /// with its rendered successor. For an atomic widget, its child widgets are reconciled
    /// with the children stored in it. Then the same is done for each successor.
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
    pub fn expand(&mut self, start: WidgetId) -> anyhow::Result<()> {
        let queue = self.event_queue.clone();
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            let node = self.node_mut(id)?;
            let child_depth = node.depth + 1;
            match &mut node.successors {
                Successors::Rendered(rendered) => {
                    let old_id = *rendered;
                    match node.widget.render(&mut RenderContext::new(id, &queue)) {
                        Ok(output) => {
                            let rendered =
                                self.reconcile_rendered_with(id, child_depth, old_id, &output)?;
                            pending.push(rendered);
                        }
                        Err(error) => {
                            let path = self.path_of(id)?;
                            warn!(%path, %id, "failed to render widget: {error:#}");
                        }
                    }
                }
                Successors::Children(children) => {
                    let old_children = mem::take(children);
                    let new_children = node.widget.children().unwrap_or_default();
                    let children =
                        self.reconcile_children_with(id, child_depth, old_children, &new_children)?;
                    // Reversed, so that the children are expanded in the order of their keys.
                    pending.extend(children.values().rev());
                }
            }
        }
        Ok(())
    }
}
