//! Context passed to `Widget::render`.

use std::marker::PhantomData;

/// Context of a single `Widget::render` call.
///
/// It identifies the widget being rendered without exposing its id or key path.
pub struct RenderContext<'a> {
    _marker: PhantomData<&'a ()>,
}

impl RenderContext<'_> {
    pub(crate) fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}
