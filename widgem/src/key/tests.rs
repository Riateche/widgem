// Conversions from references are tested here on purpose.
#![allow(clippy::needless_borrows_for_generic_args)]

use {super::*, std::fmt::Debug};

fn key(value: impl Into<Key>) -> Key {
    value.into()
}

fn parse_key(text: &str) -> Key {
    text.parse().unwrap()
}

fn parse_key_error(text: &str) -> String {
    format!("{:#}", text.parse::<Key>().unwrap_err())
}

fn parse(text: &str) -> KeyPath {
    text.parse().unwrap()
}

fn parse_error(text: &str) -> String {
    format!("{:#}", text.parse::<KeyPath>().unwrap_err())
}

/// Checks that the text form of the key is the same as the `Debug` output of the value
/// and that it parses to the same key.
#[track_caller]
fn check_text<T: Into<Key> + Debug + Clone>(value: T) {
    let text = format!("{value:?}");
    let key = key(value);
    assert_eq!(key.to_string(), text);
    assert_eq!(parse_key(&text), key);
}

#[test]
fn integer_bytes() {
    assert_eq!(key(0).as_bytes(), [0x10, 0x80]);
    assert_eq!(key(42).as_bytes(), [0x10, 0x81, 0x2A]);
    assert_eq!(key(255).as_bytes(), [0x10, 0x81, 0xFF]);
    assert_eq!(key(256).as_bytes(), [0x10, 0x82, 0x01, 0x00]);
    assert_eq!(key(-1).as_bytes(), [0x10, 0x7F]);
    assert_eq!(key(-2).as_bytes(), [0x10, 0x7E, 0xFE]);
    assert_eq!(key(-256).as_bytes(), [0x10, 0x7E, 0x00]);
    assert_eq!(key(-257).as_bytes(), [0x10, 0x7D, 0xFE, 0xFF]);

    let mut max = vec![0x10, 0x90];
    max.extend([0xFF; 16]);
    assert_eq!(key(u128::MAX).as_bytes(), max);
    let mut min = vec![0x10, 0x6F, 0x80];
    min.extend([0x00; 15]);
    assert_eq!(key(i128::MIN).as_bytes(), min);
}

