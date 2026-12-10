//! Context passed to `Widget::render`.

use std::marker::PhantomData;

/// Context of a single `Widget::render` call.
///
/// It identifies the widget being rendered without exposing its id or key path.
pub struct RenderContext<'a> {
    _marker: PhantomData<&'a ()>,
}

impl RenderContext<'_> {
    // Only used in tests until the render pass is implemented.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}
