//! Drawing of widgets into the pixmap of a window.
//!
//! All coordinates and sizes are in physical pixels.

use {
    crate::{
        declarative::{
            layout::container::content_rect,
            style::{
                WidgetStyle,
                computed::Border,
                values::{Background, RelativePoint},
            },
            system::System,
        },
        types::{Point, PpxSuffix, Rect, Size},
    },
    tiny_skia::{
        Color, FillRule, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
        PixmapRef, Shader, SpreadMode, Stroke, Transform,
    },
    tracing::warn,
};

#[cfg(test)]
mod tests;

/// Widget extension trait of a widget that draws content of its own
/// (e.g. `Text` and `Image`).
///
/// The background and the border of every widget are drawn by the system:
/// a widget doesn't need this trait for them. The content is drawn inside the paddings
/// and the border (see `DrawContext::content_rect`).
///
/// `Widget::as_widget_with_draw` of the widget must return the widget.
/// `#[derive(Widget)]` does it if the struct has
/// the `#[provide_extensions(WidgetWithDraw)]` attribute.
pub trait WidgetWithDraw {
    /// Draws the content of the widget.
    ///
    /// It is called each time the window is drawn, after the layout is calculated.
    /// The widgets that this widget builds are drawn after it, over its content.
    ///
    /// If an error is returned, it is logged as a warning.
    ///
    /// The widget cannot be changed by this. If something has to be kept between calls
    /// (e.g. an image of the content), the widget stores it in a field
    /// with interior mutability.
    fn draw(&self, ctx: &mut DrawContext<'_>) -> anyhow::Result<()>;
}

/// What a widget needs to draw its content. See `WidgetWithDraw::draw`.
pub struct DrawContext<'a> {
    painter: Painter<'a>,
    system: &'a mut System,
    style: WidgetStyle<'a>,
    size: Size,
    ime_cursor_area: Option<Rect>,
}

impl<'a> DrawContext<'a> {
    pub(crate) fn new(
        painter: Painter<'a>,
        system: &'a mut System,
        style: WidgetStyle<'a>,
        size: Size,
    ) -> Self {
        Self {
            painter,
            system,
            style,
            size,
            ime_cursor_area: None,
        }
    }

    /// Draws in the coordinates of the widget.
    pub fn painter(&mut self) -> &mut Painter<'a> {
        &mut self.painter
    }

    /// Global state of the application.
    pub fn system(&mut self) -> &mut System {
        self.system
    }

    /// Style of the widget.
    pub fn style(&self) -> WidgetStyle<'a> {
        self.style
    }

    /// Size of the widget calculated by the layout.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The area of the widget inside its paddings and its border, in the coordinates
    /// of the widget: where the widget draws its content. The paddings are the ones
    /// that are used when there is enough space.
    pub fn content_rect(&self) -> Rect {
        content_rect(self.style.common(), self.size)
    }

    /// Tells the input method where to show its window: next to `area`,
    /// which is in the coordinates of the widget, without covering it.
    ///
    /// A widget that edits a text calls it each time it's drawn while it has
    /// the keyboard focus. The area of the widget that is drawn last is used.
    pub fn set_ime_cursor_area(&mut self, area: Rect) {
        self.ime_cursor_area = Some(area);
    }

    /// Returns the area passed to `set_ime_cursor_area`.
    pub(crate) fn ime_cursor_area(&self) -> Option<Rect> {
        self.ime_cursor_area
    }
}

/// Draws into the pixmap of a window in the coordinates of a widget.
///
/// Everything is cut off by the boundary of the parent of the widget
/// (and by the boundaries of all its ancestors), not by the boundary
/// of the widget itself.
pub struct Painter<'a> {
    pixmap: &'a mut Pixmap,
    /// Not transparent in the part of the pixmap that can be drawn on.
    /// `None` if the whole pixmap can be drawn on.
    mask: Option<&'a Mask>,
    /// Converts the coordinates of the widget to the coordinates of the pixmap.
    transform: Transform,
}

impl<'a> Painter<'a> {
    /// Creates a painter of a widget that has its top left corner at `top_left`
    /// in `pixmap`. If `mask` is specified, only the part of the pixmap where it's
    /// not transparent is drawn on (see `clip_mask`).
    pub fn new(pixmap: &'a mut Pixmap, top_left: Point, mask: Option<&'a Mask>) -> Self {
        Self {
            pixmap,
            mask,
            transform: Transform::from_translate(
                top_left.x().to_i32() as f32,
                top_left.y().to_i32() as f32,
            ),
        }
    }

    /// Draws `pixmap` with its top left corner at `pos`. `transform` is applied
    /// to the pixmap in the coordinates of the widget (e.g. to scale it).
    pub fn draw_pixmap(&mut self, pos: Point, pixmap: PixmapRef<'_>, transform: Transform) {
        self.pixmap.draw_pixmap(
            pos.x().to_i32(),
            pos.y().to_i32(),
            pixmap,
            &PixmapPaint::default(),
            self.transform.pre_concat(transform),
            self.mask,
        );
    }

