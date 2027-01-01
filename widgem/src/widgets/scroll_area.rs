use {
    crate::{
        build_context::BuildContext,
        build_output::BuildOutput,
        event::{Event, WidgetGeometry},
        input::{MouseEvents, MouseScrollEvent, WidgetWithKeyEvents, WidgetWithMouseEvents},
        key::Key,
        layout::{
            ArrangeContext, SizeHint, SizeHintRequest, WidgetWithLayout, WidgetWithScrollRequests,
            WidgetWithSizeHint,
        },
        property::{ObservableProperty, Property},
        style::{Style, WidgetWithItemStyle, values::Position},
        types::{Axis, LpxSuffix, PhysicalPixels, Rect, Size},
        widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetArc, WidgetCommon},
        widgets::ScrollBar,
    },
    derive_more::Debug,
    std::{
        cmp::{max, min},
        sync::LazyLock,
    },
};

#[cfg(test)]
mod tests;

// Keys of the children. A child is drawn over the children added before it,
// so the scroll bars are added after the content.
static CONTENT: LazyLock<Key> = LazyLock::new(|| Key::from(0));
static BAR_X: LazyLock<Key> = LazyLock::new(|| Key::from(1));
static BAR_Y: LazyLock<Key> = LazyLock::new(|| Key::from(2));

/// When a scroll bar of a `ScrollArea` is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScrollBarPolicy {
    /// The scroll bar is shown when the content doesn't fit.
    #[default]
    AsNeeded,
    /// The scroll bar is always shown.
    AlwaysOn,
    /// The scroll bar is never shown. The content can still be scrolled
    /// in other ways, e.g. with the mouse wheel.
    AlwaysOff,
}

