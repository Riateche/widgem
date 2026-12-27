use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionRequest,
                WidgetWithAccessibility,
            },
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            input::{KeyEvents, WidgetWithKeyEvents},
            key::{Key, KeyPath},
            layout::{ArrangeContext, WidgetWithLayout, WidgetWithScrollRequests},
            property::ObservableProperty,
            style::Style,
            widget::{Build, Widget, WidgetCommon},
            widgets::{Text, scroll_area::scroll_delta},
        },
        types::{PhysicalPixels, Point, Rect},
    },
    derive_more::Debug,
    std::{cmp::max, sync::LazyLock},
};

#[cfg(test)]
mod tests;

/// Key of the `Text`: the default key of a single child.
static TEXT: LazyLock<Key> = LazyLock::new(|| Key::from(0));

/// A single-line text editor.
///
/// Builds an editable `Text` that shows the value.
/// The widget receives the keyboard focus, and the `Text` is its key event delegate:
/// it handles the keys and the events of the input method.
/// Enter and Tab are not consumed, so Tab moves the focus to the next widget.
///
/// The `Text` also describes the widget to assistive technologies: its node
/// has the bounds of this widget.
///
/// The text is shown inside the paddings of the widget. A text that is wider
/// is cut off there and scrolled horizontally, so that its cursor is shown
/// (see `WidgetWithScrollRequests::scroll_to_rect`).
///
/// When the user changes the text, the widget changes `value` or, if it's specified,
/// emits `value_change_requested` (see `ObservableProperty`).
#[derive(Debug, Clone, Default, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
#[provide_extensions(WidgetWithLayout, WidgetWithScrollRequests)]
pub struct TextInput {
    /// The edited text.
    value: ObservableProperty<String>,
    /// The selected part of the text as its `Text` has reported it last.
    #[debug(skip)]
    selected_text: String,
    /// Horizontal position of the shown part of the text in the text,
    /// in physical pixels. A value that is too large for the current text
    /// and size of the widget is treated as the largest one that fits.
    #[debug(skip)]
    scroll_x: i32,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    #[debug(skip)]
    common: WidgetCommon,
}

impl TextInput {
    /// Returns the selected part of the text. Returns `None` if nothing is selected.
    pub fn selected_text(&self) -> Option<&str> {
        (!self.selected_text.is_empty()).then_some(self.selected_text.as_str())
    }

    /// Remembers the selected text reported by the `Text`.
    fn selected_text_changed(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.selected_text = event.into_data();
        Ok(())
    }

    /// Handles the text changed by the user in the `Text`.
    fn text_change_requested(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.value.set_or_emit(event.into_data());
        Ok(())
    }
}

impl WidgetWithKeyEvents for TextInput {
    fn key_event_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child(TEXT.clone()))
    }
}

impl WidgetWithAccessibility for TextInput {
    /// Returns no nodes: the widget is described by the node of its `Text`.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        Ok(None)
    }

    /// Returns an error: the widget has no nodes.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        anyhow::bail!(
            "unsupported action of a text input: {:?}",
            event.data().action
        )
    }

    fn accessibility_delegate(&self) -> Option<KeyPath> {
        Some(KeyPath::root().child(TEXT.clone()))
    }
}

impl WidgetWithLayout for TextInput {
    /// Gives the text its preferred width, or the width of the area inside
    /// the paddings if it's larger, moves it according to the scroll position
    /// and cuts off what is to the left and to the right of that area.
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        let (Some(rect), Some(preferred)) = (ctx.rect(&TEXT), ctx.preferred_size(&TEXT)) else {
            // The text is hidden by the stylesheet.
            return Ok(());
        };
        // A press in the paddings works like a press on the closest part of the text.
        let whole = Rect::from_pos_size(Point::default(), ctx.size());
        ctx.set_mouse_area(&TEXT, Some(whole))?;
        let area = ctx.content_rect();
        // The text takes the whole area, so it gets the mouse events
        // that are next to a short text.
        let width = max(preferred.x(), area.size_x());
        let limit = (width - area.size_x()).to_i32();
        let offset = PhysicalPixels::from_i32(self.scroll_x.clamp(0, limit));
        let rect = Rect::from_xywh(area.left() - offset, rect.top(), width, rect.size_y());
        ctx.set_rect(&TEXT, rect)?;
        // The vertical paddings are smaller when there is not enough space,
        // so the text is only cut off horizontally.
        let clip = Rect::from_xywh(
            area.left(),
            PhysicalPixels::ZERO,
            area.size_x(),
            ctx.size().y(),
        );
        ctx.set_clip(&TEXT, Some(clip))?;
        Ok(())
    }
}

impl WidgetWithScrollRequests for TextInput {
    /// Scrolls the text horizontally as little as it's needed for the rect
    /// to be shown. It's the cursor of the text (see `Text`).
    fn scroll_to_rect(&mut self, event: Event<'_, Rect>) -> anyhow::Result<()> {
        let Some(geometry) = event.geometry() else {
            return Ok(());
        };
        let Some(text) = geometry.child_size(&TEXT) else {
            return Ok(());
        };
        let viewport = geometry.content_rect();
        let limit = max(text.x() - viewport.size_x(), PhysicalPixels::ZERO).to_i32();
        let rect = *event.data();
        let delta = scroll_delta(
            rect.left().to_i32(),
            rect.right().to_i32(),
            viewport.left().to_i32(),
            viewport.right().to_i32(),
        );
        let shown = self.scroll_x.clamp(0, limit);
        self.scroll_x = shown.saturating_add(delta).clamp(0, limit);
        Ok(())
    }
}

impl Build for TextInput {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let text = Text::new()
            .with_text(self.value())
            .with_editable(true)
            .with_multiline(false)
            .on_text_change_requested(ctx, Self::text_change_requested)
            .on_selected_text_changed(ctx, Self::selected_text_changed);
        Ok(text.arc().into())
    }
}
