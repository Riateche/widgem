use {
    crate::{
        declarative::{
            accessibility::{
                Accessibility, AccessibilityNodes, AccessibilityQuery, ActionData, ActionRequest,
                WidgetWithAccessibility,
            },
            bind::Bind,
            build_context::BuildContext,
            build_output::BuildOutput,
            event::Event,
            input::{
                KeyEvents, KeyboardInput, MouseEvents, MouseGrabLostEvent, MouseInputEvent,
                MouseMoveEvent, MouseScrollEvent, WidgetWithKeyEvents, WidgetWithMouseEvents,
            },
            key::Key,
            layout::{ArrangeContext, WidgetWithLayout},
            property::{ObservableProperty, Property},
            style::{Style, WidgetWithItemStyle, WidgetWithStyle, values::SizePolicy},
            widget::{Build, TypeMismatch, UpdateFlags, Widget, WidgetCommon},
            widgets::Button,
        },
        types::{Axis, PhysicalPixels, Point, Rect, Size},
    },
    anyhow::bail,
    derive_more::Debug,
    std::{
        cmp::{max, min},
        ops::RangeInclusive,
    },
    winit::{
        event::{ElementState, MouseButton, MouseScrollDelta},
        keyboard::{self, NamedKey},
    },
};

#[cfg(test)]
mod tests;

// Keys of the children. A child is drawn over the children with smaller keys.
// The grip is the last one: its border may overlap the borders of all other parts
// and may have a different color.
const DECREASE: &str = "1 decrease";
const PAGER: &str = "2 pager";
const INCREASE: &str = "3 increase";
const GRIP: &str = "4 grip";

/// A scroll bar: selects an integer from a range.
///
/// Builds a `Button` for each of its parts:
///
/// - two arrows that change the value by `step`;
/// - a grip that shows the value and can be dragged with the mouse;
/// - a pager: the area where the grip moves. Pressing it moves the grip by a page
///   towards the mouse pointer. A page is the length of the scroll bar in physical pixels.
///
/// The arrows and the pager keep changing the value while they are held down.
/// The value can also be changed with the mouse wheel and with the keyboard:
/// the arrow keys, Page Up, Page Down, Home and End.
///
/// The length of the grip is chosen as if the scroll bar scrolled a content in a viewport
/// of the same length as the scroll bar, and the size of `value_range` was the length
/// of the part of the content that doesn't fit. The preferred size of the grip,
/// normally specified by the stylesheet, is its minimal length. If the range has only one value,
/// there is no grip.
///
/// When the user changes the value, the widget changes `value` or, if it's specified,
/// emits `value_change_requested` (see `ObservableProperty`).
///
/// If `value` is not specified, it's the start of `value_range` until the user changes it.
/// If the owner specifies another range that doesn't contain the current value,
/// the value is replaced with the closest value of the range.
///
/// The parts have these CSS classes:
///
/// | Part            | Horizontal                      | Vertical                        |
/// |-----------------|---------------------------------|---------------------------------|
/// | Decrease button | `scroll_left`                   | `scroll_up`                     |
/// | Pager           | `scroll_pager` `scroll_pager_x` | `scroll_pager` `scroll_pager_y` |
/// | Grip            | `scroll_grip_x`                 | `scroll_grip_y`                 |
/// | Increase button | `scroll_right`                  | `scroll_down`                   |
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground)]
#[provide_extensions(WidgetWithLayout)]
#[custom_update(Self::update_fields)]
#[skip(new)]
pub struct ScrollBar {
    /// Direction of the scroll bar: `Axis::X` for a horizontal one.
    #[property(required, copy)]
    axis: Property<Axis>,
    /// The values that can be selected. The end is never less than the start.
    #[property(required)]
    value_range: Property<RangeInclusive<i32>>,
    /// The selected value. It's always in `value_range`. Default is the start of the range.
    #[property(skip_builder)]
    value: ObservableProperty<i32>,
    /// How much the arrow buttons and the arrow keys change the value. Default is 5.
    step: Property<i32>,
    #[provide_extension]
    #[debug(skip)]
    mouse_events: MouseEvents,
    #[provide_extension]
    #[debug(skip)]
    key_events: KeyEvents,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[provide_extension]
    #[debug(skip)]
    accessibility: Accessibility,
    /// Exists while the grip is held down with the mouse.
    drag: Option<Drag>,
    /// Exists while the pager is held down with the mouse.
    paging: Option<Paging>,
    #[debug(skip)]
    common: WidgetCommon,
}