/// A widget that shows a part of another widget (the content) and lets the user
/// choose which part is shown.
///
/// The content has its preferred size, or a larger one if it takes extra space
/// (see `SizePolicy`) and the scroll area is larger. The part of the content
/// that doesn't fit is cut off. The content can be moved with the scroll bars
/// at the right and at the bottom of the scroll area and with the mouse wheel.
///
/// `scroll_x` and `scroll_y` are the position of the top left corner of the shown part
/// in the content, in physical pixels. The largest value of each of them is how much
/// the content is larger than the shown part. A value outside of this range
/// is treated as the closest value of the range. When the user scrolls, the widget
/// changes these properties or, if they are specified, emits `scroll_x_change_requested`
/// and `scroll_y_change_requested` (see `ObservableProperty`).
///
/// The same is done to show a widget inside the content when it receives
/// the keyboard focus from the Tab key or from an assistive technology
/// (not from the mouse) and when it asks for that (see `SystemContext::scroll_to_rect`
/// and `ArrangeContext::scroll_to_rect`): the content is moved as little as it's needed.
///
/// The preferred size of the scroll area is the preferred size of the content,
/// together with the scroll bars that are always shown. Its minimal size is the sum
/// of the minimal sizes of its scroll bars, except the ones that are never shown:
/// it doesn't depend on the content.
///
/// The scroll bars cannot receive the keyboard focus.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground)]
#[provide_extensions(WidgetWithLayout, WidgetWithScrollRequests, WidgetWithSizeHint)]
#[custom_update(Self::update_fields)]
#[skip(new)]
pub struct ScrollArea {
    /// The widget that is scrolled.
    content: WidgetArc,
    /// When the horizontal scroll bar is shown. Default is `ScrollBarPolicy::AsNeeded`.
    #[property(copy)]
    x_policy: Property<ScrollBarPolicy>,
    /// When the vertical scroll bar is shown. Default is `ScrollBarPolicy::AsNeeded`.
    #[property(copy)]
    y_policy: Property<ScrollBarPolicy>,
    /// Whether the content can be wider than the shown part. Default is `true`.
    ///
    /// If it's `false`, the content is never wider than the shown part, so it's only
    /// scrolled vertically, and the horizontal scroll bar is not shown unless
    /// `x_policy` is `ScrollBarPolicy::AlwaysOn`. This is for a content that
    /// adapts to its width, e.g. a text that can be wrapped.
    allow_expand_x: Property<bool>,
    /// Horizontal position of the shown part in the content, in physical pixels.
    /// Default is 0.
    scroll_x: ObservableProperty<i32>,
    /// Vertical position of the shown part in the content, in physical pixels.
    /// Default is 0.
    scroll_y: ObservableProperty<i32>,
    #[provide_extension]
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

/// Returns how much the content of a `ScrollArea` with this geometry is larger
/// than the part of it that is shown, along each axis: the largest values
/// of `scroll_x` and `scroll_y`. They are zero if the geometry is not known.
fn scroll_limits(geometry: Option<WidgetGeometry<'_>>) -> (i32, i32) {
    let Some(geometry) = geometry else {
        return (0, 0);
    };
    let Some(content) = geometry.child_size(&CONTENT) else {
        return (0, 0);
    };
    let viewport = viewport(geometry).size();
    let limit = |content: PhysicalPixels, viewport: PhysicalPixels| {
        max(content - viewport, PhysicalPixels::ZERO).to_i32()
    };
    (
        limit(content.x(), viewport.x()),
        limit(content.y(), viewport.y()),
    )
}

/// Returns where a `ScrollArea` with this geometry shows its content,
/// in its coordinates: its area without the scroll bars.
fn viewport(geometry: WidgetGeometry<'_>) -> Rect {
    let area = geometry.content_rect();
    // The size of a scroll bar that is not shown is zero.
    let bar_x = geometry.child_size(&BAR_X).unwrap_or_default();
    let bar_y = geometry.child_size(&BAR_Y).unwrap_or_default();
    Rect::from_xywh(
        area.left(),
        area.top(),
        max(area.size_x() - bar_y.x(), PhysicalPixels::ZERO),
        max(area.size_y() - bar_x.y(), PhysicalPixels::ZERO),
    )
}

/// Returns how far the content must be moved along an axis for the range
/// from `start` to `end` to be in the range from `view_start` to `view_end`
/// that is shown: the smallest change of the scroll position that shows
/// the whole range or, if the range is larger than what is shown, as much of it
/// as possible.
pub(super) fn scroll_delta(start: i32, end: i32, view_start: i32, view_end: i32) -> i32 {
    let (before, after) = (start - view_start, end - view_end);
    let fits = end - start <= view_end - view_start;
    if fits {
        if before < 0 { before } else { max(after, 0) }
    } else if before > 0 {
        before
    } else {
        min(after, 0)
    }
}

/// Space that is shown around a rect that the content is scrolled to, in logical pixels,
/// so that the rect is not at the very edge of the shown part.
const SCROLL_TO_RECT_MARGIN: f32 = 3.0;

/// Does the same as `scroll_delta` for a range that has `margin` added
/// at both ends. The margin is reduced if the range doesn't fit into what is shown
/// with it: showing the range itself is more important.
fn scroll_delta_with_margin(
    start: i32,
    end: i32,
    view_start: i32,
    view_end: i32,
    margin: i32,
) -> i32 {
    let spare = (view_end - view_start) - (end - start);
    let margin = margin.min(spare / 2).max(0);
    scroll_delta(start - margin, end + margin, view_start, view_end)
}

/// What `plan` arranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlanInput {
    /// Where the content and the scroll bars are placed.
    area: Rect,
    /// `ScrollBarPolicy::AlwaysOff` if there is no horizontal scroll bar.
    x_policy: ScrollBarPolicy,
    /// `ScrollBarPolicy::AlwaysOff` if there is no vertical scroll bar.
    y_policy: ScrollBarPolicy,
    allow_expand_x: bool,
    /// Preferred height of the horizontal scroll bar.
    bar_x_height: PhysicalPixels,
    /// Preferred width of the vertical scroll bar.
    bar_y_width: PhysicalPixels,
    /// Preferred width of the content.
    content_width: PhysicalPixels,
    /// Whether the content takes extra horizontal space.
    expanding_x: bool,
    /// Whether the content takes extra vertical space.
    expanding_y: bool,
    scroll_x: i32,
    scroll_y: i32,
}

