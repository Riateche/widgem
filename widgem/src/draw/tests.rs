use {
    super::*,
    crate::{
        style::{
            computed::{Corners, Sides},
            values::LinearGradient,
        },
        types::{PhysicalPixels, PpxSuffix},
    },
    std::{
        fs,
        path::{Path, PathBuf},
    },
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
    Border::uniform(
        PhysicalPixels::from_i32(width),
        color,
        PhysicalPixels::from_i32(radius),
    )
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

/// A border with the widths of the sides (top, right, bottom, left) and one color.
fn border_with_widths(widths: [i32; 4], color: Color) -> Border {
    let [top, right, bottom, left] = widths.map(PhysicalPixels::from_i32);
    Border {
        width: Sides {
            top,
            right,
            bottom,
            left,
        },
        ..border(0, color, 0)
    }
}

#[test]
fn side_without_border_is_open() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(2, 2), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 12, 10),
        &border_with_widths([2, 2, 0, 2], color(RED)),
        Some(&Background::Color(color(GREEN))),
    );
    // The top, the left and the right side, down to the bottom of the rect.
    for (x, y) in [
        (8, 2),
        (8, 3),
        (2, 7),
        (3, 7),
        (12, 7),
        (13, 7),
        (2, 2),
        (13, 2),
        (2, 11),
        (3, 11),
        (12, 11),
        (13, 11),
    ] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    // The background reaches the bottom of the rect.
    for (x, y) in [(4, 4), (11, 4), (8, 7), (4, 11), (8, 11), (11, 11)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
    for (x, y) in [(1, 7), (14, 7), (8, 1), (8, 12), (2, 12), (13, 12)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
}

#[test]
fn sides_have_their_widths() {
    let mut pixmap = pixmap(20, 20);
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 20, 20),
        &border_with_widths([1, 2, 3, 4], color(RED)),
        Some(&Background::Color(color(GREEN))),
    );
    for (x, y) in [
        (10, 0),
        (18, 10),
        (19, 10),
        (10, 17),
        (10, 19),
        (0, 10),
        (3, 10),
    ] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    for (x, y) in [(10, 1), (17, 10), (10, 16), (4, 10), (4, 1), (17, 16)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
}

#[test]
fn sides_of_different_colors_meet_at_corner() {
    let mut pixmap = pixmap(20, 20);
    let border = Border {
        color: Sides {
            top: color(RED),
            right: color(GREEN),
            bottom: color(GREEN),
            left: color(BLUE),
        },
        ..border_with_widths([4, 0, 0, 4], color(RED))
    };
    Painter::new(&mut pixmap, point(2, 2), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 14, 14),
        &border,
        None,
    );
    // The top side, including its part of the corner.
    for (x, y) in [(10, 2), (10, 5), (15, 3), (5, 2), (5, 3), (4, 2)] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    // The left side, including its part of the corner.
    for (x, y) in [(2, 10), (5, 10), (3, 15), (2, 5), (3, 5), (2, 4)] {
        assert_eq!(pixel(&pixmap, x, y), BLUE, "{x},{y}");
    }
    for (x, y) in [(6, 6), (10, 10), (15, 15), (16, 3), (3, 16), (1, 1)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
}

#[test]
fn corner_of_thin_border_belongs_to_top_or_bottom_side() {
    let mut pixmap = pixmap(10, 10);
    let border = Border {
        color: Sides {
            top: color(RED),
            right: color(BLUE),
            bottom: color(GREEN),
            left: color(BLUE),
        },
        ..border(1, color(RED), 0)
    };
    Painter::new(&mut pixmap, point(1, 1), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 8, 8),
        &border,
        None,
    );
    for x in 1..9 {
        assert_eq!(pixel(&pixmap, x, 1), RED, "{x}");
        assert_eq!(pixel(&pixmap, x, 8), GREEN, "{x}");
    }
    for y in 2..8 {
        assert_eq!(pixel(&pixmap, 1, y), BLUE, "{y}");
        assert_eq!(pixel(&pixmap, 8, y), BLUE, "{y}");
    }
}

