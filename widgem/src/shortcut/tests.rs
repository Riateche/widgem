use {
    super::*,
    winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

fn arrow_right() -> (Key, PhysicalKey) {
    (
        Key::Named(NamedKey::ArrowRight),
        PhysicalKey::Code(KeyCode::ArrowRight),
    )
}

/// The `c` key of a layout where the key at the position of `C` produces `c`.
fn key_c() -> (Key, PhysicalKey) {
    (Key::Character("c".into()), PhysicalKey::Code(KeyCode::KeyC))
}

#[test]
fn matches_key_requires_press() {
    let combination = KeyCombination::new(Modifiers::empty(), NamedKey::ArrowRight);
    let (logical, physical) = arrow_right();
    assert!(combination.matches_key(true, ModifiersState::empty(), &logical, &physical));
    assert!(!combination.matches_key(false, ModifiersState::empty(), &logical, &physical));
}

#[test]
fn matches_key_requires_exact_modifiers() {
    let (logical, physical) = arrow_right();
    let plain = KeyCombination::new(Modifiers::empty(), NamedKey::ArrowRight);
    let shift = KeyCombination::new(Modifiers::SHIFT, NamedKey::ArrowRight);
    let shift_alt = KeyCombination::new(Modifiers::SHIFT | Modifiers::ALT, NamedKey::ArrowRight);

    let state = ModifiersState::SHIFT;
    assert!(!plain.matches_key(true, state, &logical, &physical));
    assert!(shift.matches_key(true, state, &logical, &physical));
    assert!(!shift_alt.matches_key(true, state, &logical, &physical));

    let state = ModifiersState::SHIFT | ModifiersState::ALT;
    assert!(!plain.matches_key(true, state, &logical, &physical));
    assert!(!shift.matches_key(true, state, &logical, &physical));
    assert!(shift_alt.matches_key(true, state, &logical, &physical));
}

#[test]
fn matches_key_compares_logical_key_of_logical_shortcut() {
    let combination = KeyCombination::new(Modifiers::empty(), NamedKey::Enter);
    let none = ModifiersState::empty();
    // The numpad Enter is another physical key that has the same meaning.
    assert!(combination.matches_key(
        true,
        none,
        &Key::Named(NamedKey::Enter),
        &PhysicalKey::Code(KeyCode::NumpadEnter),
    ));
    assert!(!combination.matches_key(
        true,
        none,
        &Key::Named(NamedKey::Tab),
        &PhysicalKey::Code(KeyCode::Enter),
    ));
}

#[test]
fn matches_key_compares_physical_key_of_physical_shortcut() {
    let combination = KeyCombination::new(Modifiers::empty(), KeyCode::KeyC);
    let none = ModifiersState::empty();
    let (logical, physical) = key_c();
    assert!(combination.matches_key(true, none, &logical, &physical));
    // The same position in another layout.
    assert!(combination.matches_key(true, none, &Key::Character("с".into()), &physical));
    // The same character at another position.
    assert!(!combination.matches_key(true, none, &logical, &PhysicalKey::Code(KeyCode::KeyI)));
}

#[test]
fn combinations_match_key_if_any_combination_matches() {
    let combinations = KeyCombinations::from_str_portable("Shift+Delete; Shift+C").unwrap();
    let delete = (
        Key::Named(NamedKey::Delete),
        PhysicalKey::Code(KeyCode::Delete),
    );
    let (logical_c, physical_c) = key_c();
    let shift = ModifiersState::SHIFT;
    assert!(combinations.matches_key(true, shift, &delete.0, &delete.1));
    assert!(combinations.matches_key(true, shift, &logical_c, &physical_c));
    assert!(!combinations.matches_key(false, shift, &logical_c, &physical_c));
    assert!(!combinations.matches_key(true, ModifiersState::empty(), &logical_c, &physical_c));
    let (logical, physical) = arrow_right();
    assert!(!combinations.matches_key(true, shift, &logical, &physical));
    assert!(!KeyCombinations::empty().matches_key(true, shift, &logical, &physical));
}

#[test]
fn standard_shortcuts_match_key() {
    let shortcuts = standard_shortcuts();
    let (logical, physical) = arrow_right();
    let none = ModifiersState::empty();
    assert!(
        shortcuts
            .move_to_next_char
            .matches_key(true, none, &logical, &physical)
    );
    assert!(
        !shortcuts
            .select_next_char
            .matches_key(true, none, &logical, &physical)
    );
    let shift = ModifiersState::SHIFT;
    assert!(
        shortcuts
            .select_next_char
            .matches_key(true, shift, &logical, &physical)
    );
    assert!(
        !shortcuts
            .move_to_next_char
            .matches_key(true, shift, &logical, &physical)
    );

    // Ctrl+C, or Cmd+C on macOS.
    let (logical, physical) = key_c();
    let modifiers = if cfg!(target_os = "macos") {
        ModifiersState::SUPER
    } else {
        ModifiersState::CONTROL
    };
    assert!(
        shortcuts
            .copy
            .matches_key(true, modifiers, &logical, &physical)
    );
    assert!(!shortcuts.copy.matches_key(true, none, &logical, &physical));
    assert!(
        !shortcuts
            .paste
            .matches_key(true, modifiers, &logical, &physical)
    );
}