/// Positions and sizes of the parts of a `ScrollArea`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plan {
    /// The area where the content is shown.
    viewport: Rect,
    /// The whole content. A part of it can be outside of `viewport`.
    content: Rect,
    /// Empty if the horizontal scroll bar is not shown.
    bar_x: Rect,
    /// Empty if the vertical scroll bar is not shown.
    bar_y: Rect,
}

/// Chooses which scroll bars of a `ScrollArea` are shown and arranges its parts.
/// `height_for_width` returns the preferred height of the content that has
/// the specified width.
fn plan(
    input: &PlanInput,
    height_for_width: &mut dyn FnMut(PhysicalPixels) -> PhysicalPixels,
) -> Plan {
    let zero = PhysicalPixels::ZERO;
    let area = input.area;
    // Width of the content when the specified width is available for it.
    let content_width = |available: PhysicalPixels| {
        let width = if input.expanding_x {
            max(input.content_width, available)
        } else {
            input.content_width
        };
        if input.allow_expand_x {
            width
        } else {
            min(width, available)
        }
    };

    // Size of the content if no scroll bar is shown.
    let full_width = content_width(area.size_x());
    let full_height = height_for_width(full_width);
    let height_over_bar_x = max(area.size_y() - input.bar_x_height, zero);
    let is_bar_y_shown = match input.y_policy {
        ScrollBarPolicy::AlwaysOn => true,
        ScrollBarPolicy::AlwaysOff => false,
        ScrollBarPolicy::AsNeeded => match input.x_policy {
            ScrollBarPolicy::AlwaysOn => full_height > height_over_bar_x,
            ScrollBarPolicy::AlwaysOff => full_height > area.size_y(),
            ScrollBarPolicy::AsNeeded => {
                let fits = full_width <= area.size_x() && full_height <= area.size_y();
                // If something doesn't fit, the horizontal scroll bar can be shown.
                !fits && full_height > height_over_bar_x
            }
        },
    };
    let bar_y_width = if is_bar_y_shown {
        min(input.bar_y_width, area.size_x())
    } else {
        zero
    };
    let viewport_width = area.size_x() - bar_y_width;
    let is_bar_x_shown = match input.x_policy {
        ScrollBarPolicy::AlwaysOn => true,
        ScrollBarPolicy::AlwaysOff => false,
        ScrollBarPolicy::AsNeeded => content_width(viewport_width) > viewport_width,
    };
    let bar_x_height = if is_bar_x_shown {
        min(input.bar_x_height, area.size_y())
    } else {
        zero
    };
    let viewport = Rect::from_xywh(
        area.left(),
        area.top(),
        viewport_width,
        area.size_y() - bar_x_height,
    );

    let width = content_width(viewport.size_x());
    let mut height = height_for_width(width);
    if input.expanding_y {
        height = max(height, viewport.size_y());
    }
    let offset = |scroll: i32, content: PhysicalPixels, viewport: PhysicalPixels| {
        let limit = max(content - viewport, zero).to_i32();
        PhysicalPixels::from_i32(scroll.clamp(0, limit))
    };
    let content = Rect::from_xywh(
        viewport.left() - offset(input.scroll_x, width, viewport.size_x()),
        viewport.top() - offset(input.scroll_y, height, viewport.size_y()),
        width,
        height,
    );
    let bar_x = if is_bar_x_shown {
        Rect::from_xywh(
            area.left(),
            viewport.bottom(),
            viewport.size_x(),
            bar_x_height,
        )
    } else {
        Rect::default()
    };
    let bar_y = if is_bar_y_shown {
        Rect::from_xywh(viewport.right(), area.top(), bar_y_width, viewport.size_y())
    } else {
        Rect::default()
    };
    Plan {
        viewport,
        content,
        bar_x,
        bar_y,
    }
}