#[test]
fn each_corner_has_its_radius() {
    let mut pixmap = pixmap(30, 20);
    let border = Border {
        radius: Corners {
            top_left: PhysicalPixels::from_i32(6),
            top_right: PhysicalPixels::from_i32(6),
            bottom_right: PhysicalPixels::ZERO,
            bottom_left: PhysicalPixels::ZERO,
        },
        ..border(1, color(RED), 0)
    };
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 30, 20),
        &border,
        Some(&Background::Color(color(GREEN))),
    );
    // The top corners are round, the bottom corners are square.
    assert_eq!(pixel(&pixmap, 0, 0), WHITE);
    assert_eq!(pixel(&pixmap, 29, 0), WHITE);
    assert_eq!(pixel(&pixmap, 0, 19), RED);
    assert_eq!(pixel(&pixmap, 29, 19), RED);
    for (x, y) in [(15, 0), (0, 10), (29, 10), (15, 19)] {
        assert_eq!(pixel(&pixmap, x, y), RED, "{x},{y}");
    }
    for (x, y) in [(15, 10), (1, 18), (28, 18), (4, 4), (25, 4)] {
        assert_eq!(pixel(&pixmap, x, y), GREEN, "{x},{y}");
    }
}

#[test]
fn radius_of_open_corner_rounds_background() {
    let mut pixmap = pixmap(20, 20);
    let border = Border {
        radius: Corners::all(PhysicalPixels::from_i32(6)),
        ..border_with_widths([0, 0, 2, 0], color(RED))
    };
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 20, 20),
        &border,
        Some(&Background::Color(color(GREEN))),
    );
    for (x, y) in [(0, 0), (19, 0), (0, 19), (19, 19)] {
        assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
    }
    assert_eq!(pixel(&pixmap, 10, 0), GREEN);
    assert_eq!(pixel(&pixmap, 0, 10), GREEN);
    assert_eq!(pixel(&pixmap, 10, 17), GREEN);
    assert_eq!(pixel(&pixmap, 10, 18), RED);
    assert_eq!(pixel(&pixmap, 10, 19), RED);
}

#[test]
fn border_that_takes_whole_rect_has_no_background() {
    let mut pixmap = pixmap(10, 10);
    Painter::new(&mut pixmap, point(0, 0), None).fill_and_stroke_rounded_rect(
        rect(0, 0, 10, 4),
        &border_with_widths([3, 0, 5, 0], color(RED)),
        Some(&Background::Color(color(GREEN))),
    );
    for y in 0..4 {
        assert_eq!(pixel(&pixmap, 5, y), RED, "{y}");
    }
    assert_eq!(pixel(&pixmap, 5, 4), WHITE);
}

