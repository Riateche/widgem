use {
    super::*,
    crate::{
        app::App,
        build_output::BuildOutput,
        event::Event,
        input::KeyboardInput,
        key::KeyPath,
        test_widgets::test_app,
        widget::{Build, WidgetCommon},
        widgets::Text,
    },
    anyhow::Context,
    derive_more::Debug,
    winit::{
        event::ElementState,
        keyboard::{ModifiersState, NamedKey},
    },
};

/// A menu item that does nothing itself.
#[derive(Debug, Clone, Default, Widget)]
struct Item {
    #[derive_extension]
    #[debug(skip)]
    events: MenuItemEvents,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Build for Item {
    fn build(&self, _ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        Ok(BuildOutput::new())
    }
}

/// Builds an `Item` and lists the events that it has emitted.
#[derive(Debug, Clone, Default, Widget)]
struct Host {
    /// Whether the handlers are registered for a copy of a built item
    /// of an unknown type instead of using the builder methods.
    erased: bool,
    log: Vec<&'static str>,
    /// The texts that `text_typed` was emitted with.
    typed: Vec<String>,
    #[debug(skip)]
    common: WidgetCommon,
}

impl Host {
    fn report(name: &'static str) -> impl Handler<Self, ()> {
        move |this: &mut Self, _| {
            this.log.push(name);
            Ok(())
        }
    }

    fn text_typed(&mut self, event: Event<'_, String>) -> anyhow::Result<()> {
        self.log.push("typed");
        self.typed.push(event.into_data());
        Ok(())
    }
}

impl Build for Host {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        if self.erased {
            let built = Item::new().arc();
            let mut copy = built.clone_box();
            let item = copy.as_menu_item_mut().context("not a menu item")?;
            let events = AsMut::<MenuItemEvents>::as_mut(item);
            events.triggered.add_handler(ctx, Self::report("triggered"));
            events
                .current_requested
                .add_handler(ctx, Self::report("current"));
            events
                .previous_item_requested
                .add_handler(ctx, Self::report("previous"));
            events
                .next_item_requested
                .add_handler(ctx, Self::report("next"));
            events
                .close_requested
                .add_handler(ctx, Self::report("close"));
            events.text_typed.add_handler(ctx, Self::text_typed);
            return Ok(copy.into_arc().into());
        }
        let item = Item::new()
            .on_triggered(ctx, Self::report("triggered"))
            .on_current_requested(ctx, Self::report("current"))
            .on_previous_item_requested(ctx, Self::report("previous"))
            .on_next_item_requested(ctx, Self::report("next"))
            .on_close_requested(ctx, Self::report("close"))
            .on_text_typed(ctx, Self::text_typed);
        Ok(item.arc().into())
    }
}

fn path(path: &str) -> KeyPath {
    path.parse().unwrap()
}

/// Events of the item built by the host.
fn events(app: &App) -> &MenuItemEvents {
    let item = app.ui().widget_at::<Item>(&path(".#0")).unwrap();
    item.as_ref()
}

/// Handles the emitted events and returns what the host has listed since the previous call.
fn reports(app: &mut App) -> Vec<&'static str> {
    app.process_events().unwrap();
    let root = app.ui().root();
    let host = app.ui_mut().widget_mut(root).unwrap();
    std::mem::take(&mut host.downcast_mut::<Host>().unwrap().log)
}

#[test]
fn builder_methods_register_handlers() {
    let mut app = test_app(Host::default()).unwrap();
    assert!(reports(&mut app).is_empty());

    events(&app).triggered.emit(());
    assert_eq!(reports(&mut app), ["triggered"]);
    events(&app).current_requested.emit(());
    assert_eq!(reports(&mut app), ["current"]);
    events(&app).previous_item_requested.emit(());
    assert_eq!(reports(&mut app), ["previous"]);
    events(&app).next_item_requested.emit(());
    assert_eq!(reports(&mut app), ["next"]);
    events(&app).close_requested.emit(());
    assert_eq!(reports(&mut app), ["close"]);
    events(&app).text_typed.emit("ab".into());
    assert_eq!(reports(&mut app), ["typed"]);
    let host = app.ui().widget_at::<Host>(&path("root")).unwrap();
    assert_eq!(host.typed, ["ab"]);
}

