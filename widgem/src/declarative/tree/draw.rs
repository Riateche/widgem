//! Drawing of the widgets of a window.

use {
    crate::{
        declarative::{
            draw::{DrawContext, Painter, clip_mask},
            style::values::Background,
            system::System,
            tree::{Tree, WidgetId},
        },
        types::{Point, PpxSuffix, Rect, Size},
    },
    anyhow::bail,
    std::{rc::Rc, sync::Arc},
    tiny_skia::{Color, Mask, Paint, Pixmap, Shader, Transform},
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Color of a window under its content. It's visible if the background
/// of the window is not specified or is not opaque.
const WINDOW_BASE_COLOR: Color = Color::WHITE;

/// A widget that is waiting to be drawn.
struct Pending {
    id: WidgetId,
    /// Position of the top left corner of the parent in the pixmap.
    parent_origin: Point,
    /// The part of the parent that is shown, in the coordinates of the pixmap.
    /// The widget is not drawn outside of it.
    clip: Rect,
    /// Mask of `clip`. `None` if `clip` contains the whole pixmap.
    mask: Option<Rc<Mask>>,
}

impl Tree {
    /// Draws a `Window` and the widgets in it into `pixmap`, which has
    /// the top left corner of the window in its top left corner.
    ///
    /// The whole pixmap is filled first: with the background of the window
    /// if it's a color, over white. Then each widget draws its background
    /// and its border (if it can contain other widgets) and its own content
    /// (see `WidgetWithDraw`), and the widgets it renders are drawn over it
    /// in the order of their keys. Everything that a widget draws is cut off
    /// by the boundary of its parent, and so by the boundaries of all its ancestors.
    ///
    /// The widgets are drawn where the layout has put them, so the styles
    /// and the layout should be up to date (see `update_styles` and `update_layout`).
    /// A widget that is not in the layout is not drawn, as well as the widgets
    /// in a `Window` inside this window.
    ///
    /// Returns an error if there is no such widget or if it's not a `Window`.
    pub fn draw_window(
        &mut self,
        system: &mut System,
        window: WidgetId,
        pixmap: &mut Pixmap,
    ) -> anyhow::Result<()> {
        let node = self.node(window)?;
        if node.layout.window != Some(window) {
            bail!("widget {window} is not a Window");
        }
        let background = node
            .style
            .as_ref()
            .and_then(|style| style.container())
            .and_then(|container| container.background.clone());
        pixmap.fill(WINDOW_BASE_COLOR);
        // A color takes the whole pixmap instead of the rect of the window.
        let is_background_drawn = if let Some(Background::Color(color)) = background {
            fill_pixmap(pixmap, color);
            true
        } else {
            false
        };

        let pixmap_rect = Rect::from_pos_size(
            Point::default(),
            Size::new(
                (pixmap.width() as i32).ppx(),
                (pixmap.height() as i32).ppx(),
            ),
        );
        let mut ime_cursor_area = None;
        let mut stack = vec![Pending {
            id: window,
            parent_origin: Point::default(),
            clip: pixmap_rect,
            mask: None,
        }];
        while let Some(pending) = stack.pop() {
            let Some(node) = self.nodes.get_mut(&pending.id) else {
                continue;
            };
            if pending.id != window && node.layout.window == Some(pending.id) {
                // It's drawn in its own OS window.
                continue;
            }
            let (Some(geometry), Some(style)) = (node.layout.geometry(), &node.style) else {
                continue;
            };
            if geometry.clip.is_empty() {
                continue;
            }
            let origin = pending.parent_origin + geometry.origin;
            let inherited = Arc::clone(style.inherited());
            let container = style.container().cloned();

            let mut painter = Painter::new(pixmap, origin, pending.mask.as_deref());
            if let Some(container) = &container {
                let background = if pending.id == window && is_background_drawn {
                    None
                } else {
                    container.background.as_ref()
                };
                painter.fill_and_stroke_rounded_rect(
                    Rect::from_pos_size(Point::default(), geometry.size),
                    &container.border,
                    background,
                );
            }
            if let Some(widget) = node.widget.as_widget_with_draw() {
                let mut ctx = DrawContext::new(painter, system, &inherited, geometry.size);
                if let Err(error) = widget.draw(&mut ctx) {
                    warn!(id = %pending.id, "failed to draw a widget: {error:#}");
                }
                if let Some(area) = ctx.ime_cursor_area() {
                    let top_left = origin + area.top_left();
                    ime_cursor_area = Some(Rect::from_pos_size(top_left, area.size()));
                }
            }

            if node.children.is_empty() {
                continue;
            }
            let rect = Rect::from_pos_size(origin, geometry.size);
            let clip = pending.clip.intersect(rect);
            if clip.is_empty() {
                continue;
            }
            let mask = if clip == pending.clip {
                pending.mask
            } else if clip.intersect(pixmap_rect) == pixmap_rect {
                None
            } else {
                let Some(mask) = clip_mask(pixmap.width(), pixmap.height(), clip) else {
                    warn!(id = %pending.id, "failed to create a mask for {clip:?}");
                    continue;
                };
                Some(Rc::new(mask))
            };
            // The widget that is drawn first is the last in the stack.
            for child in node.children.values().rev() {
                stack.push(Pending {
                    id: *child,
                    parent_origin: origin,
                    clip,
                    mask: mask.clone(),
                });
            }
        }
        if ime_cursor_area.is_some() || self.focus.contains_key(&window) {
            let state = self.focus.entry(window).or_default();
            state.set_ime_cursor_area(ime_cursor_area);
        }
        Ok(())
    }
}

/// Draws `color` over the whole pixmap.
fn fill_pixmap(pixmap: &mut Pixmap, color: Color) {
    let Some(rect) =
        tiny_skia::Rect::from_xywh(0.0, 0.0, pixmap.width() as f32, pixmap.height() as f32)
    else {
        return;
    };
    let paint = Paint {
        shader: Shader::SolidColor(color),
        ..Paint::default()
    };
    pixmap.fill_rect(rect, &paint, Transform::default(), None);
}