/// Sizes and positions of a `ScrollBar` and its parts, as calculated by the layout.
/// An event handler gets them from its event: they are not stored in the widget.
#[derive(Debug, Clone, Copy, Default)]
struct Arranged {
    /// Length of the scroll bar.
    length: PhysicalPixels,
    line_height: PhysicalPixels,
    pager: Rect,
    /// Empty if the grip is not shown.
    grip: Rect,
}

impl Arranged {
    /// Returns what the layout has calculated for the scroll bar that handles `event`.
    /// Everything that is not known (e.g. before the first layout) is zero.
    fn new<E>(axis: Axis, event: &Event<'_, E>) -> Self {
        let mut arranged = Self::default();
        if let Some(style) = event.style() {
            let style = style.inherited();
            arranged.line_height = style.line_height().to_physical(style.total_scale());
        }
        if let Some(geometry) = event.geometry() {
            arranged.length = length(axis, geometry.size());
            arranged.pager = geometry.child_rect(&Key::from(PAGER)).unwrap_or_default();
            arranged.grip = geometry.child_rect(&Key::from(GRIP)).unwrap_or_default();
        }
        arranged
    }
}

/// Movement of the grip with the mouse. All positions are along the axis of the scroll bar,
/// in its coordinates.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Position of the mouse pointer when the grip was pressed.
    pointer: PhysicalPixels,
    /// Position of the grip relative to the pager when the grip was pressed.
    grip_offset: PhysicalPixels,
    /// The value when the grip was pressed.
    value: i32,
}

/// Movement of the grip by pages.
#[derive(Debug, Clone, Copy)]
struct Paging {
    /// Position of the mouse pointer along the axis of the scroll bar, in its coordinates.
    pointer: PhysicalPixels,
    /// Whether the value increases.
    is_forward: bool,
}

/// Returns the coordinate of a point along the axis.
fn along(axis: Axis, point: Point) -> PhysicalPixels {
    match axis {
        Axis::X => point.x(),
        Axis::Y => point.y(),
    }
}

/// Returns the coordinate of a point across the axis.
fn across(axis: Axis, point: Point) -> PhysicalPixels {
    match axis {
        Axis::X => point.y(),
        Axis::Y => point.x(),
    }
}

/// Returns the size along the axis.
fn length(axis: Axis, size: Size) -> PhysicalPixels {
    match axis {
        Axis::X => size.x(),
        Axis::Y => size.y(),
    }
}

/// Creates a rect from the positions where it starts and ends along the axis and across it.
fn rect_along(
    axis: Axis,
    (start, end): (PhysicalPixels, PhysicalPixels),
    (cross_start, cross_end): (PhysicalPixels, PhysicalPixels),
) -> Rect {
    match axis {
        Axis::X => Rect::from_x1y1x2y2(start, cross_start, end, cross_end),
        Axis::Y => Rect::from_x1y1x2y2(cross_start, start, cross_end, end),
    }
}

impl ScrollBar {
    /// Creates a new `ScrollBar`.
    ///
    /// `value_range` contains the values that can be selected.
    /// The default value is the start of the range.
    ///
    /// Returns an error if the end of the range is less than the start.
    pub fn new(axis: Axis, value_range: RangeInclusive<i32>) -> anyhow::Result<Self> {
        if value_range.start() > value_range.end() {
            bail!("invalid range of a scroll bar: {value_range:?}");
        }
        let start = *value_range.start();
        Ok(Self {
            axis: Property::specified(axis),
            value_range: Property::specified(value_range),
            value: ObservableProperty::unspecified(start),
            step: Property::unspecified(5),
            mouse_events: MouseEvents::default(),
            key_events: KeyEvents::default(),
            style: Style::default(),
            accessibility: Accessibility::default(),
            drag: None,
            paging: None,
            common: WidgetCommon::default(),
        })
    }

