//! Build pass: expands widgets by building them
//! and reconciles the persistent tree with the output.

use {
    super::{Tree, WidgetId},
    crate::{
        declarative::{
            build_context::BuildContext,
            event::{GeometrySource, NoGeometry, WidgetView},
            key::Key,
            style::WidgetStyle,
            system::System,
        },
        types::{Point, Rect, Size},
    },
    anyhow::bail,
    std::{
        cell::RefCell,
        collections::{BTreeMap, HashSet},
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Something that `build` of a widget has read from its geometry
/// (see `BuildContext::geometry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum GeometryQuery {
    /// Whether the widget is in the layout. The answer is an empty rect if it is.
    IsArranged,
    /// Size of the widget.
    Size,
    /// See `WidgetGeometry::content_rect`.
    ContentRect,
    /// Position and size of a child.
    ChildRect(Key),
    /// Size of a child.
    ChildSize(Key),
}

impl GeometryQuery {
    /// Returns what the widget `id`, which has the specified children, reads
    /// from `geometry` with this query. A size is returned as a rect
    /// at zero position.
    pub(super) fn answer(
        &self,
        id: WidgetId,
        children: &BTreeMap<Key, WidgetId>,
        geometry: &dyn GeometrySource,
    ) -> Option<Rect> {
        let at_origin = |size: Size| Rect::from_pos_size(Point::default(), size);
        match self {
            Self::IsArranged => geometry.size(id).map(|_| Rect::default()),
            Self::Size => geometry.size(id).map(at_origin),
            Self::ContentRect => geometry.content_rect(id),
            Self::ChildRect(key) => geometry.rect(*children.get(key)?),
            Self::ChildSize(key) => geometry.size(*children.get(key)?).map(at_origin),
        }
    }
}

/// What the layout knows about a widget that is being built. It remembers
/// what has been read from it.
struct TrackedView<'a> {
    id: WidgetId,
    children: &'a BTreeMap<Key, WidgetId>,
    geometry: &'a dyn GeometrySource,
    queries: RefCell<Vec<(GeometryQuery, Option<Rect>)>>,
}

impl TrackedView<'_> {
    fn query(&self, query: GeometryQuery) -> Option<Rect> {
        let answer = query.answer(self.id, self.children, self.geometry);
        let mut queries = self.queries.borrow_mut();
        if !queries.iter().any(|(known, _)| *known == query) {
            queries.push((query, answer));
        }
        answer
    }
}

impl WidgetView for TrackedView<'_> {
    /// The style is not available to `build`.
    fn style(&self) -> Option<WidgetStyle<'_>> {
        None
    }

    fn size(&self) -> Option<Size> {
        Some(self.query(GeometryQuery::Size)?.size())
    }

    fn is_arranged(&self) -> bool {
        self.query(GeometryQuery::IsArranged).is_some()
    }

    fn content_rect(&self) -> Option<Rect> {
        self.query(GeometryQuery::ContentRect)
    }

    fn child_rect(&self, key: &Key) -> Option<Rect> {
        self.query(GeometryQuery::ChildRect(key.clone()))
    }

    fn child_size(&self, key: &Key) -> Option<Size> {
        Some(self.query(GeometryQuery::ChildSize(key.clone()))?.size())
    }
}

impl Tree {
    /// Brings the part of the tree below `start` up to date with the current state of `start`.
    ///
    /// The widget is built, and its child widgets are reconciled
    /// with the output. Then the same is done for each child
    /// that was created or modified by the reconciliation (see `Widget::update`);
    /// what is below an unmodified child is already up to date.
    ///
    /// If `build` of a widget fails, the error is logged as a warning,
    /// and the widgets derived from that widget are left unchanged.
    /// The rest of the tree is still updated.
    ///
    /// Event handlers registered by `build` of a widget are called on that widget
    /// through the event queue of this tree.
    ///
    /// The geometry of the widgets is not available to `build`
    /// (see `expand_many_with_geometry`).
    ///
    /// The work is driven by an explicit list of pending widgets instead of recursion,
    /// so the depth of the tree is not limited by the size of the call stack.
    ///
    /// An error is returned only if `start` does not exist.
    pub fn expand(&mut self, system: &mut System, start: WidgetId) -> anyhow::Result<()> {
        self.expand_with_hook(system, start, &NoGeometry, |_| {})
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
        self.expand_many_with_geometry(system, starts, &NoGeometry)
    }

    /// Does the same as `expand_many`, and `build` of a widget can read where
    /// the layout has put the widget and its children from `geometry`
    /// (see `BuildContext::geometry`). What it has read is remembered
    /// (see `stale_geometry_users`).
    pub(crate) fn expand_many_with_geometry(
        &mut self,
        system: &mut System,
        starts: impl IntoIterator<Item = WidgetId>,
        geometry: &dyn GeometrySource,
    ) -> anyhow::Result<()> {
        let mut starts: Vec<(usize, WidgetId)> = starts
            .into_iter()
            .filter_map(|id| Some((self.nodes.get(&id)?.depth, id)))
            .collect();
        starts.sort_unstable();
        let mut expanded = HashSet::new();
        for (_, id) in starts {
            if self.contains(id) && !expanded.contains(&id) {
                self.expand_with_hook(system, id, geometry, |id| {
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
        geometry: &dyn GeometrySource,
        mut on_expand: impl FnMut(WidgetId),
    ) -> anyhow::Result<()> {
        let mut pending = vec![start];
        while let Some(id) = pending.pop() {
            let Some(node) = self.nodes.get(&id) else {
                bail!("widget {id} not found");
            };
            on_expand(id);
            if let Some(hook) = &mut self.hooks.on_build {
                hook(id);
            }
            let view = TrackedView {
                id,
                children: &node.children,
                geometry,
                queries: RefCell::new(Vec::new()),
            };
            let result =
                node.widget
                    .build(&mut BuildContext::with_view(id, &self.event_sender, &view));
            // What a failed `build` has read is remembered as well: the widget
            // is not built again until that changes.
            let queries = view.queries.into_inner();
            if queries.is_empty() {
                self.geometry_users.remove(&id);
            } else {
                self.geometry_users.insert(id);
            }
            if let Some(node) = self.nodes.get_mut(&id) {
                node.geometry_queries = queries;
            }
            let output = match result {
                Ok(output) => output,
                Err(error) => {
                    let path = self.path_of(id)?;
                    warn!(%path, %id, "failed to build widget: {error:#}");
                    continue;
                }
            };
            let first = pending.len();
            self.reconcile_children(system, id, output.children(), &mut pending)?;
            // Reversed, so that the children are expanded in the order of their keys.
            pending[first..].reverse();
        }
        Ok(())
    }
}
