//! Drawing of widgets into the pixmap of a window.
//!
//! All coordinates and sizes are in physical pixels.

use {
    crate::{
        layout::container::content_rect,
        style::{
            WidgetStyle,
            computed::Border,
            values::{Background, RelativePoint},
        },
        system::System,
        types::{Point, Rect, Size},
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
    pub(crate) fn new(pixmap: &'a mut Pixmap, top_left: Point, mask: Option<&'a Mask>) -> Self {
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
    ///
    /// The sides of the border can have different widths and colors, and the corners
    /// can have different radii. Sides of different colors meet at the line between
    /// the outer and the inner corner of the border.
    pub fn fill_and_stroke_rounded_rect(
        &mut self,
        rect: Rect,
        border: &Border,
        background: Option<&Background>,
    ) {
        if rect.is_empty() {
            return;
        }
        if !border.is_uniform() {
            self.fill_and_stroke_sides(rect, border, background);
            return;
        }
        let width = border.width.top.to_i32() as f32;
        let radius = border.radius.top_left.to_i32() as f32;
        let Some(path) = rounded_rect_path(rect, radius, width) else {
            warn!("failed to create path for rect: {rect:?}");
            return;
        };
        if let Some(background) = background {
            self.fill_background(&path, rect, background);
        }
        if width > 0.0 {
            self.pixmap.stroke_path(
                &path,
                &Paint {
                    shader: Shader::SolidColor(border.color.top),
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

    /// Fills `path` with the background of a widget that takes `rect`.
    fn fill_background(&mut self, path: &Path, rect: Rect, background: &Background) {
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
            path,
            &Paint {
                shader,
                ..Paint::default()
            },
            FillRule::default(),
            self.transform,
            self.mask,
        );
    }

    /// Draws the background and the border of a widget that takes `rect`
    /// if the sides or the corners of the border are not the same
    /// (see `fill_and_stroke_rounded_rect`).
    ///
    /// The border is the area between the outer boundary of the widget
    /// and that boundary moved inside by the widths of the sides.
    fn fill_and_stroke_sides(
        &mut self,
        rect: Rect,
        border: &Border,
        background: Option<&Background>,
    ) {
        let outer = BoxShape::new(rect, border);
        let widths = border.width.to_array().map(|width| width.to_i32() as f32);
        if let Some(background) = background {
            // The shape is empty if the border takes the whole rect.
            let path = outer.inset(widths.map(|width| width / 2.0)).path();
            if let Some(path) = path {
                self.fill_background(&path, rect, background);
            }
        }
        if border.is_empty() {
            return;
        }
        let inner = outer.inset(widths);
        let mut builder = PathBuilder::new();
        outer.add_to(&mut builder);
        if !inner.is_empty() {
            inner.add_to(&mut builder);
        }
        let Some(ring) = builder.finish() else {
            warn!("failed to create path for rect: {rect:?}");
            return;
        };
        let colors = border.color.to_array();
        let mut visible = (0..4).filter(|side| widths[*side] > 0.0);
        let first = visible.next();
        let is_one_color = visible.all(|side| Some(colors[side]) == first.map(|side| colors[side]));
        if let (true, Some(first)) = (is_one_color, first) {
            self.fill_ring(&ring, colors[first], self.mask);
            return;
        }
        // Each side is drawn through a mask of its part of the border: the sides meet
        // at the line between the outer and the inner corner. The lines are moved
        // towards the left and the right side by a part of a pixel, so that a pixel
        // whose centre is on the line (e.g. the corner of a border of 1 pixel)
        // always belongs to the top or the bottom side.
        const CORNER_SHIFT: f32 = 0.25;
        let shifted = |corners: [(f32, f32); 4]| {
            let [top_left, top_right, bottom_right, bottom_left] = corners;
            [
                (top_left.0 - CORNER_SHIFT, top_left.1),
                (top_right.0 + CORNER_SHIFT, top_right.1),
                (bottom_right.0 + CORNER_SHIFT, bottom_right.1),
                (bottom_left.0 - CORNER_SHIFT, bottom_left.1),
            ]
        };
        let outer_corners = shifted(outer.corners());
        let inner_corners = shifted(inner.corners());
        for side in 0..4 {
            if widths[side] <= 0.0 {
                continue;
            }
            let next = (side + 1) % 4;
            let mut builder = PathBuilder::new();
            builder.move_to(outer_corners[side].0, outer_corners[side].1);
            builder.line_to(outer_corners[next].0, outer_corners[next].1);
            builder.line_to(inner_corners[next].0, inner_corners[next].1);
            builder.line_to(inner_corners[side].0, inner_corners[side].1);
            builder.close();
            let Some(part) = builder.finish() else {
                continue;
            };
            let mask = match self.mask {
                Some(mask) => {
                    let mut mask = mask.clone();
                    mask.intersect_path(&part, FillRule::default(), false, self.transform);
                    Some(mask)
                }
                None => {
                    let mask = Mask::new(self.pixmap.width(), self.pixmap.height());
                    mask.map(|mut mask| {
                        mask.fill_path(&part, FillRule::default(), false, self.transform);
                        mask
                    })
                }
            };
            let Some(mask) = mask else {
                warn!("failed to create a mask for a side of a border");
                continue;
            };
            self.fill_ring(&ring, colors[side], Some(&mask));
        }
    }

    /// Fills the area between the contours of `ring` with `color`.
    fn fill_ring(&mut self, ring: &Path, color: Color, mask: Option<&Mask>) {
        self.pixmap.fill_path(
            ring,
            &Paint {
                shader: Shader::SolidColor(color),
                ..Paint::default()
            },
            FillRule::EvenOdd,
            self.transform,
            mask,
        );
    }
}

/// A rect with rounded corners. The horizontal and the vertical radius of a corner
/// can be different.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxShape {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    /// The horizontal and the vertical radii of the corners: top left, top right,
    /// bottom right, bottom left. Both are zero if the corner is square.
    radii: [(f32, f32); 4],
}

impl BoxShape {
    /// The outer boundary of a widget that takes `rect` and has this border.
    /// A corner whose radius is larger than a half of the rect is square.
    fn new(rect: Rect, border: &Border) -> Self {
        let size_x = rect.size_x().to_i32() as f32;
        let size_y = rect.size_y().to_i32() as f32;
        let radius = &border.radius;
        let radii = [
            radius.top_left,
            radius.top_right,
            radius.bottom_right,
            radius.bottom_left,
        ];
        let radii = radii.map(|radius| {
            let radius = radius.to_i32() as f32;
            if radius > size_x / 2.0 || radius > size_y / 2.0 {
                (0.0, 0.0)
            } else {
                (radius, radius)
            }
        });
        let left = rect.left().to_i32() as f32;
        let top = rect.top().to_i32() as f32;
        Self {
            left,
            top,
            right: left + size_x,
            bottom: top + size_y,
            radii,
        }
    }

    /// Returns the shape with its sides moved inside by `insets`: top, right, bottom, left.
    /// The radii are reduced by the same amounts. A corner whose radius is used up
    /// horizontally or vertically is square.
    fn inset(&self, insets: [f32; 4]) -> Self {
        let [top, right, bottom, left] = insets;
        // The insets next to each corner: the horizontal one and the vertical one.
        let next_to = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let mut radii = self.radii;
        for (radius, (x, y)) in radii.iter_mut().zip(next_to) {
            let reduced = (radius.0 - x, radius.1 - y);
            *radius = if reduced.0 > 0.0 && reduced.1 > 0.0 {
                reduced
            } else {
                (0.0, 0.0)
            };
        }
        Self {
            left: self.left + left,
            top: self.top + top,
            right: self.right - right,
            bottom: self.bottom - bottom,
            radii,
        }
    }

    fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// The corners of the rect: top left, top right, bottom right, bottom left.
    fn corners(&self) -> [(f32, f32); 4] {
        [
            (self.left, self.top),
            (self.right, self.top),
            (self.right, self.bottom),
            (self.left, self.bottom),
        ]
    }

    /// Adds the boundary of the shape to a path as a closed contour.
    fn add_to(&self, builder: &mut PathBuilder) {
        let Self {
            left,
            top,
            right,
            bottom,
            radii,
        } = *self;
        let [top_left, top_right, bottom_right, bottom_left] = radii;
        builder.move_to(left + top_left.0, top);
        builder.line_to(right - top_right.0, top);
        rounded_line_in_square_corner(builder, right, top, right, top + top_right.1);
        builder.line_to(right, bottom - bottom_right.1);
        rounded_line_in_square_corner(builder, right, bottom, right - bottom_right.0, bottom);
        builder.line_to(left + bottom_left.0, bottom);
        rounded_line_in_square_corner(builder, left, bottom, left, bottom - bottom_left.1);
        builder.line_to(left, top + top_left.1);
        rounded_line_in_square_corner(builder, left, top, left + top_left.0, top);
        builder.close();
    }

    /// Returns the boundary of the shape. `None` if the shape is empty.
    fn path(&self) -> Option<Path> {
        if self.is_empty() {
            return None;
        }
        let mut builder = PathBuilder::new();
        self.add_to(&mut builder);
        builder.finish()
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
