use super::*;

#[test]
fn length_resolves_px_and_em() {
    let font_size = 10.0.lpx();
    assert_eq!(Length::Px(3.0).resolve(font_size), 3.0.lpx());
    assert_eq!(Length::Em(1.5).resolve(font_size), 15.0.lpx());
    assert_eq!(Length::ZERO.resolve(font_size), 0.0.lpx());
}

#[test]
fn line_height_resolves_relative_to_font_size() {
    let font_size = 10.0.lpx();
    assert_eq!(LineHeight::Normal.resolve(font_size), 12.0.lpx());
    assert_eq!(LineHeight::Number(2.0).resolve(font_size), 20.0.lpx());
    assert_eq!(
        LineHeight::Length(Length::Px(18.0)).resolve(font_size),
        18.0.lpx()
    );
    assert_eq!(
        LineHeight::Length(Length::Em(1.5)).resolve(font_size),
        15.0.lpx()
    );
}

#[test]
fn length_from_logical_pixels() {
    assert_eq!(Length::from(2.5.lpx()), Length::Px(2.5));
    assert_eq!(Length::from(3.lpx()), Length::Px(3.0));
}

#[test]
fn background_from_color() {
    assert_eq!(
        Background::from(Color::BLACK),
        Background::Color(Color::BLACK)
    );
}