#[test]
fn mask_cuts_off_border_with_different_sides() {
    let mask = clip_mask(20, 20, rect(0, 0, 10, 10)).unwrap();
    let two_colors = Border {
        color: Sides {
            top: color(RED),
            right: color(BLUE),
            bottom: color(RED),
            left: color(BLUE),
        },
        ..border(2, color(RED), 0)
    };
    for border in [border_with_widths([2, 2, 0, 2], color(RED)), two_colors] {
        let mut pixmap = pixmap(20, 20);
        Painter::new(&mut pixmap, point(0, 0), Some(&mask)).fill_and_stroke_rounded_rect(
            rect(0, 0, 20, 20),
            &border,
            Some(&Background::Color(color(GREEN))),
        );
        assert_eq!(pixel(&pixmap, 5, 0), RED);
        assert_eq!(pixel(&pixmap, 5, 5), GREEN);
        assert_ne!(pixel(&pixmap, 0, 5), GREEN);
        assert_ne!(pixel(&pixmap, 0, 5), WHITE);
        for (x, y) in [(10, 0), (10, 5), (5, 10), (19, 5), (5, 19), (19, 19)] {
            assert_eq!(pixel(&pixmap, x, y), WHITE, "{x},{y}");
        }
    }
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

// Snapshots.

/// Color of the borders in the snapshots.
const DARK: [u8; 4] = [32, 74, 135, 255];
/// Color of the backgrounds in the snapshots.
const LIGHT: [u8; 4] = [252, 207, 110, 255];

/// Size of a cell of a snapshot.
const CELL_WIDTH: u32 = 64;
const CELL_HEIGHT: u32 = 48;
/// Distance between the edges of a cell and the shape in it.
const CELL_MARGIN: u32 = 8;

/// Returns the path to the snapshot file with the specified name and extension.
fn snapshot_path(name: &str, extension: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/draw/snapshots")
        .join(format!("{name}.{extension}"))
}

/// Checks that `pixmap` is the same as the snapshot `{name}.png` in `src/draw/snapshots`.
///
/// If the snapshot is missing or different, saves `pixmap` as `{name}.new.png` in the same
/// directory and fails. To confirm the new drawing, rename that file to `{name}.png`.
///
/// The pixmap must be opaque: translucent pixels are not saved exactly.
#[track_caller]
fn assert_snapshot(name: &str, pixmap: &Pixmap) {
    let confirmed = snapshot_path(name, "png");
    let unconfirmed = snapshot_path(name, "new.png");
    let is_same = if confirmed.exists() {
        let old = Pixmap::load_png(&confirmed).unwrap();
        old.width() == pixmap.width()
            && old.height() == pixmap.height()
            && old.data() == pixmap.data()
    } else {
        false
    };
    if is_same {
        if unconfirmed.exists() {
            fs::remove_file(&unconfirmed).unwrap();
        }
        return;
    }
    fs::create_dir_all(unconfirmed.parent().unwrap()).unwrap();
    pixmap.save_png(&unconfirmed).unwrap();
    if confirmed.exists() {
        panic!(
            "drawing doesn't match {}; new drawing is saved to {}",
            confirmed.display(),
            unconfirmed.display()
        );
    } else {
        panic!(
            "no snapshot {}; new drawing is saved to {}",
            confirmed.display(),
            unconfirmed.display()
        );
    }
}

/// Draws each border and background in its own cell of a white pixmap,
/// in rows of `columns` cells.
fn draw_cells(columns: u32, cells: &[(Border, Option<Background>)]) -> Pixmap {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut pixmap = pixmap(columns * CELL_WIDTH, rows * CELL_HEIGHT);
    let shape = rect(
        0,
        0,
        (CELL_WIDTH - 2 * CELL_MARGIN) as i32,
        (CELL_HEIGHT - 2 * CELL_MARGIN) as i32,
    );
    for (index, (border, background)) in cells.iter().enumerate() {
        let index = index as u32;
        let top_left = point(
            (index % columns * CELL_WIDTH + CELL_MARGIN) as i32,
            (index / columns * CELL_HEIGHT + CELL_MARGIN) as i32,
        );
        Painter::new(&mut pixmap, top_left, None).fill_and_stroke_rounded_rect(
            shape,
            border,
            background.as_ref(),
        );
    }
    pixmap
}

fn light() -> Option<Background> {
    Some(Background::Color(color(LIGHT)))
}

fn vertical_gradient() -> Option<Background> {
    Some(Background::LinearGradient(LinearGradient {
        start: RelativePoint::new(0.0, 0.0),
        end: RelativePoint::new(0.0, 1.0),
        stops: vec![
            GradientStop::new(0.0, color(WHITE)),
            GradientStop::new(1.0, color(LIGHT)),
        ],
    }))
}

/// Widths of the borders in the snapshots.
const WIDTHS: [i32; 5] = [1, 2, 3, 5, 8];
/// Radii of the borders in the snapshots.
const RADII: [i32; 5] = [0, 2, 4, 8, 16];

#[test]
fn snapshot_of_border_widths() {
    // Borders of each width without a radius, then with a radius.
    let cells: Vec<_> = [0, 8]
        .into_iter()
        .flat_map(|radius| WIDTHS.map(|width| (border(width, color(DARK), radius), None)))
        .collect();
    assert_snapshot("border_widths", &draw_cells(5, &cells));
}

#[test]
fn snapshot_of_border_radii() {
    // Thin borders of each radius, then thick borders.
    let cells: Vec<_> = [1, 4]
        .into_iter()
        .flat_map(|width| RADII.map(|radius| (border(width, color(DARK), radius), None)))
        .collect();
    assert_snapshot("border_radii", &draw_cells(5, &cells));
}

#[test]
fn snapshot_of_fill_without_border() {
    // A color with each radius, then a gradient.
    let cells: Vec<_> = [light(), vertical_gradient()]
        .into_iter()
        .flat_map(|background| {
            RADII.map(|radius| (border(0, color(DARK), radius), background.clone()))
        })
        .collect();
    assert_snapshot("fill_without_border", &draw_cells(5, &cells));
}

#[test]
fn snapshot_of_fill_with_border() {
    // A color and each width without a radius and with a radius, then a gradient.
    let cells: Vec<_> = [(light(), 0), (light(), 8), (vertical_gradient(), 8)]
        .into_iter()
        .flat_map(|(background, radius)| {
            WIDTHS.map(|width| (border(width, color(DARK), radius), background.clone()))
        })
        .collect();
    assert_snapshot("fill_with_border", &draw_cells(5, &cells));
}

#[test]
fn snapshot_of_border_with_different_sides() {
    let radius = |top: i32, bottom: i32| Corners {
        top_left: PhysicalPixels::from_i32(top),
        top_right: PhysicalPixels::from_i32(top),
        bottom_right: PhysicalPixels::from_i32(bottom),
        bottom_left: PhysicalPixels::from_i32(bottom),
    };
    let colors = Sides {
        top: color(RED),
        right: color(DARK),
        bottom: color(GREEN),
        left: color(BLUE),
    };
    let borders = [
        // Without the bottom side.
        border_with_widths([1, 1, 0, 1], color(DARK)),
        // Only the bottom side.
        border_with_widths([0, 0, 3, 0], color(DARK)),
        // Sides of different widths.
        border_with_widths([1, 3, 5, 8], color(DARK)),
        // Sides of different colors.
        Border {
            color: colors,
            ..border(5, color(DARK), 0)
        },
        // Sides of different widths and colors.
        Border {
            color: colors,
            ..border_with_widths([2, 4, 6, 8], color(DARK))
        },
        // Round corners at the top.
        Border {
            radius: radius(8, 0),
            ..border(1, color(DARK), 0)
        },
        // Round corners at the top, without the bottom side.
        Border {
            radius: radius(8, 0),
            ..border_with_widths([1, 1, 0, 1], color(DARK))
        },
        // Round corners at the bottom, sides of different widths.
        Border {
            radius: radius(0, 12),
            ..border_with_widths([1, 3, 5, 3], color(DARK))
        },
        // Round corners, sides of different colors.
        Border {
            color: colors,
            radius: Corners::all(PhysicalPixels::from_i32(12)),
            ..border(4, color(DARK), 0)
        },
        // Round corners, sides of different widths and colors.
        Border {
            color: colors,
            radius: Corners::all(PhysicalPixels::from_i32(12)),
            ..border_with_widths([2, 4, 6, 8], color(DARK))
        },
    ];
    // Without a background, then with a background.
    let cells: Vec<_> = [None, light()]
        .into_iter()
        .flat_map(|background| {
            borders
                .iter()
                .map(move |border| (*border, background.clone()))
        })
        .collect();
    assert_snapshot("border_with_different_sides", &draw_cells(5, &cells));
}