impl ScrollArea {
    /// Creates a new `ScrollArea` that shows `content`.
    ///
    /// The key of `content` (see `Widget::with_key`) has no effect: the content
    /// is always built with `content_key`. A warning is logged if it has a key.
    pub fn new(content: WidgetArc) -> Self {
        Self {
            content,
            x_policy: Property::unspecified(ScrollBarPolicy::default()),
            y_policy: Property::unspecified(ScrollBarPolicy::default()),
            allow_expand_x: Property::unspecified(true),
            scroll_x: ObservableProperty::unspecified(0),
            scroll_y: ObservableProperty::unspecified(0),
            mouse_events: MouseEvents::default(),
            style: Style::default(),
            common: WidgetCommon::default(),
        }
    }

    /// The widget that is scrolled. Its key has no effect (see `new`).
    pub fn content(&self) -> &WidgetArc {
        &self.content
    }

    /// The key that the scroll area builds its content with: the path
    /// of the content relative to the scroll area.
    pub fn content_key() -> Key {
        CONTENT.clone()
    }

    /// Implementation of `Widget::update`.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            content,
            x_policy,
            y_policy,
            allow_expand_x,
            scroll_x,
            scroll_y,
            mouse_events,
            style,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        // Different widgets are considered different without comparing them.
        if !self.content.ptr_eq(content) {
            self.content = content.clone();
            flags |= UpdateFlags::data_modified;
        }
        flags |= self.x_policy.update(x_policy);
        flags |= self.y_policy.update(y_policy);
        flags |= self.allow_expand_x.update(allow_expand_x);
        flags |= self.scroll_x.update(scroll_x);
        flags |= self.scroll_y.update(scroll_y);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.style.update(style);
        flags |= self.common.update(common);
        Ok(flags)
    }

    /// The policy of the horizontal scroll bar that is in effect:
    /// the bar is not shown as needed if the content cannot be wider than the shown part.
    fn effective_x_policy(&self) -> ScrollBarPolicy {
        let policy = self.x_policy();
        if !self.allow_expand_x() && policy == ScrollBarPolicy::AsNeeded {
            ScrollBarPolicy::AlwaysOff
        } else {
            policy
        }
    }

    /// Creates a scroll bar that shows `scroll`, which can be at most `limit`.
    /// Returns `None` if the scroll bar is never shown.
    fn bar(
        axis: Axis,
        policy: ScrollBarPolicy,
        limit: i32,
        scroll: i32,
    ) -> anyhow::Result<Option<ScrollBar>> {
        if policy == ScrollBarPolicy::AlwaysOff {
            return Ok(None);
        }
        let bar = ScrollBar::new(axis, 0..=limit)?
            .with_value(scroll.clamp(0, limit))?
            .with_focusable(false);
        let bar = match axis {
            Axis::X => bar.with_grid_column(1).with_grid_row(2),
            Axis::Y => bar.with_grid_column(2).with_grid_row(1),
        };
        // A scroll bar that is not always shown doesn't affect the size hints
        // of the scroll area. `arrange` chooses its position.
        Ok(Some(if policy == ScrollBarPolicy::AsNeeded {
            bar.with_position(Position::Absolute)
        } else {
            bar
        }))
    }

    /// Returns the width that the vertical scroll bar takes in addition to the preferred
    /// width of the scroll area when the content of the area has the height `height`:
    /// the preferred width of the bar if it's shown as needed and the content
    /// of the scroll area doesn't fit, and zero otherwise.
    fn bar_y_width_for_height(
        &self,
        request: &mut SizeHintRequest<'_>,
        height: PhysicalPixels,
    ) -> PhysicalPixels {
        let zero = PhysicalPixels::ZERO;
        if self.y_policy() != ScrollBarPolicy::AsNeeded {
            return zero;
        }
        // The hint of a scroll bar that is hidden by the stylesheet is empty.
        let Some(bar_y_width) = request.child_width_hint(&BAR_Y) else {
            return zero;
        };
        let mut preferred_height = |key: &Key| {
            let width = request.child_width_hint(key)?;
            let height = request.child_height_hint(key, width.preferred)?;
            Some(height.preferred)
        };
        let Some(content_height) = preferred_height(&CONTENT) else {
            return zero;
        };
        let bar_x_height = if self.effective_x_policy() == ScrollBarPolicy::AlwaysOn {
            preferred_height(&BAR_X).unwrap_or_default()
        } else {
            zero
        };
        if content_height + bar_x_height <= height {
            zero
        } else {
            bar_y_width.preferred
        }
    }

    fn bar_x_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.scroll_x.set_or_emit(event.into_data());
        Ok(())
    }

    fn bar_y_change_requested(&mut self, event: Event<'_, i32>) -> anyhow::Result<()> {
        self.scroll_y.set_or_emit(event.into_data());
        Ok(())
    }
}

