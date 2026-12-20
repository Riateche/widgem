use {
    super::*,
    crate::{declarative::style::values::LinearGradient, types::PhysicalPixels},
    tiny_skia::GradientStop,
};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// Creates a white pixmap.
fn pixmap(width: u32, height: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).unwrap();
    pixmap.fill(Color::WHITE);
    pixmap
}

/// Returns the red, green, blue and alpha components of a pixel.
fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let color = pixmap.pixel(x, y).unwrap();
    [color.red(), color.green(), color.blue(), color.alpha()]
}

fn color(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
}

fn point(x: i32, y: i32) -> Point {
    Point::new(x.ppx(), y.ppx())
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::from_xywh(x.ppx(), y.ppx(), width.ppx(), height.ppx())
}

fn border(width: i32, color: Color, radius: i32) -> Border {
    Border {
        width: PhysicalPixels::from_i32(width),
        color,
        radius: PhysicalPixels::from_i32(radius),
    }
}

#[test]
fn fill_rect_is_in_coordinates_of_widget() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(10, 5), None).fill_rect(rect(1, 2, 3, 4), color(RED));
    assert_eq!(pixel(&pixmap, 11, 7), RED);
    assert_eq!(pixel(&pixmap, 13, 10), RED);
    assert_eq!(pixel(&pixmap, 10, 7), WHITE);
    assert_eq!(pixel(&pixmap, 11, 6), WHITE);
    assert_eq!(pixel(&pixmap, 14, 7), WHITE);
    assert_eq!(pixel(&pixmap, 11, 11), WHITE);
}

#[test]
fn empty_rect_is_not_filled() {
    let mut pixmap = pixmap(4, 4);
    let mut painter = Painter::new(&mut pixmap, point(0, 0), None);
    painter.fill_rect(rect(1, 1, 0, 2), color(RED));
    painter.fill_rect(rect(1, 1, -2, 2), color(RED));
    painter.fill_and_stroke_rounded_rect(
        rect(1, 1, 2, 0),
        &border(1, color(RED), 0),
        Some(&Background::Color(color(RED))),
    );
    assert!(pixmap.pixels().iter().all(|pixel| pixel.green() == 255));
}

#[test]
fn mask_cuts_off_everything() {
    let mut pixmap = pixmap(20, 20);
    let mask = clip_mask(20, 20, rect(5, 5, 5, 5)).unwrap();
    let mut image = Pixmap::new(20, 20).unwrap();
    image.fill(color(BLUE));

    let mut painter = Painter::new(&mut pixmap, point(2, 2), Some(&mask));
    painter.fill_rect(rect(0, 0, 5, 20), color(RED));
    painter.fill_and_stroke_rounded_rect(
        rect(5, 0, 5, 20),
        &border(1, color(GREEN), 0),
        Some(&Background::Color(color(GREEN))),
    );
    painter.draw_pixmap(point(10, 0), image.as_ref(), Transform::default());

    // The widget is at 2,2, so the rect takes 2..7, and the mask is 5..10.
    assert_eq!(pixel(&pixmap, 5, 5), RED);
    assert_eq!(pixel(&pixmap, 6, 9), RED);
    assert_eq!(pixel(&pixmap, 7, 5), GREEN);
    assert_eq!(pixel(&pixmap, 9, 9), GREEN);
    for (x, y) in [(4, 5), (5, 4), (10, 5), (5, 10), (12, 12), (15, 7)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
}

#[test]
fn clip_mask_requires_area() {
    assert!(clip_mask(10, 10, rect(0, 0, 0, 5)).is_none());
    assert!(clip_mask(10, 10, Rect::default()).is_none());
    assert!(clip_mask(0, 10, rect(0, 0, 5, 5)).is_none());
    // The part that is outside of the pixmap is ignored.
    assert!(clip_mask(10, 10, rect(-5, -5, 100, 100)).is_some());
}

#[test]
fn pixmap_is_drawn_at_position_with_transform() {
    let mut image = Pixmap::new(2, 2).unwrap();
    image.fill(color(BLUE));

    let mut pixmap = pixmap(20, 20);
    let mut painter = Painter::new(&mut pixmap, point(4, 4), None);
    painter.draw_pixmap(point(1, 2), image.as_ref(), Transform::default());
    assert_eq!(pixel(&pixmap, 5, 6), BLUE);
    assert_eq!(pixel(&pixmap, 6, 7), BLUE);
    assert_eq!(pixel(&pixmap, 4, 6), WHITE);
    assert_eq!(pixel(&pixmap, 7, 6), WHITE);
    assert_eq!(pixel(&pixmap, 5, 8), WHITE);

    let mut pixmap = self::pixmap(20, 20);
    let mut painter = Painter::new(&mut pixmap, point(4, 4), None);
    painter.draw_pixmap(point(0, 0), image.as_ref(), Transform::from_scale(3.0, 3.0));
    assert_eq!(pixel(&pixmap, 4, 4), BLUE);
    assert_eq!(pixel(&pixmap, 9, 9), BLUE);
    assert_eq!(pixel(&pixmap, 10, 9), WHITE);
    assert_eq!(pixel(&pixmap, 9, 10), WHITE);
}

#[test]
fn background_without_border_fills_rect() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(2, 3), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 10, 6),
        &border(0, color(RED), 0),
        Some(&Background::Color(color(GREEN))),
    );
    assert_eq!(pixel(&pixmap, 2, 3), GREEN);
    assert_eq!(pixel(&pixmap, 11, 8), GREEN);
    assert_eq!(pixel(&pixmap, 1, 3), WHITE);
    assert_eq!(pixel(&pixmap, 2, 2), WHITE);
    assert_eq!(pixel(&pixmap, 12, 8), WHITE);
    assert_eq!(pixel(&pixmap, 11, 9), WHITE);
}

