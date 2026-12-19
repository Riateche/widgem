pub mod action;
pub mod edit;
pub mod editor;
pub mod text_handler;

use {
    crate::types::{PhysicalPixels, PpxSuffix, Size},
    cosmic_text::{Attrs, AttrsOwned, BorrowedWithFontSystem, Buffer, BufferLine, fontdb},
    derive_more::{From, Into},
    itertools::Itertools,
    std::{borrow::Cow, cmp::max, ops::Range},
};

pub use self::text_handler::{TextHandler, TextStyle};

pub fn text_without_preedit(buffer: &Buffer) -> String {
    buffer
        .lines
        .iter()
        .map(|line| line_text_without_preedit(line))
        .join("\n")
}

/// Get current text, excluding preedit (if any)
fn line_text_without_preedit(line: &BufferLine) -> Cow<'_, str> {
    if let Some(range) = preedit_range(line) {
        let mut text = line.text()[..range.start].to_string();
        text.push_str(&line.text()[range.end..]);
        text.into()
    } else {
        line.text().into()
    }
}

/// Returns the range of byte indices of the text corresponding
/// to the preedit
fn preedit_range(line: &BufferLine) -> Option<Range<usize>> {
    line.attrs_list()
        .spans()
        .iter()
        .find(|(_, attrs)| attrs.is_preedit())
        .map(|(range, _)| (*range).clone())
}

/// Get current preedit text
pub fn preedit_text(line: &BufferLine) -> Option<&str> {
    let range = preedit_range(line)?;
    Some(&line.text()[range])
}

pub trait AttrsExt {
    fn is_preedit(&self) -> bool;
    fn preedit(self, preedit: bool) -> Self;
}

impl AttrsExt for AttrsOwned {
    fn is_preedit(&self) -> bool {
        Metadata(self.metadata).is_preedit()
    }

    fn preedit(mut self, preedit: bool) -> Self {
        self.metadata = Metadata(self.metadata).with_preedit(preedit).into();
        self
    }
}

impl AttrsExt for Attrs<'_> {
    fn is_preedit(&self) -> bool {
        self.metadata & 0x1 != 0
    }

    fn preedit(mut self, preedit: bool) -> Self {
        self.metadata = Metadata(self.metadata).with_preedit(preedit).into();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, From, Into)]
pub struct Metadata(pub usize);

impl Metadata {
    pub fn is_preedit(self) -> bool {
        self.0 & 0x1 != 0
    }

    pub fn with_preedit(mut self, preedit: bool) -> Self {
        self.0 = (self.0 & !1) | (preedit as usize);
        self
    }
}

const MEASURE_MAX_SIZE: f32 = 10_000.;

/// Returns the size of the text when it's not restricted vertically.
///
/// If `width` is specified, the text is wrapped at that width. Otherwise, it's not restricted
/// horizontally either. The size of the buffer is restored afterwards.
pub(crate) fn unrestricted_text_size(
    buffer: &mut BorrowedWithFontSystem<'_, Buffer>,
    width: Option<f32>,
) -> Size {
    let old_size = buffer.size();
    buffer.set_size(
        Some(width.unwrap_or(MEASURE_MAX_SIZE)),
        Some(MEASURE_MAX_SIZE),
    );
    buffer.set_scroll(cosmic_text::Scroll::default());
    buffer.shape_until_scroll(false);
    let mut width = 0.ppx();
    let mut height = 0.ppx();
    for layout_run in buffer.layout_runs() {
        width = max(
            width,
            PhysicalPixels::from_i32(layout_run.line_w.ceil() as i32),
        );
        height = max(
            height,
            PhysicalPixels::from_i32((layout_run.line_top + layout_run.line_height).ceil() as i32),
        );
    }
    buffer.set_scroll(cosmic_text::Scroll::default());
    buffer.set_size(old_size.0, old_size.1);

    Size::new(width, height)
}

/// Makes the first loaded font the default (sans-serif) font
/// if the configured sans-serif family is not available.
///
/// Text without an explicit font family uses the generic sans-serif family,
/// which `fontdb` maps to "Arial" by default. If that family is not loaded,
/// `cosmic-text` picks fonts using its platform-specific fallback lists and then
/// arbitrary loaded fonts, so different glyphs of the same text
/// (e.g. spaces) may come from different fonts depending on the OS.
pub(crate) fn use_first_font_as_default_family(db: &mut fontdb::Database) {
    let sans_serif_family = db.family_name(&fontdb::Family::SansSerif);
    let is_available = db.faces().any(|face| {
        face.families
            .iter()
            .any(|(name, _)| name == sans_serif_family)
    });
    if is_available {
        return;
    }
    let Some(first_family) = db
        .faces()
        .next()
        .and_then(|face| face.families.first())
        .map(|(name, _)| name.clone())
    else {
        return;
    };
    db.set_sans_serif_family(first_family);
}