#[test]
fn item_has_no_search_text_by_default() {
    assert_eq!(Item::new().search_text(), None);
}

#[test]
fn handlers_can_be_registered_for_item_of_unknown_type() {
    let host = Host {
        erased: true,
        ..Host::default()
    };
    let mut app = test_app(host).unwrap();
    let events = events(&app);
    events.triggered.emit(());
    events.current_requested.emit(());
    events.previous_item_requested.emit(());
    events.next_item_requested.emit(());
    events.close_requested.emit(());
    assert_eq!(
        reports(&mut app),
        ["triggered", "current", "previous", "next", "close"]
    );
}

#[test]
fn update_replaces_handlers() {
    let mut app = test_app(Host::default()).unwrap();
    let registered = events(&app).clone();
    let mut events = MenuItemEvents::default();
    assert_eq!(events.triggered.receiver_count(), 0);

    assert_eq!(events.update(&registered), UpdateFlags::empty());
    assert_eq!(events.triggered.receiver_count(), 1);
    assert_eq!(events.current_requested.receiver_count(), 1);
    assert_eq!(events.previous_item_requested.receiver_count(), 1);
    assert_eq!(events.next_item_requested.receiver_count(), 1);
    assert_eq!(events.close_requested.receiver_count(), 1);
    assert_eq!(events.text_typed.receiver_count(), 1);
    events.next_item_requested.emit(());
    assert_eq!(reports(&mut app), ["next"]);

    assert_eq!(
        events.update(&MenuItemEvents::default()),
        UpdateFlags::empty()
    );
    assert_eq!(events.triggered.receiver_count(), 0);
    assert_eq!(events.close_requested.receiver_count(), 0);
    assert_eq!(events.text_typed.receiver_count(), 0);
}

#[test]
fn only_menu_items_are_returned_as_menu_items() {
    let mut item = Item::new().boxed();
    assert!(item.as_menu_item().is_some());
    assert!(item.as_menu_item_mut().is_some());
    assert!(Item::new().arc().as_menu_item().is_some());

    let mut text = Text::new().boxed();
    assert!(text.as_menu_item().is_none());
    assert!(text.as_menu_item_mut().is_none());
}

#[test]
fn debug_does_not_show_handlers() {
    assert_eq!(
        format!("{:?}", MenuItemEvents::default()),
        "MenuItemEvents { .. }"
    );
}

#[test]
fn menu_keys() {
    let pressed = |key| KeyboardInput::named(key, ElementState::Pressed);
    let menu_key = |key| MenuKey::new(&pressed(key));
    assert_eq!(menu_key(NamedKey::ArrowUp), Some(MenuKey::PreviousItem));
    assert_eq!(menu_key(NamedKey::ArrowDown), Some(MenuKey::NextItem));
    assert_eq!(menu_key(NamedKey::Tab), Some(MenuKey::NextItem));
    assert_eq!(menu_key(NamedKey::Escape), Some(MenuKey::Close));
    let shift_tab = pressed(NamedKey::Tab).with_modifiers(ModifiersState::SHIFT);
    assert_eq!(MenuKey::new(&shift_tab), Some(MenuKey::PreviousItem));
    // The other modifiers don't change the meaning of a key.
    let control_down = pressed(NamedKey::ArrowDown).with_modifiers(ModifiersState::CONTROL);
    assert_eq!(MenuKey::new(&control_down), Some(MenuKey::NextItem));

    for key in [NamedKey::Enter, NamedKey::Space, NamedKey::ArrowLeft] {
        assert_eq!(menu_key(key), None, "{key:?}");
    }
    for key in [NamedKey::ArrowUp, NamedKey::Tab, NamedKey::Escape] {
        let released = KeyboardInput::named(key, ElementState::Released);
        assert_eq!(MenuKey::new(&released), None, "{key:?}");
    }
}