    /// The selected value. Default is the start of `value_range`.
    ///
    /// Returns an error if the value is not in `value_range`.
    pub fn with_value(mut self, value: i32) -> anyhow::Result<Self> {
        if !self.value_range().contains(&value) {
            bail!(
                "value of a scroll bar is not in the range {:?}: {value}",
                self.value_range()
            );
        }
        self.value.specify(value);
        Ok(self)
    }

    /// Binds `value` to a place in the widget being built (see `bind!`): specifies
    /// the value stored there and stores the value requested by the user there.
    ///
    /// Returns an error if the value is not in `value_range`.
    pub fn bind_value<W: Widget>(
        self,
        ctx: &BuildContext<'_>,
        bind: Bind<W, i32>,
    ) -> anyhow::Result<Self> {
        Ok(self
            .with_value(*bind.value())?
            .on_value_change_requested(ctx, bind.into_handler()))
    }

    /// Returns the value or, if it's not in the range, the closest value of the range.
    fn value_in_range(&self) -> i32 {
        let (start, end) = self.range();
        self.value().clamp(start, end)
    }

    /// Implementation of `Widget::update`. Keeps the value in the range.
    fn update_fields(
        &mut self,
        new: &dyn Widget,
        _event: Event<'_, ()>,
    ) -> Result<UpdateFlags, TypeMismatch> {
        let Self {
            axis,
            value_range,
            value,
            step,
            mouse_events,
            key_events,
            style,
            accessibility,
            drag: _,
            paging: _,
            common,
        } = new.downcast_ref::<Self>().ok_or(TypeMismatch)?;
        let mut flags = UpdateFlags::default();
        flags |= self.axis.update(axis);
        flags |= self.value_range.update(value_range);
        flags |= self.value.update(value);
        flags |= self.step.update(step);
        flags |= self.mouse_events.update(mouse_events);
        flags |= self.key_events.update(key_events);
        flags |= self.style.update(style);
        flags |= self.accessibility.update(accessibility);
        flags |= self.common.update(common);

        // A value taken from `new` is in the range already. But if the value was not specified
        // before either, it's retained, and the new range may not contain it.
        if !self.value.is_specified() {
            self.value.set_or_emit(self.value_in_range());
        }
        Ok(flags)
    }

    /// Returns the start and the end of the range. The end is never less than the start.
    fn range(&self) -> (i32, i32) {
        let range = self.value_range();
        (*range.start(), *range.end())
    }

    /// Changes the value as requested by the user. A value outside of the range
    /// is replaced with the closest value of the range.
    fn change_value(&mut self, value: i64) {
        let (start, end) = self.range();
        // The result is between two `i32` values.
        let value = value.clamp(start.into(), end.into()) as i32;
        self.value.set_or_emit(value);
    }

    /// Changes the value as requested by the user by adding `delta` to it.
    fn change_value_by(&mut self, delta: i64) {
        self.change_value(i64::from(self.value()).saturating_add(delta));
    }

    fn increase(&mut self) {
        self.change_value_by(self.step().into());
    }

    fn decrease(&mut self) {
        self.change_value_by(-i64::from(self.step()));
    }

    /// Returns what the layout has calculated for the scroll bar,
    /// which handles `event`.
    fn arranged<E>(&self, event: &Event<'_, E>) -> Arranged {
        Arranged::new(self.axis(), event)
    }

    /// How much the value changes when the user scrolls by a page.
    fn page_step(arranged: &Arranged) -> i64 {
        // The length is zero before the first layout.
        max(arranged.length.to_i32(), 1).into()
    }

    fn page_forward(&mut self, arranged: &Arranged) {
        self.change_value_by(Self::page_step(arranged));
    }

    fn page_back(&mut self, arranged: &Arranged) {
        self.change_value_by(-Self::page_step(arranged));
    }

    /// The largest offset of the grip relative to the pager.
    fn max_grip_offset(&self, arranged: &Arranged) -> PhysicalPixels {
        length(self.axis(), arranged.pager.size()) - length(self.axis(), arranged.grip.size())
    }

    /// Moves the grip by a page if the pager is held down and the grip has not
    /// reached the mouse pointer.
    fn page_to_pointer(&mut self, arranged: &Arranged) {
        let Some(paging) = self.paging else {
            return;
        };
        let grip = arranged.grip;
        if paging.is_forward {
            if paging.pointer >= along(self.axis(), grip.bottom_right()) {
                self.page_forward(arranged);
            }
        } else if paging.pointer < along(self.axis(), grip.top_left()) {
            self.page_back(arranged);
        }
    }

