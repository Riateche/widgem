use super::*;

fn parse(text: &str) -> KeyPath {
    text.parse().unwrap()
}

fn parse_error(text: &str) -> String {
    text.parse::<KeyPath>().unwrap_err().to_string()
}

#[test]
fn key_conversions() {
    assert_eq!(Key::from("a"), Key::new("a"));
    assert_eq!(Key::from(String::from("a")), Key::new("a"));
    assert_eq!(Key::new("a").as_str(), "a");
    assert_eq!(Key::new("a").to_string(), "a");
    assert_ne!(Key::new("a"), Key::new("b"));
}

#[test]
fn root_path() {
    let path = KeyPath::root();
    assert!(path.is_root());
    assert!(path.segments().is_empty());
    assert_eq!(path.to_string(), "/");
    assert_eq!(parse("/"), path);
}

#[test]
fn builders() {
    let path = KeyPath::root().render().render().child("key1").render();
    assert!(!path.is_root());
    assert_eq!(
        path.segments(),
        [
            KeyPathSegment::Render,
            KeyPathSegment::Render,
            KeyPathSegment::Key(Key::new("key1")),
            KeyPathSegment::Render,
        ]
    );

    let mut pushed = KeyPath::root();
    pushed.push(KeyPathSegment::Render);
    pushed.push(KeyPathSegment::Key(Key::new("a")));
    assert_eq!(pushed, KeyPath::root().render().child("a"));
}

#[test]
fn from_segments() {
    let segments = vec![KeyPathSegment::Render, KeyPathSegment::Key(Key::new("a"))];
    let expected = KeyPath::root().render().child("a");
    assert_eq!(KeyPath::from(segments.clone()), expected);
    assert_eq!(segments.into_iter().collect::<KeyPath>(), expected);
}

#[test]
fn display() {
    assert_eq!(KeyPath::root().render().to_string(), "/@");
    assert_eq!(KeyPath::root().render().render().to_string(), "/@@");
    assert_eq!(
        KeyPath::root().render().render().child("key1").to_string(),
        "/@@.key1"
    );
    assert_eq!(
        KeyPath::root()
            .render()
            .render()
            .child("key1")
            .render()
            .to_string(),
        "/@@.key1@"
    );
    assert_eq!(KeyPath::root().child("a").child("b").to_string(), "/.a.b");
}

#[test]
fn parse_valid() {
    assert_eq!(parse("/@"), KeyPath::root().render());
    assert_eq!(parse("/.a"), KeyPath::root().child("a"));
    assert_eq!(
        parse("/@@.key1@"),
        KeyPath::root().render().render().child("key1").render()
    );
    assert_eq!(
        parse("/.a.b@.c"),
        KeyPath::root().child("a").child("b").render().child("c")
    );
    assert_eq!(
        parse("/@.my key/1"),
        KeyPath::root().render().child("my key/1")
    );
    assert_eq!(parse("/.ключ@"), KeyPath::root().child("ключ").render());
}

#[test]
fn round_trip() {
    for text in [
        "/",
        "/@",
        "/@@",
        "/.a",
        "/@@.key1",
        "/@@.key1@",
        "/.a.b@.c@@",
    ] {
        assert_eq!(parse(text).to_string(), text);
    }
}

#[test]
fn parse_errors() {
    assert_eq!(
        parse_error(""),
        r#"invalid key path "": must start with '/'"#
    );
    assert_eq!(
        parse_error("@"),
        r#"invalid key path "@": must start with '/'"#
    );
    assert_eq!(
        parse_error("/a"),
        r#"invalid key path "/a": expected '@' or '.' at "a""#
    );
    assert_eq!(
        parse_error("/@/"),
        r#"invalid key path "/@/": expected '@' or '.' at "/""#
    );
    assert_eq!(parse_error("/."), r#"invalid key path "/.": empty key"#);
    assert_eq!(parse_error("/.@"), r#"invalid key path "/.@": empty key"#);
    assert_eq!(
        parse_error("/.a..b"),
        r#"invalid key path "/.a..b": empty key"#
    );
}