impl Build for ScrollArea {
    /// The ranges of the scroll bars depend on the sizes that the layout has chosen
    /// for the content and for the scroll area, so the widget is built again
    /// when they change (see `BuildContext::geometry`).
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let (limit_x, limit_y) = scroll_limits(ctx.geometry());
        let mut output =
            BuildOutput::new().with_key_child(CONTENT.clone(), self.content.clone())?;
        let bar_x = Self::bar(Axis::X, self.effective_x_policy(), limit_x, self.scroll_x())?;
        if let Some(bar) = bar_x {
            let bar = bar.on_value_change_requested(ctx, Self::bar_x_change_requested);
            output = output.with_child(bar.with_key(&*BAR_X).arc())?;
        }
        let bar_y = Self::bar(Axis::Y, self.y_policy(), limit_y, self.scroll_y())?;
        if let Some(bar) = bar_y {
            let bar = bar.on_value_change_requested(ctx, Self::bar_y_change_requested);
            output = output.with_child(bar.with_key(BAR_Y.clone()).arc())?;
        }
        Ok(output)
    }
}

impl WidgetWithScrollRequests for ScrollArea {
    /// Moves the content so that the rect is shown (see `SystemContext::scroll_to_rect`),
    /// with 3 logical pixels around it where the shown part has a place for them.
    fn scroll_to_rect(&mut self, event: Event<'_, Rect>) -> anyhow::Result<()> {
        let Some(geometry) = event.geometry() else {
            return Ok(());
        };
        let scale = event
            .style()
            .map_or(1.0, |style| style.inherited().total_scale());
        let margin = SCROLL_TO_RECT_MARGIN.lpx().to_physical(scale).to_i32();
        let (limit_x, limit_y) = scroll_limits(Some(geometry));
        let (rect, viewport) = (*event.data(), viewport(geometry));
        let delta_x = scroll_delta_with_margin(
            rect.left().to_i32(),
            rect.right().to_i32(),
            viewport.left().to_i32(),
            viewport.right().to_i32(),
            margin,
        );
        let delta_y = scroll_delta_with_margin(
            rect.top().to_i32(),
            rect.bottom().to_i32(),
            viewport.top().to_i32(),
            viewport.bottom().to_i32(),
            margin,
        );
        // A position outside of the range is shown as the closest one in the range.
        // It's kept if the shown position doesn't change.
        let shown_x = self.scroll_x().clamp(0, limit_x);
        let shown_y = self.scroll_y().clamp(0, limit_y);
        let scroll_x = shown_x.saturating_add(delta_x).clamp(0, limit_x);
        let scroll_y = shown_y.saturating_add(delta_y).clamp(0, limit_y);
        if scroll_x != shown_x {
            self.scroll_x.set_or_emit(scroll_x);
        }
        if scroll_y != shown_y {
            self.scroll_y.set_or_emit(scroll_y);
        }
        Ok(())
    }
}

