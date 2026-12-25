//! Drawing of the widgets of a window.

use {
    crate::{
        declarative::{
            draw::{DrawContext, Painter, clip_mask},
            style::values::Background,
            system::System,
            tree::{Tree, WidgetId},
            ui::{layout::Layout, style::Styles},
        },
        types::{Point, PpxSuffix, Rect, Size},
    },
    anyhow::bail,
    std::rc::Rc,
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

/// Draws a `Window` and the widgets in it into `pixmap`, which has
/// the top left corner of the window in its top left corner.
///
/// The whole pixmap is filled first: with the background of the window
/// if it's a color, over white. Then each widget draws its background
/// and its border (if it can contain other widgets) and its own content
/// (see `WidgetWithDraw`), and the widgets it builds are drawn over it
/// in the order of their keys. Everything that a widget draws is cut off
/// by the boundary of its parent, and so by the boundaries of all its ancestors.
/// A parent can show a smaller part of a widget (see `ArrangeContext::set_clip`):
/// then the widget and the widgets it builds are cut off by that part as well.
///
/// The widgets are drawn where the layout has put them, so the styles
/// and the layout should be up to date (see `Ui::update_styles` and `Ui::update_layout`).
/// A widget that is not in the layout is not drawn, as well as the widgets
/// in a `Window` inside this window.
///
/// Returns where the input method should show its window, in the coordinates
/// of the window, if a widget has reported that (see `DrawContext::set_ime_cursor_area`).
/// Returns an error if there is no such widget or if it's not a `Window`.
pub(super) fn draw_window(
    tree: &Tree,
    styles: &Styles,
    layout: &Layout,
    system: &mut System,
    window: WidgetId,
    pixmap: &mut Pixmap,
) -> anyhow::Result<Option<Rect>> {
    if !tree.node(window)?.is_window() {
        bail!("widget {window} is not a Window");
    }
    let background = styles
        .container(window)
        .ok()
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
        let Some(node) = tree.get(pending.id) else {
            continue;
        };
        if pending.id != window && node.is_window() {
            // It's drawn in its own OS window.
            continue;
        }
        let Some(geometry) = layout.geometry(pending.id) else {
            continue;
        };
        let geometry = *geometry;
        // A widget without a style is not in the layout.
        let Some(style) = styles.widget_style(pending.id) else {
            continue;
        };
        if geometry.clip.is_empty() {
            continue;
        }
        let origin = pending.parent_origin + geometry.origin;
        let rect = Rect::from_pos_size(origin, geometry.size);
        // The parent can show a smaller part of the widget than its own boundary
        // leaves (see `ArrangeContext::set_clip`). Then the widget and the widgets
        // it contains are cut off by that part.
        let shown = geometry
            .clip
            .translate(pending.parent_origin)
            .intersect(pending.clip);
        let (own_clip, own_mask) = if shown == rect.intersect(pending.clip) {
            (pending.clip, pending.mask)
        } else {
            let Ok(mask) = narrowed_mask(pixmap, pixmap_rect, shown, &pending) else {
                continue;
            };
            (shown, mask)
        };

        let mut painter = Painter::new(pixmap, origin, own_mask.as_deref());
        if let Ok(container) = styles.container(pending.id) {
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
        if let Some(widget) = node.widget().as_widget_with_draw() {
            let mut ctx = DrawContext::new(painter, system, style, geometry.size);
            if let Err(error) = widget.draw(&mut ctx) {
                warn!(id = %pending.id, "failed to draw a widget: {error:#}");
            }
            if let Some(area) = ctx.ime_cursor_area() {
                let top_left = origin + area.top_left();
                ime_cursor_area = Some(Rect::from_pos_size(top_left, area.size()));
            }
        }

        if node.children().is_empty() {
            continue;
        }
        let own = Pending {
            id: pending.id,
            parent_origin: pending.parent_origin,
            clip: own_clip,
            mask: own_mask,
        };
        let clip = own.clip.intersect(rect);
        let Ok(mask) = narrowed_mask(pixmap, pixmap_rect, clip, &own) else {
            continue;
        };
        // The widget that is drawn first is the last in the stack.
        for child in node.children().values().rev() {
            stack.push(Pending {
                id: *child,
                parent_origin: origin,
                clip,
                mask: mask.clone(),
            });
        }
    }
    Ok(ime_cursor_area)
}

/// Returns the mask of `clip`, which is a part of the clip of `pending`.
/// It's `None` if `clip` contains the whole pixmap, which has the rect `pixmap_rect`.
///
/// Returns an error if nothing can be drawn: `clip` is empty or the mask
/// cannot be created (which is logged as a warning).
fn narrowed_mask(
    pixmap: &Pixmap,
    pixmap_rect: Rect,
    clip: Rect,
    pending: &Pending,
) -> Result<Option<Rc<Mask>>, ()> {
    if clip.is_empty() {
        return Err(());
    }
    if clip == pending.clip {
        return Ok(pending.mask.clone());
    }
    if clip.intersect(pixmap_rect) == pixmap_rect {
        return Ok(None);
    }
    let Some(mask) = clip_mask(pixmap.width(), pixmap.height(), clip) else {
        warn!(id = %pending.id, "failed to create a mask for {clip:?}");
        return Err(());
    };
    Ok(Some(Rc::new(mask)))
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