    fn decrease_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.decrease();
        Ok(())
    }

    fn increase_triggered(&mut self, _event: Event<'_, ()>) -> anyhow::Result<()> {
        self.increase();
        Ok(())
    }

    /// Handles the pager being pressed or repeating.
    ///
    /// The event of a press comes after `pager_input`, which has stored
    /// the position of the pointer.
    fn pager_triggered(&mut self, event: Event<'_, ()>) -> anyhow::Result<()> {
        self.page_to_pointer(&self.arranged(&event));
        Ok(())
    }

    /// Tracks the pointer while the pager is held down. Called before the pager
    /// handles the event; doesn't consume it. The paging itself is done
    /// in `pager_triggered`.
    fn pager_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let arranged = self.arranged(&event);
        let input = event.data();
        if input.button() != MouseButton::Left {
            return Ok(false);
        }
        match input.state() {
            ElementState::Pressed => {
                let pointer = along(self.axis(), arranged.pager.top_left() + input.pos());
                self.paging = Some(Paging {
                    pointer,
                    is_forward: pointer >= along(self.axis(), arranged.grip.bottom_right()),
                });
            }
            ElementState::Released => self.paging = None,
        }
        Ok(false)
    }

    fn pager_mouse_moved(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        let arranged = self.arranged(&event);
        if let Some(paging) = &mut self.paging {
            let pos = arranged.pager.top_left() + event.data().pos();
            paging.pointer = along(*self.axis.get(), pos);
        }
        Ok(false)
    }

    fn pager_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.paging = None;
        Ok(())
    }

    fn grip_input(&mut self, event: Event<'_, MouseInputEvent>) -> anyhow::Result<bool> {
        let input = event.data();
        if input.button() != MouseButton::Left {
            return Ok(false);
        }
        let arranged = self.arranged(&event);
        let grip = arranged.grip.top_left();
        self.drag = match input.state() {
            ElementState::Pressed => Some(Drag {
                pointer: along(self.axis(), grip + input.pos()),
                grip_offset: along(self.axis(), grip)
                    - along(self.axis(), arranged.pager.top_left()),
                value: self.value(),
            }),
            ElementState::Released => None,
        };
        Ok(false)
    }

    fn grip_mouse_moved(&mut self, event: Event<'_, MouseMoveEvent>) -> anyhow::Result<bool> {
        let Some(drag) = self.drag else {
            return Ok(false);
        };
        let arranged = self.arranged(&event);
        let max_offset = self.max_grip_offset(&arranged);
        if max_offset <= PhysicalPixels::ZERO {
            // The grip cannot be moved.
            return Ok(false);
        }
        let pos = arranged.grip.top_left() + event.data().pos();
        let offset = drag.grip_offset + along(self.axis(), pos) - drag.pointer;
        let offset = offset.clamp(PhysicalPixels::ZERO, max_offset);
        let value = if offset == drag.grip_offset {
            // Several values can have the same position of the grip.
            drag.value.into()
        } else {
            let (start, end) = self.range();
            let range = f64::from(end) - f64::from(start);
            let ratio = f64::from(offset.to_i32()) / f64::from(max_offset.to_i32());
            i64::from(start) + (ratio * range).round() as i64
        };
        self.change_value(value);
        Ok(false)
    }

    fn grip_grab_lost(&mut self, _event: Event<'_, MouseGrabLostEvent>) -> anyhow::Result<()> {
        self.drag = None;
        Ok(())
    }

    /// Creates a button for a part of the scroll bar. `cell` is its position
    /// along the axis in the grid, starting from 1.
    fn part(&self, text: &'static str, class: &'static str, cell: i32) -> Button {
        // The keyboard focus and the accessibility are handled by the scroll bar itself.
        let button = Button::new(text)
            .with_text_visible(false)
            .with_focusable(false)
            .with_accessibility_enabled(false)
            .with_class(class);
        match self.axis() {
            Axis::X => button.with_grid_column(cell).with_grid_row(1),
            Axis::Y => button.with_grid_column(1).with_grid_row(cell),
        }
    }
}

