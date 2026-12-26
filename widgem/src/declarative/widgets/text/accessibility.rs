//! Text runs: how the lines of a text are described to assistive technologies.

use {
    crate::declarative::accessibility::{NodeKey, TextPosition},
    accesskit::{Node, Role, TextDirection},
    cosmic_text::{Affinity, Buffer, Cursor},
    unicode_segmentation::UnicodeSegmentation,
};

#[cfg(test)]
mod tests;

/// A part of a line of a text that is displayed in one row: a layout run of the buffer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TextRun {
    /// Index of the line of the buffer.
    pub line: usize,
    /// Where the run starts in the text of the line, in bytes.
    pub start: usize,
    /// Where the run ends in the text of the line, in bytes.
    pub end: usize,
    /// Lengths of the characters of the run in bytes. A character is what
    /// the cursor moves over at once: a grapheme cluster.
    pub character_lengths: Vec<u8>,
    /// The node that describes the run. Its bounds are in the coordinates of the buffer.
    pub node: Node,
}

/// The key of the node of the text run with the specified index.
pub(super) fn run_key(index: usize) -> NodeKey {
    NodeKey(index as u32)
}

/// Returns the text runs of the lines of the buffer that are laid out and shown,
/// from top to bottom. The buffer must be shaped for its current size.
///
/// `width` is the width of the area that the text is displayed in, and `origin`
/// is the position of its top left corner in the widget.
///
/// The value of a run that ends its line, unless it's the last line of the text,
/// ends with a line break, which is one more character of the run.
pub(super) fn text_runs(buffer: &Buffer, width: f32, origin: (f32, f32)) -> Vec<TextRun> {
    let mut runs: Vec<TextRun> = Vec::new();
    let mut previous_text = "";
    for layout_run in buffer.layout_runs() {
        let line_text = layout_run.text;
        let mut start = 0;
        let mut end = 0;
        if let Some(first) = layout_run.glyphs.first() {
            start = first.start;
            end = first.end;
        }
        for glyph in layout_run.glyphs {
            start = start.min(glyph.start);
            end = end.max(glyph.end);
        }
        let text = line_text.get(start..end).unwrap_or_default();

        // Byte ranges of the characters in `text` and their positions in the row.
        let mut characters: Vec<Character> = text
            .grapheme_indices(true)
            .map(|(index, grapheme)| Character {
                start: index,
                end: index + grapheme.len(),
                left: None,
                right: 0.0,
            })
            .collect();
        for glyph in layout_run.glyphs {
            let glyph_start = glyph.start.saturating_sub(start);
            let glyph_end = glyph.end.saturating_sub(start);
            let first = characters.partition_point(|character| character.end <= glyph_start);
            for character in &mut characters[first..] {
                if character.start >= glyph_end {
                    break;
                }
                let glyph_right = glyph.x + glyph.w;
                match character.left {
                    Some(left) => {
                        character.left = Some(left.min(glyph.x));
                        character.right = character.right.max(glyph_right);
                    }
                    None => {
                        character.left = Some(glyph.x);
                        character.right = glyph_right;
                    }
                }
            }
        }
        let mut character_lengths = Vec::new();
        let mut character_positions = Vec::new();
        let mut character_widths = Vec::new();
        // Where a character without glyphs is: after the previous character.
        let mut next_position = if layout_run.rtl { width } else { 0.0 };
        for character in &characters {
            let (left, right) = match character.left {
                Some(left) => (left, character.right),
                None => (next_position, next_position),
            };
            character_lengths.push((character.end - character.start).min(255) as u8);
            character_widths.push(right - left);
            // The positions are counted in the direction of the text.
            if layout_run.rtl {
                character_positions.push(width - right);
                next_position = left;
            } else {
                character_positions.push(left);
                next_position = right;
            }
        }

        // A run in the middle of a word doesn't start a word. The whitespace
        // that a line is wrapped at is not a part of any run.
        let follows_previous = runs
            .last()
            .is_some_and(|previous| previous.line == layout_run.line_i && previous.end == start);
        let continues_word = follows_previous
            && !previous_text.is_empty()
            && !previous_text.ends_with(char::is_whitespace)
            && !text.starts_with(char::is_whitespace);
        let word_starts = word_starts(text, &characters, continues_word);

        let mut value = text.to_owned();
        let is_line_end = end == line_text.len();
        if is_line_end && layout_run.line_i + 1 < buffer.lines.len() {
            value.push('\n');
            character_lengths.push(1);
            character_positions.push(if layout_run.rtl {
                width - next_position
            } else {
                next_position
            });
            character_widths.push(0.0);
        }

        let mut node = Node::new(Role::TextRun);
        node.set_text_direction(if layout_run.rtl {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        });
        node.set_value(value);
        node.set_character_lengths(character_lengths.clone());
        node.set_character_positions(character_positions);
        node.set_character_widths(character_widths);
        node.set_word_starts(word_starts);
        node.set_bounds(accesskit::Rect {
            x0: f64::from(origin.0),
            y0: f64::from(origin.1 + layout_run.line_top),
            x1: f64::from(origin.0 + width),
            y1: f64::from(origin.1 + layout_run.line_top + layout_run.line_height),
        });
        runs.push(TextRun {
            line: layout_run.line_i,
            start,
            end,
            character_lengths,
            node,
        });
        previous_text = text;
    }
    runs
}