#[test]
fn border_is_inside_rect_around_background() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(2, 2), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 12, 10),
        &border(2, color(RED), 0),
        Some(&Background::Color(color(GREEN))),
    );
    // Middles of the sides.
    for (x, y) in [
        (2, 7),
        (3, 7),
        (13, 7),
        (12, 7),
        (8, 2),
        (8, 3),
        (8, 11),
        (8, 10),
    ] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    for (x, y) in [(4, 4), (11, 9), (8, 7)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
    for (x, y) in [(1, 7), (14, 7), (8, 1), (8, 12)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
}

#[test]
fn border_without_background_leaves_inside() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 10, 10),
        &border(1, color(RED), 0),
        None,
    );
    assert_eq!(pixel(&pixmap, 0, 5), RED);
    assert_eq!(pixel(&pixmap, 9, 5), RED);
    assert_eq!(pixel(&pixmap, 5, 5), WHITE);
    assert_eq!(pixel(&pixmap, 1, 5), WHITE);
}

#[test]
fn radius_rounds_corners() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 20, 20),
        &border(2, color(RED), 6),
        Some(&Background::Color(color(GREEN))),
    );
    for (x, y) in [(0, 0), (19, 0), (0, 19), (19, 19)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
    assert_eq!(pixel(&pixmap, 0, 10), RED);
    assert_eq!(pixel(&pixmap, 10, 19), RED);
    assert_eq!(pixel(&pixmap, 10, 10), GREEN);
}

#[test]
fn radius_that_does_not_fit_is_ignored() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 20, 6),
        &border(0, color(RED), 5),
        Some(&Background::Color(color(GREEN))),
    );
    assert_eq!(pixel(&pixmap, 0, 0), GREEN);
    assert_eq!(pixel(&pixmap, 19, 5), GREEN);
}

#[test]
fn gradient_goes_between_relative_points() {
    let gradient = Background::LinearGradient(LinearGradient {
        start: RelativePoint::new(0.0, 0.0),
        end: RelativePoint::new(1.0, 0.0),
        stops: vec![
            GradientStop::new(0.0, color(RED)),
            GradientStop::new(1.0, color(BLUE)),
        ],
    });
    let mut pixmap = pixmap(40, 10);
    Painter::new(&mut pixmap, point(10, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 20, 10),
        &border(0, color(RED), 0),
        Some(&gradient),
    );
    let [red, green, blue, alpha] = pixel(&pixmap, 10, 5);
    assert!(red > 230 && blue < 25, "{red} {blue}");
    assert_eq!((green, alpha), (0, 255));
    let [red, _, blue, _] = pixel(&pixmap, 29, 5);
    assert!(red < 25 && blue > 230, "{red} {blue}");
    let [red, _, blue, _] = pixel(&pixmap, 20, 5);
    assert!(
        (100..156).contains(&red) && (100..156).contains(&blue),
        "{red} {blue}"
    );
    assert_eq!(pixel(&pixmap, 9, 5), WHITE);
    assert_eq!(pixel(&pixmap, 30, 5), WHITE);
}

#[test]
fn pixels_are_converted_for_softbuffer() {
    let src = [0x11, 0x22, 0x33, 0xff, 0xaa, 0xbb, 0xcc, 0xff];
    let mut dest = [0; 2];
    copy_to_softbuffer(&src, &mut dest);
    assert_eq!(dest, [0x0011_2233, 0x00aa_bbcc]);

    // Extra pixels of either side are left alone.
    let mut dest = [7; 3];
    copy_to_softbuffer(&src, &mut dest);
    assert_eq!(dest, [0x0011_2233, 0x00aa_bbcc, 7]);
    let mut dest = [7; 1];
    copy_to_softbuffer(&src, &mut dest);
    assert_eq!(dest, [0x0011_2233]);
}
