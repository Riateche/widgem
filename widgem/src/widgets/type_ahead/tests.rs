use {
    super::*,
    crate::test_widgets::{KeyCode, key_input},
    winit::{
        event::ElementState,
        keyboard::{ModifiersState, NamedKey},
    },
};

const ITEMS: [Option<&str>; 5] = [
    Some("Apple"),
    Some("Banana"),
    Some("apricot"),
    Some("Blueberry"),
    Some("Cherry"),
];

/// Types the texts one after another without pauses, starting from `current`.
/// Each match becomes current. Returns the results of the searches.
fn type_all(texts: &[&str], current: Option<usize>) -> Vec<Option<usize>> {
    let mut search = TypeAhead::default();
    let now = Instant::now();
    let mut current = current;
    let mut results = Vec::new();
    for text in texts {
        let result = search.search(text, now, &ITEMS, current);
        if result.is_some() {
            current = result;
        }
        results.push(result);
    }
    results
}

#[test]
fn first_match_is_chosen_without_current_item() {
    assert_eq!(type_all(&["b"], None), [Some(1)]);
    assert_eq!(type_all(&["c"], None), [Some(4)]);
}

#[test]
fn case_is_ignored() {
    assert_eq!(type_all(&["A"], None), [Some(0)]);
    assert_eq!(type_all(&["B", "L"], None), [Some(1), Some(3)]);
}

#[test]
fn typed_text_is_a_prefix() {
    assert_eq!(
        type_all(&["a", "p", "r"], None),
        [Some(0), Some(0), Some(2)]
    );
    assert_eq!(type_all(&["bl"], None), [Some(3)]);
}

#[test]
fn new_search_starts_after_current_item() {
    assert_eq!(type_all(&["a"], Some(0)), [Some(2)]);
    assert_eq!(type_all(&["b"], Some(1)), [Some(3)]);
}

#[test]
fn search_wraps_around() {
    assert_eq!(type_all(&["a"], Some(2)), [Some(0)]);
    assert_eq!(type_all(&["b"], Some(4)), [Some(1)]);
    // The current item is the only match.
    assert_eq!(type_all(&["c"], Some(4)), [Some(4)]);
}

#[test]
fn repeated_character_cycles_through_matches() {
    assert_eq!(
        type_all(&["a", "a", "a"], None),
        [Some(0), Some(2), Some(0)]
    );
    assert_eq!(
        type_all(&["b", "b", "b"], Some(4)),
        [Some(1), Some(3), Some(1)]
    );
}

#[test]
fn continued_search_keeps_current_item_that_matches() {
    // "Banana" stays current while it matches what is typed.
    assert_eq!(type_all(&["b", "a"], None), [Some(1), Some(1)]);
}

#[test]
fn no_match() {
    assert_eq!(type_all(&["x"], Some(1)), [None]);
    // The text that didn't match is still a part of the search.
    assert_eq!(type_all(&["x", "a"], None), [None, None]);
    let mut search = TypeAhead::default();
    assert_eq!(search.search("a", Instant::now(), &[], None), None);
}

#[test]
fn items_that_cannot_be_chosen_are_skipped() {
    let items = [Some("Apple"), None, Some("avocado")];
    let mut search = TypeAhead::default();
    let now = Instant::now();
    assert_eq!(search.search("a", now, &items, Some(0)), Some(2));
    assert_eq!(search.search("a", now, &items, Some(2)), Some(0));
}

#[test]
fn pause_starts_new_search() {
    let mut search = TypeAhead::default();
    let start = Instant::now();
    assert_eq!(search.search("b", start, &ITEMS, None), Some(1));
    // Continued: "bl".
    let soon = start + RESET_INTERVAL;
    assert_eq!(search.search("l", soon, &ITEMS, Some(1)), Some(3));
    // A new search: "c", not "blc".
    let later = soon + RESET_INTERVAL + Duration::from_millis(1);
    assert_eq!(search.search("c", later, &ITEMS, Some(3)), Some(4));
    // A new search for the same text chooses the next match.
    let much_later = later + RESET_INTERVAL * 3;
    assert_eq!(search.search("b", much_later, &ITEMS, Some(1)), Some(3));
}

#[test]
fn typed_text_of_character_keys() {
    let press = key_input(KeyCode::Char('a'), ElementState::Pressed);
    assert_eq!(typed_text(&press), Some("a"));
    let shifted =
        key_input(KeyCode::Char('A'), ElementState::Pressed).with_modifiers(ModifiersState::SHIFT);
    assert_eq!(typed_text(&shifted), Some("A"));
    let space = key_input(KeyCode::Space, ElementState::Pressed);
    assert_eq!(typed_text(&space), Some(" "));
}

#[test]
fn typed_text_ignores_other_input() {
    let release = key_input(KeyCode::Char('a'), ElementState::Released);
    assert_eq!(typed_text(&release), None);
    for modifiers in [
        ModifiersState::CONTROL,
        ModifiersState::ALT,
        ModifiersState::SUPER,
    ] {
        let input = key_input(KeyCode::Char('a'), ElementState::Pressed).with_modifiers(modifiers);
        assert_eq!(typed_text(&input), None);
    }
    // Keys without a text and keys that produce control characters.
    let down = KeyboardInput::named(NamedKey::ArrowDown, ElementState::Pressed);
    assert_eq!(typed_text(&down), None);
    let enter = key_input(KeyCode::Enter, ElementState::Pressed);
    assert_eq!(typed_text(&enter), None);
    let backspace = key_input(KeyCode::Backspace, ElementState::Pressed);
    assert_eq!(typed_text(&backspace), None);
    let empty = key_input(KeyCode::Char('a'), ElementState::Pressed).with_text("");
    assert_eq!(typed_text(&empty), None);
}