/// A character of a text run.
struct Character {
    /// Where the character starts in the text of the run, in bytes.
    start: usize,
    /// Where the character ends in the text of the run, in bytes.
    end: usize,
    /// The left edge of the glyphs of the character. `None` if it has no glyphs.
    left: Option<f32>,
    /// The right edge of the glyphs of the character.
    right: f32,
}

/// Returns the indices of the characters that words start with.
///
/// Each part of the text between the word boundaries of Unicode is a word, except
/// a whitespace that follows another part: it belongs to the word before it.
/// The first character doesn't start a word if `continues_word`.
fn word_starts(text: &str, characters: &[Character], continues_word: bool) -> Vec<u8> {
    let mut starts = Vec::new();
    for (index, word) in text.split_word_bound_indices() {
        let is_first = index == 0;
        let is_whitespace = word.chars().all(char::is_whitespace);
        if (is_first && continues_word) || (!is_first && is_whitespace) {
            continue;
        }
        let character = characters.partition_point(|character| character.start < index);
        // The indices of the characters of a very long row don't fit.
        let Ok(character) = u8::try_from(character) else {
            break;
        };
        starts.push(character);
    }
    starts
}

/// Returns the position of the cursor in the text runs. Returns `None` if the cursor
/// is not in any of them: its line is not shown.
pub(super) fn position_of(runs: &[TextRun], cursor: Cursor) -> Option<TextPosition> {
    let in_line = || {
        let runs = runs.iter().enumerate();
        runs.filter(|(_, run)| run.line == cursor.line)
    };
    // The end of a row is the start of the next row of the line: the cursor
    // is shown there.
    let (index, run) = in_line()
        .find(|(_, run)| run.start <= cursor.index && cursor.index < run.end)
        .or_else(|| {
            in_line().rfind(|(_, run)| run.start <= cursor.index && cursor.index <= run.end)
        })?;
    let mut offset = run.start;
    let mut character_index = 0;
    for length in &run.character_lengths {
        if offset >= cursor.index {
            break;
        }
        offset += usize::from(*length);
        character_index += 1;
    }
    Some(TextPosition {
        node: run_key(index),
        character_index,
    })
}

/// Returns the cursor at the position in the text runs. Returns `None`
/// if there is no such text run.
///
/// A position that is after the characters of the run is at the end of the run.
pub(super) fn cursor_at(runs: &[TextRun], position: TextPosition) -> Option<Cursor> {
    let (_, run) = runs
        .iter()
        .enumerate()
        .find(|(index, _)| run_key(*index) == position.node)?;
    let lengths = run.character_lengths.iter().take(position.character_index);
    let offset: usize = lengths.map(|length| usize::from(*length)).sum();
    // The line break is a character of the run, but it's not in the line.
    let index = (run.start + offset).min(run.end);
    Some(Cursor::new_with_affinity(run.line, index, Affinity::Before))
}
