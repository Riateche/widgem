use {
    super::*,
    crate::{
        test_widgets::test_pixmap,
        widget::Widget,
        widgets::{Image, Text},
    },
    tracing_test::traced_test,
};

fn sample() -> Children {
    let mut children = Children::new();
    children
        .add(Text::new().with_text("first").with_key("b").arc())
        .unwrap();
    children
        .add(Image::new(test_pixmap()).with_key("a").arc())
        .unwrap();
    children
        .add(
            Text::new()
                .with_text("third")
                .with_key(String::from("c"))
                .arc(),
        )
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
fn children_are_in_the_order_in_which_they_were_added() {
    // The keys do not affect the order.
    let children = sample();
    assert!(!children.is_empty());
    assert_eq!(children.len(), 3);
    assert_eq!(keys(&children), ["b", "a", "c"]);
    let reversed: Vec<String> = children.keys().rev().map(Key::to_string).collect();
    assert_eq!(reversed, ["c", "a", "b"]);
}

#[test]
fn iter_by_key_and_iter_in_insertion_order_ignore_sorting_keys() {
    let mut children = Children::new();
    children
        .add(Text::new().with_sorting_key(1).with_key("b").arc())
        .unwrap();
    children.add(Text::new().arc()).unwrap();
    children.add(Text::new().with_key("a").arc()).unwrap();
    assert_eq!(keys(&children), ["#0", "a", "b"]);
    let by_key: Vec<String> = children
        .iter_by_key()
        .map(|(key, _)| key.to_string())
        .collect();
    assert_eq!(by_key, ["#0", "a", "b"]);
    let added = children.iter_in_insertion_order();
    assert_eq!(added.len(), 3);
    let added: Vec<String> = added.map(|(key, _)| key.to_string()).collect();
    assert_eq!(added, ["b", "#0", "a"]);

    // Adding the children again in that order gives the same keys and order.
    let mut copy = Children::new();
    for (_, widget) in children.iter_in_insertion_order() {
        copy.add(widget.clone()).unwrap();
    }
    assert_eq!(keys(&copy), keys(&children));
}

#[test]
fn iter() {
    let children = sample();
    let (key, widget) = children.iter().next().unwrap();
    assert_eq!(key, &Key::from("b"));
    assert!(widget.is::<Text>());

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
        .add(Text::new().with_text("first").with_key("a").arc())
        .unwrap();
    children
        .add(Text::new().with_text("other").with_key("b").arc())
        .unwrap();
    let error = children
        .add(Text::new().with_text("second").with_key("a").arc())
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
    copy.add(Text::new().with_text("fourth").with_key("d").arc())
        .unwrap();
    assert!(!copy.ptr_eq(&original));
    assert_eq!(keys(&copy), ["b", "a", "c", "d"]);
    assert_eq!(keys(&original), ["b", "a", "c"]);
}

#[test]
fn rejected_child_does_not_affect_clones() {
    let original = sample();
    let mut copy = original.clone();
    copy.add(Text::new().with_text("duplicate").with_key("a").arc())
        .unwrap_err();
    assert_eq!(keys(&copy), ["b", "a", "c"]);
    assert_eq!(keys(&original), ["b", "a", "c"]);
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
        .add(Text::new().with_text("fourth").with_key("d").arc())
        .unwrap();
    assert_eq!(original.len(), 4);
    assert_eq!(keys(&copy), ["b", "a", "c"]);
    assert!(!copy.contains_key(&Key::from("d")));
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", Children::new()), "{}");
    let mut children = Children::new();
    children
        .add(Text::new().with_text("first").with_key("b").arc())
        .unwrap();
    children
        .add(Text::new().with_text("second").with_key("a").arc())
        .unwrap();
    assert_eq!(
        format!("{children:?}"),
        r#"{ b: Text { text: Specified("first"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. }, a: Text { text: Specified("second"), is_editable: Unspecified(false), is_multiline: Unspecified(true), wrap: Unspecified(WordOrGlyph), .. } }"#
    );
}

#[test]
fn update_replaces_children_with_other_storage() {
    let mut children = Children::new();
    assert_eq!(children.update(&Children::new()), UpdateFlags::empty());

    let mut new = Children::new();
    new.add(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    assert_eq!(children.update(&new), UpdateFlags::data_modified);
    assert!(children.ptr_eq(&new));
    assert_eq!(children.update(&new), UpdateFlags::empty());
    assert_eq!(children.update(&new.clone()), UpdateFlags::empty());

    // Equal children with separate storage are not compared.
    let mut equal = Children::new();
    equal
        .add(Text::new().with_text("a").with_key("a").arc())
        .unwrap();
    assert_eq!(children.update(&equal), UpdateFlags::data_modified);
    assert!(children.ptr_eq(&equal));

    assert_eq!(
        children.update(&Children::new()),
        UpdateFlags::data_modified
    );
    assert!(children.is_empty());
}

#[test]
fn children_are_ordered_by_sorting_key_then_in_the_order_of_adding() {
    let text = |text: &str| Text::new().with_text(text);
    let mut children = Children::new();
    children
        .add(text("a").with_sorting_key(2).with_key("a").arc())
        .unwrap();
    children.add(text("e").with_key("e").arc()).unwrap();
    children
        .add(text("d").with_sorting_key(1).with_key("d").arc())
        .unwrap();
    children
        .add(text("c").with_sorting_key(1).with_key("c").arc())
        .unwrap();
    children.add(text("b").with_key("b").arc()).unwrap();
    // The children without a sorting key go first. The children with the same
    // sorting key are in the order in which they were added.
    assert_eq!(keys(&children), ["e", "b", "d", "c", "a"]);
    let iterated: Vec<String> = children.iter().map(|(key, _)| key.to_string()).collect();
    assert_eq!(iterated, ["e", "b", "d", "c", "a"]);
    let reversed: Vec<String> = children.keys().rev().map(Key::to_string).collect();
    assert_eq!(reversed, ["a", "c", "d", "b", "e"]);
    let by_key: Vec<String> = children
        .iter_by_key()
        .map(|(key, _)| key.to_string())
        .collect();
    assert_eq!(by_key, ["a", "b", "c", "d", "e"]);
    assert_eq!(children.len(), 5);
    assert_eq!(children.iter().len(), 5);
    assert!(children.get(&Key::from("a")).unwrap().is::<Text>());

    let debug = format!("{children:?}");
    let positions: Vec<usize> = ["e: ", "b: ", "d: ", "c: ", "a: "]
        .iter()
        .map(|key| debug.find(key).unwrap())
        .collect();
    assert!(positions.is_sorted(), "{debug}");
}

#[test]
fn add_rejects_duplicate_key_with_another_sorting_key() {
    let mut children = Children::new();
    children
        .add(Text::new().with_sorting_key(1).with_key("a").arc())
        .unwrap();
    let error = children
        .add(Text::new().with_sorting_key(2).with_key("a").arc())
        .unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
    assert_eq!(children.len(), 1);
    assert_eq!(children.iter().count(), 1);
}

#[test]
fn copy_with_added_child_keeps_the_order_of_the_original() {
    let mut children = Children::new();
    children
        .add(Text::new().with_sorting_key(1).with_key("a").arc())
        .unwrap();
    let mut copy = children.clone();
    copy.add(Text::new().with_key("b").arc()).unwrap();
    assert_eq!(keys(&children), ["a"]);
    assert_eq!(keys(&copy), ["b", "a"]);
}

#[test]
fn child_without_key_gets_auto_key() {
    let text = |text: &str| Text::new().with_text(text).arc();
    let mut children = Children::new();
    children.add(text("first")).unwrap();
    children.add(text("second")).unwrap();
    children.add(text("third")).unwrap();
    assert_eq!(keys(&children), ["#0", "#1", "#2"]);
    let texts: Vec<_> = children
        .iter()
        .map(|(_, widget)| widget.downcast_ref::<Text>().unwrap().text().to_owned())
        .collect();
    assert_eq!(texts, ["first", "second", "third"]);
    assert!(children.contains_key(&Key::auto(1)));
    assert!(!children.contains_key(&Key::from(1)));
}

#[test]
fn child_with_key_does_not_take_auto_key() {
    let mut children = Children::new();
    children.add(Text::new().arc()).unwrap();
    children.add(Text::new().with_key("a").arc()).unwrap();
    children.add(Text::new().with_key(0).arc()).unwrap();
    children.add(Text::new().arc()).unwrap();
    // The auto key is the number of the children without a key added before.
    assert_eq!(keys(&children), ["#0", "a", "0", "#1"]);
}

#[test]
fn children_without_key_are_ordered_by_sorting_key_first() {
    let mut children = Children::new();
    children.add(Text::new().with_sorting_key(1).arc()).unwrap();
    children.add(Text::new().arc()).unwrap();
    children.add(Text::new().with_key("a").arc()).unwrap();
    assert_eq!(keys(&children), ["#1", "a", "#0"]);
}

#[test]
fn rejected_child_does_not_take_auto_key() {
    let mut children = Children::new();
    children.add(Text::new().with_key("a").arc()).unwrap();
    children.add(Text::new().with_key("a").arc()).unwrap_err();
    children.add(Text::new().arc()).unwrap();
    assert_eq!(keys(&children), ["a", "#0"]);
}

#[test]
fn explicit_auto_key_can_collide_with_assigned_one() {
    // A widget keeps the auto key that was set for it explicitly.
    let with_auto_key = |position| {
        let mut text = Text::new();
        text.common_mut().set_key(Some(Key::auto(position)));
        text.arc()
    };
    let mut children = Children::new();
    children.add(with_auto_key(1)).unwrap();
    children.add(Text::new().arc()).unwrap();
    assert_eq!(keys(&children), ["#1", "#0"]);
    let error = children.add(Text::new().arc()).unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key #1");
    assert_eq!(children.len(), 2);
}

#[test]
fn clone_continues_auto_keys_independently() {
    let mut children = Children::new();
    children.add(Text::new().arc()).unwrap();
    let mut copy = children.clone();
    copy.add(Text::new().arc()).unwrap();
    children.add(Text::new().with_text("other").arc()).unwrap();
    assert_eq!(keys(&copy), ["#0", "#1"]);
    assert_eq!(keys(&children), ["#0", "#1"]);
    assert!(
        !copy
            .get(&Key::auto(1))
            .unwrap()
            .ptr_eq(children.get(&Key::auto(1)).unwrap())
    );
}

#[test]
fn debug_shows_auto_keys() {
    let mut children = Children::new();
    children.add(Image::new(test_pixmap()).arc()).unwrap();
    assert!(format!("{children:?}").starts_with("{ #0: Image {"));
}

#[traced_test]
#[test]
fn add_with_key_ignores_key_of_widget() {
    let mut children = Children::new();
    children.add_with_key("a", Text::new().arc()).unwrap();
    assert!(!logs_contain("has no effect"));
    children
        .add_with_key("b", Text::new().with_key("other").arc())
        .unwrap();
    assert!(logs_contain(
        "the key of the widget has no effect here ignored=other used=b"
    ));
    // It doesn't take an auto key.
    children.add(Text::new().arc()).unwrap();
    assert_eq!(keys(&children), ["a", "b", "#0"]);
    let error = children.add_with_key("a", Text::new().arc()).unwrap_err();
    assert_eq!(error.to_string(), "duplicate child key a");
}
