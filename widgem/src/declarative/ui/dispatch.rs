//! What the dispatch of input events to widgets works with.

use {
    crate::{
        declarative::{
            event::{
                DeliveredEvent, DeliveredHandler, Event, EventContext, GeometrySource, WidgetView,
            },
            key::Key,
            layout::container::content_rect,
            style::WidgetStyle,
            system::System,
            tree::{Change, Node, Tree, WidgetId},
            ui::{layout::Layout, style::Styles},
            widget::Widget,
            widgets::Window,
        },
        types::{Point, Rect, Size},
    },
    std::collections::{BTreeMap, HashSet},
    tracing::warn,
};

/// The windows whose widgets have called `System::cancel_ime_preedit`:
/// the input methods of their OS windows must be reset (see `ImeResets::take`).
#[derive(Debug, Default)]
pub(super) struct ImeResets(HashSet<WidgetId>);

impl ImeResets {
    /// Forgets the requests of the windows that no longer exist.
    pub(super) fn apply_changes(&mut self, changes: &[Change]) {
        for change in changes {
            if let Change::Removed { id, window, .. } = change {
                if *window == Some(*id) {
                    self.0.remove(id);
                }
            }
        }
    }

    /// See `Ui::take_ime_reset_request`.
    pub(super) fn take(&mut self, window: WidgetId) -> bool {
        self.0.remove(&window)
    }
}

/// Where the layout has put the widgets (see `BuildContext::geometry`).
pub(super) struct LayoutGeometry<'a> {
    pub styles: &'a Styles,
    pub layout: &'a Layout,
}

impl GeometrySource for LayoutGeometry<'_> {
    fn size(&self, id: WidgetId) -> Option<Size> {
        Some(self.layout.geometry(id)?.size)
    }

    fn rect(&self, id: WidgetId) -> Option<Rect> {
        Some(self.layout.geometry(id)?.rect())
    }

    fn content_rect(&self, id: WidgetId) -> Option<Rect> {
        let size = self.size(id)?;
        Some(match self.styles.container(id) {
            Ok(container) => content_rect(container, size),
            // The widget cannot contain other widgets.
            Err(_) => Rect::from_pos_size(Point::default(), size),
        })
    }
}

/// Where a widget is in its window and where the window is on the desktop
/// (see `Event::pos_in_window` and `Event::window_rect_on_desktop`).
///
/// It's found before the widget is called, because the tree is not available
/// to the view during the call.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ViewPosition {
    pos_in_window: Option<Point>,
    window_rect_on_desktop: Option<Rect>,
}

impl ViewPosition {
    pub fn new(tree: &Tree, layout: &Layout, id: WidgetId) -> Self {
        let pos_in_window = layout.rect_in_window(tree, id).map(|rect| rect.top_left());
        let window = tree.get(id).and_then(|node| tree.get(node.window()?));
        let window_rect_on_desktop = window.and_then(|node| {
            let position = node.widget().downcast_ref::<Window>()?.inner_position()?;
            let size = layout.geometry(node.id())?.size;
            Some(Rect::from_pos_size(position, size))
        });
        Self {
            pos_in_window,
            window_rect_on_desktop,
        }
    }
}

/// What the styles and the layout know about a widget that handles an event
/// (see `Event::style` and `Event::geometry`).
pub(super) struct UiView<'a> {
    pub id: WidgetId,
    /// Children of the widget (see `Node::children`).
    pub children: &'a BTreeMap<Key, WidgetId>,
    pub styles: &'a Styles,
    pub layout: &'a Layout,
    pub position: ViewPosition,
}

impl WidgetView for UiView<'_> {
    fn style(&self) -> Option<WidgetStyle<'_>> {
        self.styles.widget_style(self.id)
    }

    fn size(&self) -> Option<Size> {
        Some(self.layout.geometry(self.id)?.size)
    }

    fn content_rect(&self) -> Option<Rect> {
        let geometry = LayoutGeometry {
            styles: self.styles,
            layout: self.layout,
        };
        geometry.content_rect(self.id)
    }

    fn child_rect(&self, key: &Key) -> Option<Rect> {
        let child = self.children.get(key)?;
        Some(self.layout.geometry(*child)?.rect())
    }

    fn pos_in_window(&self) -> Option<Point> {
        self.position.pos_in_window
    }

    fn window_rect_on_desktop(&self) -> Option<Rect> {
        self.position.window_rect_on_desktop
    }
}

