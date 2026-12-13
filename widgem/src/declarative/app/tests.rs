use {
    super::*,
    crate::declarative::{
        test_widgets::{Broken, Label, Proxy},
        widgets::{Layout, Text, Window},
    },
};

#[test]
fn new_expands_root() {
    let root = Proxy::new(
        Window::new("window")
            .with_child(
                "content",
                Layout::new()
                    .with_child("label", Label::new("hello").boxed())
                    .unwrap()
                    .boxed(),
            )
            .unwrap()
            .boxed(),
    );
    let app = App::new(root).unwrap();
    let tree = app.tree();
    assert_eq!(tree.len(), 5);
    let path = "/@.content.label@".parse().unwrap();
    assert_eq!(
        tree.widget_at::<Text>(&path).unwrap().text(),
        "hello clicks=0 highlighted=false"
    );
}

#[test]
fn new_with_atomic_root() {
    let app = App::new(Text::new("only")).unwrap();
    assert_eq!(app.tree().dump(), "/ Text { text: \"only\" }\n");
}

#[test]
fn new_tolerates_render_error() {
    // The root renders fine; the widget it renders fails and gets no successor.
    let app = App::new(Proxy::new(Broken.boxed())).unwrap();
    assert_eq!(app.tree().len(), 2);
}