#[test]
fn float_bytes() {
    assert_eq!(key(0.0).as_bytes(), [0x20, 0x80, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(key(1.0).as_bytes(), [0x20, 0xBF, 0xF0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        key(-1.0).as_bytes(),
        [0x20, 0x40, 0x0F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]
    );
    assert_eq!(
        key(f64::INFINITY).as_bytes(),
        [0x20, 0xFF, 0xF0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        key(f64::NAN).as_bytes(),
        [0x20, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]
    );
}

#[test]
fn text_bytes() {
    assert_eq!(key('a').as_bytes(), [0x30, 0x61]);
    assert_eq!(key('я').as_bytes(), [0x30, 0xD1, 0x8F]);
    assert_eq!(key("").as_bytes(), [0x40, 0x00]);
    assert_eq!(key("ab").as_bytes(), [0x40, 0x61, 0x62, 0x00]);
    // Zero and one bytes are escaped.
    assert_eq!(
        key("a\0\u{1}\u{2}").as_bytes(),
        [0x40, 0x61, 0x01, 0x01, 0x01, 0x02, 0x02, 0x00]
    );
}

#[test]
fn tuple_and_array_bytes() {
    assert_eq!(key(()).as_bytes(), [0x50, 0x00]);
    assert_eq!(
        key((1, "a")).as_bytes(),
        [0x50, 0x10, 0x81, 0x01, 0x40, 0x61, 0x00, 0x00]
    );
    assert_eq!(key([0u32; 0]).as_bytes(), [0x60, 0x00]);
    assert_eq!(
        key([1u32, 2]).as_bytes(),
        [0x60, 0x10, 0x81, 0x01, 0x10, 0x81, 0x02, 0x00]
    );
    assert_eq!(key([0u8; 0]).as_bytes(), [0x60, 0x08, 0x00]);
    assert_eq!(
        key([0u8, 1, 2, 255]).as_bytes(),
        [0x60, 0x08, 0x01, 0x01, 0x01, 0x02, 0x02, 0xFF, 0x00]
    );
}

#[test]
fn ordering() {
    let keys = [
        // Integers.
        key(i128::MIN),
        key(i64::MIN),
        key(-65537),
        key(-65536),
        key(-257),
        key(-256),
        key(-255),
        key(-2),
        key(-1),
        key(0),
        key(1),
        key(255),
        key(256),
        key(65535),
        key(65536),
        key(u64::MAX),
        key(u128::MAX),
        // Floats.
        key(f64::NEG_INFINITY),
        key(f64::MIN),
        key(-1.5),
        key(-1.0),
        key(-f64::MIN_POSITIVE),
        key(-5e-324),
        key(0.0),
        key(5e-324),
        key(f64::MIN_POSITIVE),
        key(1.0),
        key(1.5),
        key(f64::MAX),
        key(f64::INFINITY),
        key(f64::NAN),
        // Chars.
        key('\0'),
        key('a'),
        key('b'),
        key('я'),
        key(char::MAX),
        // Strings.
        key(""),
        key("\0"),
        key("\0a"),
        key("\u{1}"),
        key("\u{2}"),
        key("a"),
        key("a\0"),
        key("a\u{1}"),
        key("aa"),
        key("ab"),
        key("b"),
        key("я"),
        // Tuples.
        key(()),
        key((1,)),
        key((1, 1)),
        key((1, 2)),
        key((1, 2, 3)),
        key((1, 1.0)),
        key((1, "a")),
        key((2,)),
        key((1.0,)),
        key(('a',)),
        key(("a",)),
        key(("a", 5)),
        key(("a\0", 1)),
        key(("ab", 1)),
        key(((1,),)),
        key(((1,), 2)),
        key(((1, 2),)),
        key(([1],)),
        // Arrays.
        key([0; 0]),
        key([0u8; 0]),
        key([0u8]),
        key([0u8, 0]),
        key([1u8]),
        key([1u8, 0]),
        key([255u8]),
        key([-1]),
        key([1]),
        key([1, 1]),
        key([1, 2]),
        key([2]),
        key([300]),
        key([1.0]),
        key(['a']),
        key(["a"]),
        key(["a", "b"]),
        key(["b"]),
        key([(1,)]),
        key([[1u8]]),
        key([[1]]),
    ];
    for (index, a) in keys.iter().enumerate() {
        assert_eq!(a.cmp(a), std::cmp::Ordering::Equal);
        for b in &keys[index + 1..] {
            assert!(a < b, "{a:?} must be less than {b:?}");
            assert!(b > a, "{b:?} must be greater than {a:?}");
        }
    }

    let mut sorted = keys.clone();
    sorted.reverse();
    sorted.sort();
    assert_eq!(sorted, keys);
}

#[test]
fn integer_type_does_not_matter() {
    let expected = key(7);
    assert_eq!(key(7u8), expected);
    assert_eq!(key(7u16), expected);
    assert_eq!(key(7u32), expected);
    assert_eq!(key(7u64), expected);
    assert_eq!(key(7u128), expected);
    assert_eq!(key(7usize), expected);
    assert_eq!(key(7i8), expected);
    assert_eq!(key(7i16), expected);
    assert_eq!(key(7i32), expected);
    assert_eq!(key(7i64), expected);
    assert_eq!(key(7i128), expected);
    assert_eq!(key(7isize), expected);

    let expected = key(-7);
    assert_eq!(key(-7i8), expected);
    assert_eq!(key(-7i16), expected);
    assert_eq!(key(-7i64), expected);
    assert_eq!(key(-7i128), expected);
    assert_eq!(key(-7isize), expected);

    assert_eq!(key(i64::MAX), key(i64::MAX as u64));
    assert_eq!(key([1u16, 2]), key([1i64, 2]));
    assert_eq!(key((1u16, -2i8)), key((1i64, -2i128)));
}

#[test]
fn float_type_does_not_matter() {
    assert_eq!(key(1.5f32), key(1.5f64));
    assert_eq!(key(f32::INFINITY), key(f64::INFINITY));
    assert_eq!(key(f32::NAN), key(f64::NAN));
    // Keys are compared by value, and these are different values.
    assert_ne!(key(0.1f32), key(0.1f64));
    assert_eq!(key(0.1f32), key(f64::from(0.1f32)));
}

#[test]
fn special_floats() {
    assert_eq!(key(-0.0), key(0.0));
    assert_eq!(key(-f64::NAN), key(f64::NAN));
    assert_eq!(key(f64::from_bits(0x7FF0_0000_0000_0001)), key(f64::NAN));
    assert!(key(f64::NAN) > key(f64::INFINITY));
}

#[test]
fn different_types_are_different_keys() {
    assert_ne!(key(1), key(1.0));
    assert_ne!(key('a'), key("a"));
    assert_ne!(key(1), key((1,)));
    assert_ne!(key((1, 2)), key([1, 2]));
    assert_ne!(key([1u8, 2]), key([1u32, 2]));
    assert_ne!(key([0u8; 0]), key([0u32; 0]));
    assert_ne!(key("0"), key(0));
}

#[test]
fn string_forms() {
    let expected = key("abc");
    let string = String::from("abc");
    assert_eq!(key(string.clone()), expected);
    assert_eq!(key(&string), expected);
    assert_eq!(key(&&string), expected);
    assert_eq!(key(string.as_str()), expected);
    assert_eq!(key(&string.as_str()), expected);
    assert_eq!(key(Box::<str>::from("abc")), expected);
    assert_eq!(key(Rc::<str>::from("abc")), expected);
    assert_eq!(key(Arc::<str>::from("abc")), expected);
    assert_eq!(key(Cow::Borrowed("abc")), expected);
    assert_eq!(key(Cow::<str>::Owned(string.clone())), expected);
    assert_eq!(key(&Cow::Borrowed("abc")), expected);
    assert_eq!(key(Box::new(string)), expected);
}

#[test]
fn values_and_references() {
    assert_eq!(key(&5), key(5));
    assert_eq!(key(&&5u8), key(5));
    assert_eq!(key(&mut 5), key(5));
    assert_eq!(key(&1.5), key(1.5));
    assert_eq!(key(&'a'), key('a'));
    assert_eq!(key(&(1, "a")), key((1, "a")));
    assert_eq!(key((&1, &String::from("a"))), key((1, "a")));
    assert_eq!(key(&[1, 2]), key([1, 2]));
    assert_eq!(key(Box::new(5)), key(5));

    let existing = key(5);
    assert_eq!(key(&existing), existing);
    assert_eq!(key(existing.clone()), existing);
}

#[test]
fn array_forms() {
    let expected = key([1, 2, 3]);
    assert_eq!(key(&[1, 2, 3]), expected);
    assert_eq!(key(&[1, 2, 3][..]), expected);
    assert_eq!(key(vec![1, 2, 3]), expected);
    assert_eq!(key(&vec![1, 2, 3]), expected);
    assert_eq!(key(Box::<[i32]>::from([1, 2, 3])), expected);
    assert_eq!(key(Cow::Borrowed(&[1, 2, 3][..])), expected);

    let expected = key([1u8, 2, 3]);
    assert_eq!(key(b"\x01\x02\x03"), expected);
    assert_eq!(key(&[1u8, 2, 3][..]), expected);
    assert_eq!(key(vec![1u8, 2, 3]), expected);
    assert_eq!(key(&vec![1u8, 2, 3]), expected);

    assert_eq!(key(["a", "b"]), key(vec![String::from("a"), "b".into()]));
    assert_eq!(key([[1u8, 2], [3, 4]]), key(vec![vec![1u8, 2], vec![3, 4]]));
    // Empty arrays don't have an item type.
    assert_eq!(key([0u32; 0]), key(Vec::<String>::new()));
}

#[test]
fn large_tuple() {
    let tuple = (1, 2.0, 'c', "d", 5u8, 6i64, (7,), [8], "9", 10, 11, "12th");
    assert_eq!(
        key(tuple).to_string(),
        r#"(1, 2.0, 'c', d, 5, 6, (7,), [8], "9", 10, 11, 12th)"#
    );
}

#[test]
fn display() {
    assert_eq!(key(42).to_string(), "42");
    assert_eq!(key(42u8).to_string(), "42");
    assert_eq!(key(-42).to_string(), "-42");
    assert_eq!(key(1.0).to_string(), "1.0");
    assert_eq!(key(1.5f32).to_string(), "1.5");
    assert_eq!(key(-0.0).to_string(), "0.0");
    assert_eq!(key(f64::NAN).to_string(), "NaN");
    assert_eq!(key(1e16).to_string(), "1e16");
    assert_eq!(key('a').to_string(), "'a'");
    assert_eq!(key("a b").to_string(), r#""a b""#);
    assert_eq!(key("say \"hi\"\n").to_string(), r#""say \"hi\"\n""#);
    assert_eq!(key(()).to_string(), "()");
    assert_eq!(key((1,)).to_string(), "(1,)");
    assert_eq!(key((1, "a b", 'b')).to_string(), r#"(1, "a b", 'b')"#);
    assert_eq!(key([0; 0]).to_string(), "[]");
    assert_eq!(key([1, 2]).to_string(), "[1, 2]");
    assert_eq!(key(["a.", "b."]).to_string(), r#"["a.", "b."]"#);
    assert_eq!(key([0u8; 0]).to_string(), "0x");
    assert_eq!(key([0u8, 1, 0xAB, 0xFF]).to_string(), "0x0001ABFF");
    assert_eq!(key([[1u8, 2], [3, 4]]).to_string(), "[0x0102, 0x0304]");
    // Shown like the original `f32`.
    assert_eq!(key(0.1f32).to_string(), "0.1");
    assert_eq!(key(f64::from(0.1f32)).to_string(), "0.1");
    assert_eq!(key(0.1).to_string(), "0.1");
}

#[test]
fn plain_strings_have_no_quotes() {
    for text in [
        "a", "form", "Title", "my-key_1", "_", "-", "-a", "5a", "a5", "e5", "x0", "root",
        "infinite",
    ] {
        assert_eq!(key(text).to_string(), text);
        assert_eq!(parse_key(text), key(text));
    }
    assert_eq!(key((1, "a", 'b')).to_string(), "(1, a, 'b')");
    assert_eq!(parse_key("(1, a, 'b')"), key((1, "a", 'b')));
    assert_eq!(key(["a", "b"]).to_string(), "[a, b]");
    assert_eq!(parse_key("[a, b]"), key(["a", "b"]));
    // Quotes are still accepted.
    assert_eq!(parse_key(r#""form""#), key("form"));

    // Strings that look like other keys or contain other chars keep the quotes.
    for text in [
        "", "5", "-5", "007", "1e5", "inf", "-inf", "NaN", "nan", "infinity", "0x", "0x01", "0xZZ",
        "a b", "a.b", "a,b", "ключ", "a/b", "(a)",
    ] {
        check_text(text);
    }
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", key(42)), "Key(0x10812A, 42)");
    assert_eq!(format!("{:?}", key("a")), "Key(0x406100, a)");
    assert_eq!(format!("{:?}", key([0xABu8])), "Key(0x6008AB00, 0xAB)");
}

#[test]
fn text_is_like_debug_of_value() {
    for value in [0, 1, -1, 255, -256, i128::MAX, i128::MIN] {
        check_text(value);
    }
    check_text(u128::MAX);
    for value in [
        0.0,
        1.0,
        -1.5,
        0.1,
        1.0 / 3.0,
        1e16,
        1e-7,
        1e300,
        -1e300,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        check_text(value);
    }
    for value in [0.5f32, -2.25, 1e10, f32::INFINITY] {
        check_text(value);
    }
    for value in [
        'a', 'я', '\'', '"', '\\', '\n', '\r', '\t', '\0', '\u{301}', ' ', ',',
    ] {
        check_text(value);
    }
    for value in [
        "",
        "my key",
        "ключ",
        "a.b",
        "a, b",
        "(a] [b)",
        "'\"\\\n\r\t\0\u{1}\u{301}\u{7f}",
        "`",
    ] {
        check_text(value);
    }
    check_text(());
    check_text((1,));
    check_text((1, 2.5, 'c', "d e"));
    check_text(((1, "a."), (), ("b ",)));
    check_text([0; 0]);
    check_text([1, -2, 3]);
    check_text([1.5, 2.0]);
    check_text(["a b", "b, c"]);
    check_text([(1, 'a'), (2, 'b')]);
    check_text(vec![vec![1, 2], vec![], vec![3]]);
    check_text(([1, 2], ["a!"], (1.5, [(); 2])));
}

#[test]
fn parse_key_special_cases() {
    assert_eq!(parse_key("0x"), key([0u8; 0]));
    assert_eq!(parse_key("0x0001abFF"), key([0u8, 1, 0xAB, 0xFF]));
    assert_eq!(parse_key("[0x01, 0x]"), key([vec![1u8], vec![]]));
    assert_eq!(parse_key("-0"), key(0));
    assert_eq!(parse_key("-0.0"), key(0.0));
    // Spaces between items are optional.
    assert_eq!(parse_key("(1,2)"), key((1, 2)));
    assert_eq!(parse_key("( 1 , 2 , )"), key((1, 2)));
    assert_eq!(parse_key("[1,2]"), key([1, 2]));
    // The text of an `f32` key may have fewer digits than its exact value.
    assert_eq!(parse_key("0.1"), key(0.1f64));
    assert_ne!(parse_key("0.1"), key(0.1f32));
}

#[test]
fn parse_key_errors() {
    assert_eq!(parse_key_error(""), r#"invalid key "": unexpected end"#);
    assert_eq!(
        parse_key_error("a?c"),
        r#"invalid key "a?c": unknown value "a?c""#
    );
    assert_eq!(
        parse_key_error("1 2"),
        r#"invalid key "1 2": unexpected text " 2" after the key"#
    );
    assert_eq!(
        parse_key_error("\"a"),
        r#"invalid key "\"a": unexpected end"#
    );
    assert_eq!(
        parse_key_error("'ab'"),
        r#"invalid key "'ab'": expected a single char in 'ab'"#
    );
    assert_eq!(
        parse_key_error(r#""\q""#),
        r#"invalid key "\"\\q\"": unknown escape 'q'"#
    );
    assert_eq!(
        parse_key_error(r#""\u{110000}""#),
        r#"invalid key "\"\\u{110000}\"": invalid unicode escape "110000""#
    );
    assert_eq!(parse_key_error("(1"), r#"invalid key "(1": unexpected end"#);
    assert_eq!(
        parse_key_error("(1; 2)"),
        r#"invalid key "(1; 2)": unknown value "1;""#
    );
    assert_eq!(
        parse_key_error("(1 2)"),
        r#"invalid key "(1 2)": expected ',' or ')', got '2'"#
    );
    assert_eq!(
        parse_key_error("[1, 'a']"),
        r#"invalid key "[1, 'a']": array items must have the same type"#
    );
    assert_eq!(
        parse_key_error("0x1"),
        r#"invalid key "0x1": invalid byte array "0x1""#
    );
    assert_eq!(
        parse_key_error("0xZZ"),
        r#"invalid key "0xZZ": invalid byte array "0xZZ""#
    );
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
    let path = KeyPath::root().child(0).child("key1").child(0);
    assert!(!path.is_root());
    assert_eq!(path.keys(), [key(0), key("key1"), key(0)]);

    let mut pushed = KeyPath::root();
    pushed.push(0);
    pushed.push(key("a"));
    assert_eq!(pushed, KeyPath::root().child(0).child("a"));
}

#[test]
fn from_keys() {
    let keys = vec![key(0), key("a")];
    let expected = KeyPath::root().child(0).child("a");
    assert_eq!(KeyPath::from(keys.clone()), expected);
    assert_eq!(keys.into_iter().collect::<KeyPath>(), expected);
}

#[test]
fn path_display() {
    assert_eq!(KeyPath::root().child(0).to_string(), ".0");
    assert_eq!(KeyPath::root().child("0").to_string(), r#"."0""#);
    assert_eq!(
        KeyPath::root().child(0).child("key1").to_string(),
        ".0.key1"
    );
    assert_eq!(
        KeyPath::root().child('a').child((1, "b")).to_string(),
        ".'a'.(1, b)"
    );
    // Keys with a dot are wrapped in backticks.
    assert_eq!(KeyPath::root().child(1.5).child(2).to_string(), ".`1.5`.2");
    assert_eq!(
        KeyPath::root().child("a.b").child("c").to_string(),
        r#".`"a.b"`.c"#
    );
    assert_eq!(KeyPath::root().child((1.5, "x")).to_string(), ".`(1.5, x)`");
    // Backticks are escaped only in wrapped keys.
    assert_eq!(KeyPath::root().child("`").to_string(), r#"."`""#);
    assert_eq!(KeyPath::root().child("`.`").to_string(), r#".`"\`.\`"`"#);
    assert_eq!(
        KeyPath::root().child("\\`.\\").to_string(),
        r#".`"\\\`.\\"`"#
    );
}

#[test]
fn parse_valid() {
    assert_eq!(parse(".0"), KeyPath::root().child(0));
    assert_eq!(parse(".a"), KeyPath::root().child("a"));
    assert_eq!(parse(r#"."a""#), KeyPath::root().child("a"));
    assert_eq!(
        parse(".0.key1.0"),
        KeyPath::root().child(0).child("key1").child(0)
    );
    assert_eq!(
        parse(r#".0."my key/1@""#),
        KeyPath::root().child(0).child("my key/1@")
    );
    assert_eq!(
        parse(r#"."ключ".0"#),
        KeyPath::root().child("ключ").child(0)
    );
    // Only the whole text `root` is the root path.
    assert_eq!(parse(".root"), KeyPath::root().child("root"));
    assert_eq!(parse(".`1.5`.2"), KeyPath::root().child(1.5).child(2));
    assert_eq!(
        parse(r#".`"a.b"`.c"#),
        KeyPath::root().child("a.b").child("c")
    );
    // Wrapping a key without a dot is allowed.
    assert_eq!(parse(".`1`.`2`"), KeyPath::root().child(1).child(2));
}

#[test]
fn path_ordering() {
    let mut paths = [".b", ".a.c", "root", ".a", ".a.b.c", ".5"].map(parse);
    paths.sort();
    assert_eq!(
        paths.map(|path| path.to_string()),
        ["root", ".5", ".a", ".a.b.c", ".a.c", ".b"]
    );
}

#[test]
fn path_round_trip() {
    for text in [
        "root",
        ".0",
        ".0.0",
        ".a",
        ".0.key1",
        ".a.b.0.c.0.0",
        r#"."5".-5.'x'.(1, a).[1, 2].0xAB"#,
        ".`1.5`",
        ".`'.'`.`[1.0, 2.5]`.1",
    ] {
        assert_eq!(parse(text).to_string(), text);
    }

    let keys = [
        key("."),
        key("`"),
        key("`.`"),
        key("\\"),
        key("\\."),
        key(".\\"),
        key("\\`.\\`\\\\`"),
        key(".\"'"),
        key(('.', "`", 1.5)),
        key(["a.b", "`c`"]),
    ];
    for a in &keys {
        for b in &keys {
            let path = KeyPath::root().child(a).child(b);
            assert_eq!(parse(&path.to_string()), path, "{path}");
        }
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
        parse_error("1.2"),
        r#"invalid key path "1.2": must be "root" or start with '.'"#
    );
    assert_eq!(
        parse_error("root.1"),
        r#"invalid key path "root.1": must be "root" or start with '.'"#
    );
    assert_eq!(parse_error("."), r#"invalid key path ".": empty key"#);
    assert_eq!(parse_error(".1."), r#"invalid key path ".1.": empty key"#);
    assert_eq!(
        parse_error(".1..2"),
        r#"invalid key path ".1..2": empty key"#
    );
    assert_eq!(parse_error(".``"), r#"invalid key path ".``": empty key"#);
    assert_eq!(
        parse_error(".a?"),
        r#"invalid key path ".a?": invalid key "a?": unknown value "a?""#
    );
    assert_eq!(
        parse_error(".(1.5)"),
        r#"invalid key path ".(1.5)": invalid key "(1": unexpected end"#
    );
    assert_eq!(
        parse_error(".`1.5"),
        r#"invalid key path ".`1.5": missing closing '`'"#
    );
    assert_eq!(
        parse_error(".`1.5`2"),
        r#"invalid key path ".`1.5`2": expected '.' before "2""#
    );
}

#[test]
fn option_bytes() {
    assert_eq!(key(None::<i32>).as_bytes(), [0x70, 0x00]);
    assert_eq!(key(Some(1)).as_bytes(), [0x70, 0x01, 0x10, 0x81, 0x01]);
    assert_eq!(key(Some(())).as_bytes(), [0x70, 0x01, 0x50, 0x00]);
    assert_eq!(key(Some(None::<i32>)).as_bytes(), [0x70, 0x01, 0x70, 0x00]);
    assert_eq!(
        key((None::<i32>, Some("a"))).as_bytes(),
        [0x50, 0x70, 0x00, 0x70, 0x01, 0x40, 0x61, 0x00, 0x00]
    );
}

#[test]
fn option_ordering() {
    let values = [
        None,
        Some(None),
        Some(Some(i64::MIN)),
        Some(Some(-1)),
        Some(Some(0)),
        Some(Some(5)),
        Some(Some(i64::MAX)),
    ];
    for (index1, value1) in values.iter().enumerate() {
        for (index2, value2) in values.iter().enumerate() {
            assert_eq!(
                key(value1).cmp(&key(value2)),
                index1.cmp(&index2),
                "{value1:?} and {value2:?}"
            );
            assert_eq!(value1.cmp(value2), index1.cmp(&index2));
        }
    }
    let texts = [
        None,
        Some(""),
        Some("a"),
        Some("a\0"),
        Some("ab"),
        Some("b"),
    ];
    for pair in texts.windows(2) {
        assert!(key(pair[0]) < key(pair[1]), "{pair:?}");
    }
    // Options inside tuples and arrays.
    assert!(key((None::<i32>, 5)) < key((Some(0), 0)));
    assert!(key((Some(1),)) < key((Some(1), 0)));
    assert!(key([None, Some(1)]) < key([Some(0)]));
    assert!(key([Some(1)]) < key([Some(1), None]));
    // Options go after all other types.
    assert!(key([[1]]) < key(None::<i32>));
}

#[test]
fn option_is_different_from_other_keys() {
    assert_ne!(key(None::<i32>), key(()));
    assert_ne!(key(None::<()>), key(Some(())));
    assert_ne!(key(None::<&str>), key(Some("")));
    assert_ne!(key(None::<&str>), key("None"));
    assert_ne!(key(None::<i32>), key(Some(None::<i32>)));
    assert_ne!(key(Some(1)), key(1));
    assert_ne!(key(Some(1)), key((1,)));
    assert_ne!(key(Some(1)), key(Some(Some(1))));
    assert_ne!(key(Some(1)), key(Some(1.0)));
}

#[test]
fn none_type_does_not_matter() {
    assert_eq!(key(None::<i32>), key(None::<&str>));
    assert_eq!(key(None::<()>), key(None::<Option<Vec<u8>>>));
    assert_eq!(key(Some(1u8)), key(Some(1i64)));
    assert_eq!(key(Some("a")), key(Some(String::from("a"))));
    assert_eq!(key(&Some(1)), key(Some(&1)));
}

#[test]
fn option_text() {
    check_text(None::<i32>);
    check_text(Some(3));
    check_text(Some(-1.5));
    check_text(Some('a'));
    check_text(Some("a b"));
    check_text(Some(()));
    check_text(Some((1, 'a')));
    check_text(Some(None::<i32>));
    check_text(Some(Some(3)));
    check_text((None::<i32>, Some(2)));
    check_text([Some(1), None]);
    check_text(Some([Some(1), None]));

    assert_eq!(key(Some("title")).to_string(), "Some(title)");
    assert_eq!(parse_key("Some(title)"), key(Some("title")));
    assert_eq!(parse_key("Some( 1 )"), key(Some(1)));
    assert_eq!(parse_key("(Some(1),None)"), key((Some(1), None::<i32>)));

    // Strings that look like options.
    assert_eq!(key("None").to_string(), r#""None""#);
    assert_eq!(parse_key(r#""None""#), key("None"));
    assert_eq!(key(Some("None")).to_string(), r#"Some("None")"#);
    assert_eq!(key("Some").to_string(), "Some");
    assert_eq!(parse_key("Some"), key("Some"));
    assert_eq!(key("Some(1)").to_string(), r#""Some(1)""#);
    assert_eq!(key("none").to_string(), "none");

    assert_eq!(
        KeyPath::root()
            .child(None::<i32>)
            .child(Some(1.5))
            .to_string(),
        ".None.`Some(1.5)`"
    );
    assert_eq!(
        parse(".None.`Some(1.5)`"),
        KeyPath::root().child(None::<i32>).child(Some(1.5))
    );
}

#[test]
fn option_parse_errors() {
    assert_eq!(
        parse_key_error("Some(1"),
        r#"invalid key "Some(1": unexpected end"#
    );
    assert_eq!(
        parse_key_error("Some()"),
        r#"invalid key "Some()": unknown value """#
    );
    assert_eq!(
        parse_key_error("Some(1, 2)"),
        r#"invalid key "Some(1, 2)": expected ')', got ','"#
    );
}

#[test]
fn auto_key_bytes() {
    assert_eq!(Key::auto(0).as_bytes(), [TAG_AUTO, TAG_INT, INT_ZERO]);
    assert_eq!(
        Key::auto(4).as_bytes(),
        [TAG_AUTO, TAG_INT, INT_ZERO + 1, 4]
    );
}

#[test]
fn auto_key_ordering() {
    assert!(Key::auto(0) < Key::auto(1));
    assert!(Key::auto(2) < Key::auto(10));
    assert!(Key::auto(255) < Key::auto(256));
    // Auto keys go before the keys of any other type.
    let others = [
        key(i128::MIN),
        key(0),
        key(f64::NEG_INFINITY),
        key('\0'),
        key(""),
        key(()),
        key([0u8; 0]),
        key([0i32; 0]),
        key(None::<i32>),
    ];
    for other in others {
        assert!(Key::auto(usize::MAX) < other, "{other:?}");
    }
}

#[test]
fn auto_key_is_different_from_other_keys() {
    assert_ne!(Key::auto(1), key(1));
    assert_ne!(Key::auto(1), key("#1"));
    assert!(Key::auto(1).is_auto());
    assert!(!key(1).is_auto());
    assert!(!key("#1").is_auto());
    assert!(!key((1,)).is_auto());
}

#[test]
fn auto_key_text() {
    assert_eq!(Key::auto(4).to_string(), "#4");
    assert_eq!(Key::auto(0).to_string(), "#0");
    assert_eq!(format!("{:?}", Key::auto(4)), "Key(0x0C108104, #4)");
    assert_eq!(parse_key("#4"), Key::auto(4));
    assert_eq!(parse_key("#0"), Key::auto(0));
    assert_eq!(parse_key("#123456"), Key::auto(123456));
    // A string that looks like an auto key is displayed with quotes.
    assert_eq!(key("#4").to_string(), "\"#4\"");
    assert_eq!(parse_key("\"#4\""), key("#4"));
}

#[test]
fn auto_key_parse_errors() {
    for text in [
        "#",
        "#x",
        "#-1",
        "#+1",
        "#1.5",
        "# 1",
        "#1 ",
        "#99999999999999999999999999999999999999999",
        "(#1, 2)",
        "[#1]",
        "Some(#1)",
        "##1",
    ] {
        assert!(text.parse::<Key>().is_err(), "{text:?}");
    }
}

#[test]
fn auto_keys_in_paths() {
    let path = KeyPath::root()
        .child(Key::auto(0))
        .child("a")
        .child(Key::auto(12));
    assert_eq!(path.to_string(), ".#0.a.#12");
    assert_eq!(parse(".#0.a.#12"), path);
    assert!(KeyPath::root().child(Key::auto(5)) < KeyPath::root().child(0));
}
