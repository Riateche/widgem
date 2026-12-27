use {super::*, crate::types::LpxSuffix};

#[test]
fn length_resolves_px_and_em() {
    let font_size = 10.0.lpx();
    assert_eq!(Length::Px(3.0.lpx()).resolve(font_size), 3.0.lpx());
    assert_eq!(Length::Em(1.5.em()).resolve(font_size), 15.0.lpx());
    assert_eq!(Length::ZERO.resolve(font_size), 0.0.lpx());
}

#[test]
fn line_height_resolves_relative_to_font_size() {
    let font_size = 10.0.lpx();
    assert_eq!(LineHeight::Normal.resolve(font_size), 12.0.lpx());
    assert_eq!(LineHeight::Number(2.0).resolve(font_size), 20.0.lpx());
    assert_eq!(
        LineHeight::Length(Length::Px(18.0.lpx())).resolve(font_size),
        18.0.lpx()
    );
    assert_eq!(
        LineHeight::Length(Length::Em(1.5.em())).resolve(font_size),
        15.0.lpx()
    );
}

#[test]
fn length_from_logical_pixels() {
    assert_eq!(Length::from(2.5.lpx()), Length::Px(2.5.lpx()));
    assert_eq!(Length::from(3.lpx()), Length::Px(3.0.lpx()));
}

#[test]
fn background_from_color() {
    assert_eq!(
        Background::from(Color::BLACK),
        Background::Color(Color::BLACK)
    );
}

#[test]
fn em_suffix() {
    assert_eq!(1.5.em(), Em::new(1.5));
    assert_eq!(2.em(), Em::new(2.0));
    assert_eq!((-1).em().to_f32(), -1.0);
    assert_eq!(Em::default(), 0.em());
    assert!(1.em() < 1.5.em());
}

#[test]
fn length_from_em() {
    assert_eq!(Length::from(1.5.em()), Length::Em(Em::new(1.5)));
    assert_eq!(Length::from(2.em()).resolve(10.lpx()), 20.lpx());
}