/// What is borrowed for the time of the dispatch of an input event, besides the state
/// of what dispatches it.
pub(super) struct InputContext<'a> {
    pub tree: &'a mut Tree,
    pub styles: &'a mut Styles,
    pub layout: &'a Layout,
    pub system: &'a mut System,
    pub ime_resets: &'a mut ImeResets,
    /// The widgets that the event has been dispatched to. They could have changed,
    /// so they must be expanded (see `Tree::expand_many`).
    pub touched: &'a mut Vec<WidgetId>,
}

/// Calls `handler` with a widget that receives an input event and returns its output.
/// The widget is added to the touched ones.
///
/// `handler` returns `None` if the widget doesn't receive such events.
/// In that case, if there is no such widget, or if `handler` fails (which is logged
/// as a warning with `name`, the name of the event), the default value is returned.
pub(super) fn call_input_handler<R: Default>(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    name: &str,
    handler: impl FnOnce(&mut dyn Widget, EventContext<'_>) -> Option<anyhow::Result<R>>,
) -> R {
    let position = ViewPosition::new(cx.tree, cx.layout, id);
    let result = cx.tree.call_handler(id, |widget, children| {
        let view = UiView {
            id,
            children,
            styles: cx.styles,
            layout: cx.layout,
            position,
        };
        let context = EventContext {
            system: cx.system,
            view: Some(&view),
        };
        handler(widget, context)
    });
    let Some(result) = result else {
        return R::default();
    };
    if cx.system.take_ime_preedit_cancelled() {
        if let Some(window) = cx.tree.get(id).and_then(Node::window) {
            cx.ime_resets.0.insert(window);
        }
    }
    cx.touched.push(id);
    match result {
        Ok(output) => output,
        Err(error) => {
            warn!(%id, "`{name}` handler failed: {error:#}");
            R::default()
        }
    }
}

/// Delivers an event to a widget: calls the before handlers registered for the event
/// by the parent of the widget, then `own` (which calls the widget's own handler),
/// then the after handlers. See `DeliveredEvent`.
///
/// `handlers` returns the handlers registered for the event, or `None` if the widget
/// doesn't receive such events. `own` returns `None` in that case as well, otherwise
/// it returns whether the widget has consumed the event. `name` is the name
/// of the event for the log.
///
/// Returns whether the event was consumed by a before handler or by the widget.
/// All widgets whose handlers are called are added to the touched ones.
pub(super) fn deliver<E: Clone + 'static>(
    cx: &mut InputContext<'_>,
    id: WidgetId,
    name: &str,
    data: E,
    handlers: impl FnOnce(&dyn Widget) -> Option<&DeliveredEvent<E>>,
    own: impl FnOnce(&mut dyn Widget, Event<'_, E>) -> Option<anyhow::Result<bool>>,
) -> bool {
    let handlers = cx
        .tree
        .get(id)
        .and_then(|node| handlers(&**node.widget()))
        .cloned();
    let Some(handlers) = handlers else {
        return false;
    };
    for handler in handlers.before() {
        let is_consumed = call_registered_handler(cx, handler, &format!("before_{name}"), &data);
        if is_consumed {
            return true;
        }
    }
    let is_consumed = call_input_handler(cx, id, name, |widget, context| {
        own(widget, Event::with_context(data.clone(), context, id))
    });
    if is_consumed {
        return true;
    }
    for handler in handlers.after() {
        call_registered_handler(cx, handler, &format!("after_{name}"), &data);
    }
    false
}

/// Calls a before or an after handler of a delivered event on its target widget
/// and returns its output. The `on_event` hook is called before that,
/// and the widget is added to the touched ones.
///
/// If there is no such widget or if the handler fails (which is logged as a warning
/// with `name`), the default value is returned.
fn call_registered_handler<E: Clone, R: Default>(
    cx: &mut InputContext<'_>,
    handler: &DeliveredHandler<E, R>,
    name: &str,
    data: &E,
) -> R {
    let target = handler.target();
    if !cx.tree.contains(target) {
        return R::default();
    }
    cx.tree.call_event_hook(target);
    call_input_handler(cx, target, name, |widget, context| {
        Some(handler.call(widget, data.clone(), context))
    })
}