impl Build for ScrollBar {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let value = self.value();
        let (start, end) = self.range();

        let (decrease, increase) = match self.axis() {
            Axis::X => (
                self.part("scroll left", "scroll_left", 1),
                self.part("scroll right", "scroll_right", 3),
            ),
            Axis::Y => (
                self.part("scroll up", "scroll_up", 1),
                self.part("scroll down", "scroll_down", 3),
            ),
        };
        let (pager_class, grip_class) = match self.axis() {
            Axis::X => ("scroll_pager_x", "scroll_grip_x"),
            Axis::Y => ("scroll_pager_y", "scroll_grip_y"),
        };
        let pager = self
            .part("scroll pager", "scroll_pager", 2)
            .with_class(pager_class);
        let pager = match self.axis() {
            Axis::X => pager.with_size_policy_x(SizePolicy::Expanding),
            Axis::Y => pager.with_size_policy_y(SizePolicy::Expanding),
        };

        let decrease = decrease
            .with_enabled(value > start)
            .with_auto_repeat(true)
            .with_trigger_on_press(true)
            .on_triggered(ctx, Self::decrease_triggered);
        let increase = increase
            .with_enabled(value < end)
            .with_auto_repeat(true)
            .with_trigger_on_press(true)
            .on_triggered(ctx, Self::increase_triggered);
        let pager = pager
            .with_enabled(start < end)
            .with_auto_repeat(true)
            .with_trigger_on_press(true)
            .on_triggered(ctx, Self::pager_triggered)
            .before_mouse_input(ctx, Self::pager_input)
            .before_mouse_move(ctx, Self::pager_mouse_moved)
            .after_mouse_grab_lost(ctx, Self::pager_grab_lost);
        // `arrange` chooses the position and the size of the grip.
        let grip = self
            .part("scroll grip", grip_class, 2)
            .with_mouse_leave_sensitive(false)
            .before_mouse_input(ctx, Self::grip_input)
            .before_mouse_move(ctx, Self::grip_mouse_moved)
            .after_mouse_grab_lost(ctx, Self::grip_grab_lost);

        BuildOutput::new()
            .with_child(DECREASE, decrease.arc())?
            .with_child(PAGER, pager.arc())?
            .with_child(INCREASE, increase.arc())?
            .with_child(GRIP, grip.arc())
    }
}

impl WidgetWithLayout for ScrollBar {
    /// Places the grip over the pager according to the value,
    /// and gives all parts the same size across the axis.
    fn arrange(&self, ctx: &mut ArrangeContext<'_>) -> anyhow::Result<()> {
        let axis = self.axis();
        let bar_length = length(axis, ctx.size());

        // A part can be hidden by the stylesheet. Then it's not in the layout.
        let parts: Vec<(Key, Rect)> = [DECREASE, PAGER, INCREASE, GRIP]
            .into_iter()
            .map(Key::from)
            .filter_map(|key| {
                let rect = ctx.rect(&key)?;
                Some((key, rect))
            })
            .collect();
        let visible = || parts.iter().filter(|(_, rect)| !rect.is_empty());
        let cross_start = visible().map(|(_, rect)| across(axis, rect.top_left()));
        let cross_end = visible().map(|(_, rect)| across(axis, rect.bottom_right()));
        let cross = (
            cross_start.min().unwrap_or_default(),
            cross_end.max().unwrap_or_default(),
        );
        for (key, rect) in &parts {
            let extent = (
                along(axis, rect.top_left()),
                along(axis, rect.bottom_right()),
            );
            ctx.set_rect(key, rect_along(axis, extent, cross))?;
        }

        let Some(pager) = ctx.rect(&Key::from(PAGER)) else {
            return Ok(());
        };
        let grip_key = Key::from(GRIP);
        let Some(grip_size) = ctx.preferred_size(&grip_key) else {
            return Ok(());
        };
        // Empty if the grip is not shown.
        let mut grip = Rect::default();
        let (start, end) = self.range();
        if start < end {
            let range = f64::from(end) - f64::from(start);
            let bar_length = f64::from(bar_length.to_i32());
            let pager_length = length(axis, pager.size());
            let visible_ratio = bar_length / (bar_length + range);
            let grip_length = pager_length.mul_f32_round(visible_ratio as f32);
            let grip_length = min(max(grip_length, length(axis, grip_size)), pager_length);
            let value_ratio = (f64::from(self.value()) - f64::from(start)) / range;
            let grip_offset = (pager_length - grip_length).mul_f32_round(value_ratio as f32);
            let grip_start = along(axis, pager.top_left()) + grip_offset;
            let extent = (grip_start, grip_start + grip_length);
            grip = rect_along(axis, extent, cross);
        }
        ctx.set_rect(&grip_key, grip)
    }
}

