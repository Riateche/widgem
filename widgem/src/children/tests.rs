use {
    super::*,
    crate::{
        test_widgets::test_pixmap,
        widget::Widget,
        widgets::{Image, Text},
    },
};

fn sample() -> Children {
    let mut children = Children::new();
    children
        .add("b", Text::new().with_text("first").arc())
        .unwrap();
    children.add("a", Image::new(test_pixmap()).arc()).unwrap();
    children
        .add(String::from("c"), Text::new().with_text("third").arc())
        .unwrap();
    children
}

fn keys(children: &Children) -> Vec<String> {
    children.keys().map(Key::to_string).collect()
}

#[test]
fn new_is_empty() {
    let children = Children::new();
    assert!(children.is_empty());
    assert_eq!(children.len(), 0);
    assert_eq!(children.iter().count(), 0);
}

#[test]
fn children_are_ordered_by_key() {
    // Added in the order "b", "a", "c".
    let children = sample();
    assert!(!children.is_empty());
    assert_eq!(children.len(), 3);
    assert_eq!(keys(&children), ["a", "b", "c"]);
}

#[test]
fn iter() {
    let children = sample();
    let (key, widget) = children.iter().next().unwrap();
    assert_eq!(key, &Key::from("a"));
    assert!(widget.is::<Image>());

    let mut count = 0;
    for (_key, _widget) in &children {
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn get() {
    let children = sample();
    let widget = children.get(&Key::from("a")).unwrap();
    assert!(widget.is::<Image>());
    assert!(children.get(&Key::from("missing")).is_none());
}

#[test]
fn contains_key() {
    let children = sample();
    assert!(children.contains_key(&Key::from("a")));
    assert!(!children.contains_key(&Key::from("missing")));
}

#[test]
fn add_rejects_duplicate_key() {
    let mut children = Children::new();
    children
        .add("a", Text::new().with_text("first").arc())
        .unwrap();
    children
        .add("b", Text::new().with_text("other").arc())
        .unwrap();
    let error = children
        .add("a", Text::new().with_text("second").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");

    // The existing children are unchanged.
    assert_eq!(keys(&children), ["a", "b"]);
    let widget = children.get(&Key::from("a")).unwrap();
    assert_eq!(widget.downcast_ref::<Text>().unwrap().text(), "first");
}

#[test]
fn clone_shares_storage_until_modified() {
    let original = sample();
    let mut copy = original.clone();
    assert!(copy.ptr_eq(&original));

    // Adding a child copies the storage; the original is not affected.
    copy.add("d", Text::new().with_text("fourth").arc())
        .unwrap();
    assert!(!copy.ptr_eq(&original));
    assert_eq!(keys(&copy), ["a", "b", "c", "d"]);
    assert_eq!(keys(&original), ["a", "b", "c"]);
}

#[test]
fn rejected_child_does_not_affect_clones() {
    let original = sample();
    let mut copy = original.clone();
    copy.add("a", Text::new().with_text("duplicate").arc())
        .unwrap_err();
    assert_eq!(keys(&copy), ["a", "b", "c"]);
    assert_eq!(keys(&original), ["a", "b", "c"]);
}

#[test]
fn separate_values_do_not_share_storage() {
    assert!(!sample().ptr_eq(&sample()));
}

#[test]
fn clone_is_independent() {
    let mut original = sample();
    let copy = original.clone();
    original
        .add("d", Text::new().with_text("fourth").arc())
        .unwrap();
    assert_eq!(original.len(), 4);
    assert_eq!(keys(&copy), ["a", "b", "c"]);
    assert!(!copy.contains_key(&Key::from("d")));
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", Children::new()), "{}");
    let mut children = Children::new();
    children
        .add("b", Text::new().with_text("first").arc())
        .unwrap();
    children
        .add("a", Text::new().with_text("second").arc())
        .unwrap();
    assert_eq!(
        format!("{children:?}"),
        r#"{ a: Text { text: Specified("second"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }, b: Text { text: Specified("first"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. } }"#
    );
}

#[test]
fn update_replaces_children_with_other_storage() {
    let mut children = Children::new();
    assert_eq!(children.update(&Children::new()), UpdateFlags::empty());

    let mut new = Children::new();
    new.add("a", Text::new().with_text("a").arc()).unwrap();
    assert_eq!(children.update(&new), UpdateFlags::data_modified);
    assert!(children.ptr_eq(&new));
    assert_eq!(children.update(&new), UpdateFlags::empty());
    assert_eq!(children.update(&new.clone()), UpdateFlags::empty());

    // Equal children with separate storage are not compared.
    let mut equal = Children::new();
    equal.add("a", Text::new().with_text("a").arc()).unwrap();
    assert_eq!(children.update(&equal), UpdateFlags::data_modified);
    assert!(children.ptr_eq(&equal));

    assert_eq!(
        children.update(&Children::new()),
        UpdateFlags::data_modified
    );
    assert!(children.is_empty());
}

#[test]
fn children_are_ordered_by_sorting_key_then_key() {
    let text = |text: &str| Text::new().with_text(text);
    let mut children = Children::new();
    children
        .add("a", text("a").with_sorting_key(2).arc())
        .unwrap();
    children.add("b", text("b").arc()).unwrap();
    children
        .add("c", text("c").with_sorting_key(1).arc())
        .unwrap();
    children
        .add("d", text("d").with_sorting_key(1).arc())
        .unwrap();
    children.add("e", text("e").arc()).unwrap();
    // The children without a sorting key go first.
    assert_eq!(keys(&children), ["b", "e", "c", "d", "a"]);
    let iterated: Vec<String> = children.iter().map(|(key, _)| key.to_string()).collect();
    assert_eq!(iterated, ["b", "e", "c", "d", "a"]);
    let reversed: Vec<String> = children.keys().rev().map(Key::to_string).collect();
    assert_eq!(reversed, ["a", "d", "c", "e", "b"]);
    let by_key: Vec<String> = children
        .iter_by_key()
        .map(|(key, _)| key.to_string())
        .collect();
    assert_eq!(by_key, ["a", "b", "c", "d", "e"]);
    assert_eq!(children.len(), 5);
    assert_eq!(children.iter().len(), 5);
    assert!(children.get(&Key::from("a")).unwrap().is::<Text>());

    let debug = format!("{children:?}");
    let positions: Vec<usize> = ["b: ", "e: ", "c: ", "d: ", "a: "]
        .iter()
        .map(|key| debug.find(key).unwrap())
        .collect();
    assert!(positions.is_sorted(), "{debug}");
}

#[test]
fn add_rejects_duplicate_key_with_another_sorting_key() {
    let mut children = Children::new();
    children
        .add("a", Text::new().with_sorting_key(1).arc())
        .unwrap();
    let error = children
        .add("a", Text::new().with_sorting_key(2).arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
    assert_eq!(children.len(), 1);
    assert_eq!(children.iter().count(), 1);
}

#[test]
fn copy_with_added_child_keeps_the_order_of_the_original() {
    let mut children = Children::new();
    children
        .add("a", Text::new().with_sorting_key(1).arc())
        .unwrap();
    let mut copy = children.clone();
    copy.add("b", Text::new().arc()).unwrap();
    assert_eq!(keys(&children), ["a"]);
    assert_eq!(keys(&copy), ["b", "a"]);
}