    /// Fills `rect` with `color`.
    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let Some(rect) = to_tiny_skia_rect(rect) else {
            return;
        };
        self.pixmap.fill_rect(
            rect,
            &Paint {
                shader: Shader::SolidColor(color),
                ..Paint::default()
            },
            self.transform,
            self.mask,
        );
    }

    /// Draws the background and the border of a widget that takes `rect`.
    ///
    /// The border is drawn inside `rect`. The background is not drawn
    /// outside of the middle line of the border.
    pub fn fill_and_stroke_rounded_rect(
        &mut self,
        rect: Rect,
        border: &Border,
        background: Option<&Background>,
    ) {
        if rect.is_empty() {
            return;
        }
        let width = border.width.to_i32() as f32;
        let Some(path) = rounded_rect_path(rect, border.radius.to_i32() as f32, width) else {
            warn!("failed to create path for rect: {rect:?}");
            return;
        };
        if let Some(background) = background {
            let shader = match background {
                Background::Color(color) => Shader::SolidColor(*color),
                Background::LinearGradient(gradient) => LinearGradient::new(
                    relative_pos(&rect, gradient.start),
                    relative_pos(&rect, gradient.end),
                    gradient.stops.clone(),
                    SpreadMode::Pad,
                    Transform::default(),
                )
                .unwrap_or_else(|| {
                    warn!("failed to create gradient");
                    Shader::SolidColor(Color::TRANSPARENT)
                }),
            };
            self.pixmap.fill_path(
                &path,
                &Paint {
                    shader,
                    ..Paint::default()
                },
                FillRule::default(),
                self.transform,
                self.mask,
            );
        }
        if border.width > 0.ppx() {
            self.pixmap.stroke_path(
                &path,
                &Paint {
                    shader: Shader::SolidColor(border.color),
                    ..Paint::default()
                },
                &Stroke {
                    width,
                    ..Stroke::default()
                },
                self.transform,
                self.mask,
            );
        }
    }
}

/// Returns a mask for a pixmap of the specified size that only lets `clip` be drawn on,
/// or `None` if the mask cannot be created: the size or `clip` is empty.
pub(crate) fn clip_mask(width: u32, height: u32, clip: Rect) -> Option<Mask> {
    if clip.is_empty() {
        return None;
    }
    let mut mask = Mask::new(width, height)?;
    let rect = to_tiny_skia_rect(clip)?;
    mask.fill_path(
        &PathBuilder::from_rect(rect),
        FillRule::default(),
        false,
        Transform::default(),
    );
    Some(mask)
}

/// Converts the pixels of a pixmap (`tiny_skia::Pixmap::data`) to the pixels
/// of a `softbuffer` buffer of the same size.
pub(crate) fn copy_to_softbuffer(src: &[u8], dest: &mut [u32]) {
    let (src, _) = src.as_chunks::<4>();
    for (dest, src) in dest.iter_mut().zip(src) {
        // tiny-skia uses an RGBA format, while softbuffer uses XRGB.
        *dest = u32::from_be_bytes(*src) >> 8;
    }
}

fn to_tiny_skia_rect(rect: Rect) -> Option<tiny_skia::Rect> {
    match tiny_skia::Rect::try_from(rect) {
        Ok(rect) => Some(rect),
        Err(error) => {
            warn!("cannot draw: {error:#}");
            None
        }
    }
}

fn relative_pos(rect: &Rect, point: RelativePoint) -> tiny_skia::Point {
    let x = rect.left().to_i32() as f32 + point.x * rect.size_x().to_i32() as f32;
    let y = rect.top().to_i32() as f32 + point.y * rect.size_y().to_i32() as f32;
    tiny_skia::Point::from_xy(x, y)
}

fn rounded_line_in_square_corner(
    path_builder: &mut PathBuilder,
    corner_x: f32,
    corner_y: f32,
    x: f32,
    y: f32,
) {
    path_builder.quad_to(
        corner_x + (x - corner_x) / 4.0,
        corner_y + (y - corner_y) / 4.0,
        x,
        y,
    );
}

/// Returns the middle line of a border of the specified width that is inside `rect`.
fn rounded_rect_path(rect: Rect, mut radius: f32, width: f32) -> Option<Path> {
    let left = rect.left().to_i32() as f32 + width / 2.0;
    let top = rect.top().to_i32() as f32 + width / 2.0;
    // The border cannot be wider than the rect.
    let size_x = (rect.size_x().to_i32() as f32 - width).max(0.0);
    let size_y = (rect.size_y().to_i32() as f32 - width).max(0.0);
    if radius > size_x / 2.0 || radius > size_y / 2.0 {
        radius = 0.0;
    }
    let right = left + size_x;
    let bottom = top + size_y;
    let mut path_builder = PathBuilder::new();
    path_builder.move_to(left + radius, top);
    path_builder.line_to(right - radius, top);
    rounded_line_in_square_corner(&mut path_builder, right, top, right, top + radius);
    path_builder.line_to(right, bottom - radius);
    rounded_line_in_square_corner(&mut path_builder, right, bottom, right - radius, bottom);
    path_builder.line_to(left + radius, bottom);
    rounded_line_in_square_corner(&mut path_builder, left, bottom, left, bottom - radius);
    path_builder.line_to(left, top + radius);
    rounded_line_in_square_corner(&mut path_builder, left, top, left + radius, top);
    path_builder.close();
    path_builder.finish()
}
