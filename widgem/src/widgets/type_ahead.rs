//! Choosing an item of a list by typing the beginning of its text.

use {
    crate::input::KeyboardInput,
    std::time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

/// A pause in typing that is longer than this starts a new search.
pub(super) const RESET_INTERVAL: Duration = Duration::from_millis(1000);

/// Returns the text that a key press adds to a search, if it's a press of a key
/// that types text: the text has no control characters, and Ctrl, Alt and Super
/// are not held down.
pub(super) fn typed_text(input: &KeyboardInput) -> Option<&str> {
    if !input.is_pressed() {
        return None;
    }
    let modifiers = input.modifiers;
    if modifiers.control_key() || modifiers.alt_key() || modifiers.super_key() {
        return None;
    }
    let text = input.text.as_deref()?;
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

/// The text that the user is typing to choose an item of a list.
///
/// The item whose text starts with the typed text is searched for, ignoring the case.
/// A pause that is longer than `RESET_INTERVAL` starts a new search.
#[derive(Debug, Clone, Default)]
pub(super) struct TypeAhead {
    /// What has been typed since the search started.
    typed: String,
    /// When something was typed last.
    last_input: Option<Instant>,
}

impl TypeAhead {
    /// Adds `text` to the typed text and returns the index of the item
    /// that should become current, if there is one.
    ///
    /// `items` are the texts of all items of the list, in their order. An item
    /// that cannot be chosen (e.g. a disabled one) is `None`. `current` is the index
    /// of the current item and `now` is the current time.
    ///
    /// - The first item whose text starts with the typed text is chosen, starting
    ///   from the current item and continuing from the first item after the last one.
    /// - A new search starts from the item after the current one, so typing
    ///   the same text again after a pause chooses the next match.
    /// - The same character typed repeatedly chooses the next item that starts
    ///   with this character each time.
    pub(super) fn search(
        &mut self,
        text: &str,
        now: Instant,
        items: &[Option<&str>],
        current: Option<usize>,
    ) -> Option<usize> {
        let is_continued = self
            .last_input
            .is_some_and(|last| now.saturating_duration_since(last) <= RESET_INTERVAL);
        if !is_continued {
            self.typed.clear();
        }
        let is_new_search = self.typed.is_empty();
        self.typed.push_str(text);
        self.last_input = Some(now);

        let mut chars = self.typed.chars();
        let first = chars.next()?;
        let is_same_char_repeated = !is_new_search && chars.all(|char| char == first);
        let prefix = if is_same_char_repeated {
            first.to_lowercase().collect::<String>()
        } else {
            self.typed.to_lowercase()
        };
        let skips_current = is_new_search || is_same_char_repeated;
        let start = match current {
            Some(current) => {
                if skips_current {
                    current + 1
                } else {
                    current
                }
            }
            None => 0,
        };
        let count = items.len();
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|index| {
                items[*index].is_some_and(|item| item.to_lowercase().starts_with(&prefix))
            })
    }
}