impl WidgetWithMouseEvents for ScrollBar {
    /// Changes the value by the scrolled distance in physical pixels. If it's scrolled
    /// in both directions, the larger distance is used, regardless of the axis.
    fn mouse_scroll(&mut self, event: Event<'_, MouseScrollEvent>) -> anyhow::Result<bool> {
        let arranged = self.arranged(&event);
        let (x, y) = match event.data().delta() {
            MouseScrollDelta::LineDelta(x, y) => {
                let line_height = f64::from(arranged.line_height.to_i32());
                (f64::from(x) * line_height, f64::from(y) * line_height)
            }
            MouseScrollDelta::PixelDelta(delta) => (delta.x, delta.y),
        };
        let delta = if x.abs() > y.abs() { x } else { y };
        self.change_value_by(-delta.round() as i64);
        Ok(true)
    }
}

impl WidgetWithKeyEvents for ScrollBar {
    /// All arrow keys work regardless of the axis.
    fn keyboard_input(&mut self, event: Event<'_, KeyboardInput>) -> anyhow::Result<bool> {
        let arranged = self.arranged(&event);
        let input = event.data();
        if !input.is_pressed() {
            return Ok(false);
        }
        let keyboard::Key::Named(key) = input.logical_key else {
            return Ok(false);
        };
        let (start, end) = self.range();
        match key {
            NamedKey::ArrowRight | NamedKey::ArrowDown => self.increase(),
            NamedKey::ArrowLeft | NamedKey::ArrowUp => self.decrease(),
            NamedKey::PageDown => self.page_forward(&arranged),
            NamedKey::PageUp => self.page_back(&arranged),
            NamedKey::Home => self.change_value(start.into()),
            NamedKey::End => self.change_value(end.into()),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl WidgetWithAccessibility for ScrollBar {
    /// Returns a node with the role of a scroll bar and its value.
    fn accessibility_nodes(
        &self,
        _event: Event<'_, AccessibilityQuery>,
    ) -> anyhow::Result<Option<AccessibilityNodes>> {
        let (start, end) = self.range();
        let mut node = accesskit::Node::new(accesskit::Role::ScrollBar);
        node.set_orientation(match self.axis() {
            Axis::X => accesskit::Orientation::Horizontal,
            Axis::Y => accesskit::Orientation::Vertical,
        });
        node.set_numeric_value(self.value().into());
        node.set_min_numeric_value(start.into());
        node.set_max_numeric_value(end.into());
        node.set_numeric_value_step(self.step().into());
        node.add_action(accesskit::Action::Increment);
        node.add_action(accesskit::Action::Decrement);
        node.add_action(accesskit::Action::SetValue);
        Ok(Some(node.into()))
    }

    /// Changes the value like the user does: by `step`, or to the requested value.
    ///
    /// Returns an error if it's another action or if the data of the request is not
    /// what the action requires.
    fn action_request(&mut self, event: Event<'_, ActionRequest>) -> anyhow::Result<()> {
        let request = event.data();
        match (request.action, &request.data) {
            (accesskit::Action::Increment, None) => self.increase(),
            (accesskit::Action::Decrement, None) => self.decrease(),
            (
                accesskit::Action::SetValue,
                Some(ActionData::Other(accesskit::ActionData::NumericValue(value))),
            ) => {
                if !value.is_finite() {
                    bail!("invalid value of a scroll bar: {value}");
                }
                self.change_value(value.round() as i64);
            }
            (
                action @ (accesskit::Action::Increment
                | accesskit::Action::Decrement
                | accesskit::Action::SetValue),
                data,
            ) => bail!("unexpected data of {action:?}: {data:?}"),
            (action, _) => bail!("unsupported action of a scroll bar: {action:?}"),
        }
        Ok(())
    }
}
