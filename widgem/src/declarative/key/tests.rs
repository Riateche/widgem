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
    assert!(path.keys().is_empty());
    assert_eq!(path.to_string(), "root");
    assert_eq!(parse("root"), path);
}

#[test]
fn builders() {
    let path = KeyPath::root().child("0").child("key1").child("0");
    assert!(!path.is_root());
    assert_eq!(
        path.keys(),
        [Key::new("0"), Key::new("key1"), Key::new("0")]
    );

    let mut pushed = KeyPath::root();
    pushed.push("0");
    pushed.push(Key::new("a"));
    assert_eq!(pushed, KeyPath::root().child("0").child("a"));
}

#[test]
fn from_keys() {
    let keys = vec![Key::new("0"), Key::new("a")];
    let expected = KeyPath::root().child("0").child("a");
    assert_eq!(KeyPath::from(keys.clone()), expected);
    assert_eq!(keys.into_iter().collect::<KeyPath>(), expected);
}

#[test]
fn display() {
    assert_eq!(KeyPath::root().child("0").to_string(), ".0");
    assert_eq!(
        KeyPath::root().child("0").child("key1").to_string(),
        ".0.key1"
    );
    assert_eq!(KeyPath::root().child("a").child("b").to_string(), ".a.b");
}

#[test]
fn parse_valid() {
    assert_eq!(parse(".0"), KeyPath::root().child("0"));
    assert_eq!(parse(".a"), KeyPath::root().child("a"));
    assert_eq!(
        parse(".0.key1.0"),
        KeyPath::root().child("0").child("key1").child("0")
    );
    assert_eq!(
        parse(".0.my key/1@"),
        KeyPath::root().child("0").child("my key/1@")
    );
    assert_eq!(parse(".ключ.0"), KeyPath::root().child("ключ").child("0"));
    // Only the whole text `root` is the root path.
    assert_eq!(parse(".root"), KeyPath::root().child("root"));
}

#[test]
fn ordering() {
    let mut paths = [".b", ".a.c", "root", ".a", ".a.b.c"].map(parse);
    paths.sort();
    assert_eq!(
        paths.map(|path| path.to_string()),
        ["root", ".a", ".a.b.c", ".a.c", ".b"]
    );
}

#[test]
fn round_trip() {
    for text in ["root", ".0", ".0.0", ".a", ".0.key1", ".a.b.0.c.0.0"] {
        assert_eq!(parse(text).to_string(), text);
    }
}

#[test]
fn parse_errors() {
    assert_eq!(
        parse_error(""),
        r#"invalid key path "": must be "root" or start with '.'"#
    );
    assert_eq!(
        parse_error("/"),
        r#"invalid key path "/": must be "root" or start with '.'"#
    );
    assert_eq!(
        parse_error("a.b"),
        r#"invalid key path "a.b": must be "root" or start with '.'"#
    );
    assert_eq!(
        parse_error("root.a"),
        r#"invalid key path "root.a": must be "root" or start with '.'"#
    );
    assert_eq!(parse_error("."), r#"invalid key path ".": empty key"#);
    assert_eq!(parse_error(".a."), r#"invalid key path ".a.": empty key"#);
    assert_eq!(
        parse_error(".a..b"),
        r#"invalid key path ".a..b": empty key"#
    );
}