impl WidgetWithSizeHint for ScrollArea {
    /// The preferred size is the one of the grid: the content and the scroll bars
    /// that are always shown. The area can be smaller than its content, but not smaller
    /// than its scroll bars, so the minimal size is the sum of their minimal sizes.
    /// A scroll bar that is never shown is not built.
    ///
    /// If the vertical scroll bar is shown as needed and the content is taller than
    /// the height of the request, the preferred width includes the vertical scroll bar:
    /// the content doesn't have to be scrolled horizontally because of it.
    fn size_hint(&self, request: &mut SizeHintRequest<'_>) -> anyhow::Result<SizeHint> {
        let zero = PhysicalPixels::ZERO;
        if let Some(height) = request.height() {
            let mut hint = request.unrestricted_hint();
            let extra = self.bar_y_width_for_height(request, height);
            hint.preferred = Size::new(hint.preferred.x() + extra, zero);
            return Ok(hint);
        }
        let is_horizontal = request.width().is_none();
        let mut min = zero;
        for key in [&*BAR_X, &*BAR_Y] {
            let Some(width) = request.child_width_hint(key) else {
                continue;
            };
            min += if is_horizontal {
                width.min
            } else {
                let height = request.child_height_hint(key, width.min);
                height.map_or(zero, |height| height.min)
            };
        }
        let min = if is_horizontal {
            Size::new(min, zero)
        } else {
            Size::new(zero, min)
        };
        Ok(SizeHint {
            min,
            preferred: request.default_hint().preferred,
        })
    }

    fn width_depends_on_height(&self) -> bool {
        true
    }
}

impl WidgetWithLayout for ScrollArea {
    /// Chooses which scroll bars are shown, gives the rest of the area to the content
    /// and moves the content according to `scroll_x` and `scroll_y`.
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        // A scroll bar is not in the layout if it's not built or if it's hidden
        // by the stylesheet.
        let bar_x_size = ctx.preferred_size(&BAR_X);
        let bar_y_size = ctx.preferred_size(&BAR_Y);
        let content_size = ctx.preferred_size(&CONTENT);
        let expanding = |axis| ctx.is_expanding(&CONTENT, axis).unwrap_or(false);
        let input = PlanInput {
            area: ctx.content_rect(),
            x_policy: if bar_x_size.is_some() {
                self.effective_x_policy()
            } else {
                ScrollBarPolicy::AlwaysOff
            },
            y_policy: if bar_y_size.is_some() {
                self.y_policy()
            } else {
                ScrollBarPolicy::AlwaysOff
            },
            allow_expand_x: self.allow_expand_x(),
            bar_x_height: bar_x_size.unwrap_or_default().y(),
            bar_y_width: bar_y_size.unwrap_or_default().x(),
            content_width: content_size.unwrap_or_default().x(),
            expanding_x: expanding(Axis::X),
            expanding_y: expanding(Axis::Y),
            scroll_x: self.scroll_x(),
            scroll_y: self.scroll_y(),
        };
        let plan = plan(&input, &mut |width| {
            ctx.preferred_height(&CONTENT, width).unwrap_or_default()
        });
        if content_size.is_some() {
            ctx.set_rect(&CONTENT, plan.content)?;
            ctx.set_clip(&CONTENT, Some(plan.viewport))?;
        }
        if bar_x_size.is_some() {
            ctx.set_rect(&BAR_X, plan.bar_x)?;
        }
        if bar_y_size.is_some() {
            ctx.set_rect(&BAR_Y, plan.bar_y)?;
        }
        Ok(())
    }
}

impl WidgetWithMouseEvents for ScrollArea {
    /// Moves the content by the scrolled distance in physical pixels.
    /// The event is always consumed.
    fn mouse_scroll(&mut self, event: Event<'_, MouseScrollEvent>) -> anyhow::Result<bool> {
        let (limit_x, limit_y) = scroll_limits(event.geometry());
        let line_height = event.style().map(|style| {
            let style = style.inherited();
            style.line_height().to_physical(style.total_scale())
        });
        let (delta_x, delta_y) = event.data().pixel_delta(line_height.unwrap_or_default());
        let scrolled = |scroll: i32, limit: i32, delta: f64| {
            let scroll = i64::from(scroll.clamp(0, limit)).saturating_sub(delta.round() as i64);
            // The result is between two `i32` values.
            scroll.clamp(0, limit.into()) as i32
        };
        let scroll_x = scrolled(self.scroll_x(), limit_x, delta_x);
        let scroll_y = scrolled(self.scroll_y(), limit_y, delta_y);
        self.scroll_x.set_or_emit(scroll_x);
        self.scroll_y.set_or_emit(scroll_y);
        Ok(true)
    }
}
