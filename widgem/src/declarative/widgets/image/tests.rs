use {super::*, crate::declarative::widgets::Text};

#[test]
fn new() {
    assert_eq!(Image::new("icon.png").source(), "icon.png");
}

#[test]
fn is_atomic() {
    let image = Image::new("icon.png");
    assert!(!image.can_render());
    let error = image.render(&mut RenderContext::new()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Image is an atomic widget and cannot be rendered"
    );
}

#[test]
fn update_overwrites_source() {
    let mut image = Image::new("old.png");
    image.update(Image::new("new.png").boxed()).unwrap();
    assert_eq!(image.source(), "new.png");
}

#[test]
fn update_rejects_other_type() {
    let mut image = Image::new("old.png");
    let rejected = image.update(Text::new("text").boxed()).unwrap_err();
    assert_eq!(image.source(), "old.png");
    assert_eq!(rejected.downcast_ref::<Text>().unwrap().text(), "text");
}

#[test]
fn clone_box() {
    let copy = Image::new("icon.png").clone_box();
    assert_eq!(copy.downcast_ref::<Image>().unwrap().source(), "icon.png");
}
