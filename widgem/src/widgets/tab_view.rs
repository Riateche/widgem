use {
    crate::{
        build_context::BuildContext,
        build_output::BuildOutput,
        event::Event,
        input::WidgetWithKeyEvents,
        property::{ObservableProperty, Property},
        style::{Style, WidgetWithStyle},
        widget::{Build, Widget, WidgetArc, WidgetCommon},
        widgets::{Block, ItemValue, TabBar, tab_bar::current_index},
    },
    derive_more::Debug,
};

#[cfg(test)]
mod tests;

/// The class of the `Block` that contains the pages of a `TabView`.
const PANE_CLASS: &str = "tab_pane";

/// The class of the `Block` that contains one page of a `TabView`.
const PAGE_CLASS: &str = "tab_page";

/// The key of the content of an item in the `Block` of its page.
const CONTENT_KEY: &str = "content";

/// A page of a `TabView` with the tab that chooses it.
///
/// It's not a widget. Two items are equal if they have equal data and titles
/// and their content is the same built widget (see `WidgetArc::ptr_eq`).
#[derive(Debug, Clone)]
pub struct TabViewItem<T: ItemValue = usize> {
    data: T,
    title: String,
    content: WidgetArc,
}

impl<T: ItemValue> TabViewItem<T> {
    /// Creates an item. `data` is what `TabView::current_tab` becomes when the user
    /// chooses the item, `title` is the text of its tab, and `content` is the page.
    pub fn new(data: T, title: impl Into<String>, content: WidgetArc) -> Self {
        Self {
            data,
            title: title.into(),
            content,
        }
    }

    /// The value that identifies the item.
    pub fn data(&self) -> &T {
        &self.data
    }

    /// The text of the tab of the item.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The page: the widget that is shown while the item is current.
    pub fn content(&self) -> &WidgetArc {
        &self.content
    }
}

impl<T: ItemValue> PartialEq for TabViewItem<T> {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data && self.title == other.title && self.content.ptr_eq(&other.content)
    }
}

/// A stack of pages with a row of tabs above it. The user chooses a tab
/// to see its page.
///
/// Each item has a value of type `T`, a title and a content: the widget of its page.
/// The key of the content (see `Widget::with_key`) has no effect: the content
/// is always built with the same key in its page. A warning is logged if it has a key.
/// The items are shown in the order in which they are added. `T` is `usize`
/// by default, and the value of an item added with `with_item` or `with_items`
/// is its index. Use `with_data_item` or `with_data_items` for items with other values.
///
/// ```ignore
/// TabView::new()
///     .with_item("General", general.arc())
///     .with_item("Advanced", advanced.arc())
///     .bind_current_tab(ctx, bind_some!(self.tab))
///     .arc()
/// ```
///
/// `current_tab` is the value of the current item. The current item is the first item
/// that has this value. If `current_tab` is `None` or no item has this value,
/// the first item is current. When the user chooses another tab, the tab view
/// changes `current_tab` or, if it's specified, emits `current_tab_change_requested`
/// (see `ObservableProperty`). The values of the events and of `bind_current_tab`
/// are `Option<T>`; the tab view never requests `None`. Use `bind_some!` to bind
/// `current_tab` to a place of type `T`.
///
/// Builds a `TabBar` with the titles (key `bar`) and a `Block` with the `tab_pane` class
/// (key `pane`). The pane contains a `Block` with the `tab_page` class for each item;
/// its key is the index of the item, and it contains the content of the item
/// (key `content`). All pages are in the tree, so a page keeps its state while
/// another page is shown. Only the page of the current item is displayed: the others
/// are hidden (see `WidgetWithStyle::with_visible`), so they take no space, they cannot
/// receive the keyboard focus, and the size of the tab view only depends
/// on the current page. A tab view without items has an empty pane.
///
/// See `TabBar` for the mouse, the keyboard and assistive technologies.
/// The tab bar can receive the keyboard focus (see `with_tab_bar_focusable`):
/// the Tab key stops at the tab bar, then goes to the widgets of the current page.
#[derive(Debug, Clone, Widget)]
#[derive_extensions(WidgetWithItemStyle, WidgetWithBackground, WidgetWithLayoutStyle)]
pub struct TabView<T: ItemValue = usize> {
    /// The value of the current item. Default is `None`: the first item is current.
    current_tab: ObservableProperty<Option<T>>,
    /// The items, in the order in which they are shown.
    #[property(skip_builder)]
    items: Property<Vec<TabViewItem<T>>>,
    /// Whether the tab bar can receive the keyboard focus. Default is `true`.
    #[property(default = true)]
    is_tab_bar_focusable: Property<bool>,
    #[derive_extension]
    #[debug(skip)]
    style: Style,
    #[debug(skip)]
    common: WidgetCommon,
}

impl TabView<usize> {
    /// Adds an item after the items that the tab view already has.
    /// Its value is its index: the number of the items before it.
    pub fn with_item(self, title: impl Into<String>, content: WidgetArc) -> Self {
        self.with_items([(title, content)])
    }

    /// Adds items with these titles and contents after the items that the tab view
    /// already has, in the order of the iterator. See `with_item`.
    pub fn with_items<S: Into<String>>(
        self,
        items: impl IntoIterator<Item = (S, WidgetArc)>,
    ) -> Self {
        let first = self.items().len();
        let items = items.into_iter().enumerate();
        self.with_data_items(
            items.map(|(index, (title, content))| TabViewItem::new(first + index, title, content)),
        )
    }
}

impl<T: ItemValue> TabView<T> {
    /// Adds an item after the items that the tab view already has. `data` is what
    /// `current_tab` becomes when the user chooses the item, `title` is the text
    /// of its tab, and `content` is the page.
    pub fn with_data_item(self, data: T, title: impl Into<String>, content: WidgetArc) -> Self {
        self.with_data_items([TabViewItem::new(data, title, content)])
    }

    /// Adds items after the items that the tab view already has, in the order
    /// of the iterator. See `with_data_item`.
    pub fn with_data_items(mut self, items: impl IntoIterator<Item = TabViewItem<T>>) -> Self {
        let mut all = self.items.get().clone();
        all.extend(items);
        self.items.specify(all);
        self
    }

    /// Index of the current item: the first item that has the value of `current_tab`,
    /// or the first item if there is no such item. `None` if there are no items.
    pub fn current_index(&self) -> Option<usize> {
        current_index(
            self.items().iter().map(|item| &item.data),
            self.current_tab(),
        )
    }

    /// Handles the choice of a tab by the user: changes `current_tab` or requests
    /// the change (see `ObservableProperty::set_or_emit`).
    fn tab_chosen(&mut self, event: Event<'_, Option<T>>) -> anyhow::Result<()> {
        self.current_tab.set_or_emit(event.into_data());
        Ok(())
    }
}

impl<T: ItemValue> Build for TabView<T> {
    fn build(&self, ctx: &mut BuildContext<'_>) -> anyhow::Result<BuildOutput> {
        let current = self.current_index();
        let tabs = self.items().iter();
        let mut bar = TabBar::new()
            .with_data_tabs(tabs.map(|item| (item.data.clone(), item.title.as_str())))
            .with_focusable(self.is_tab_bar_focusable())
            .on_current_tab_change_requested(ctx, Self::tab_chosen);
        let mut pane = Block::new().with_class(PANE_CLASS);
        if let Some(index) = current {
            // The tab bar always asks before it changes the tab.
            bar = bar.with_current_tab(self.items()[index].data.clone());
        }
        for (index, item) in self.items().iter().enumerate() {
            let page = Block::new()
                .with_class(PAGE_CLASS)
                .with_visible(current == Some(index))
                .with_child_at(CONTENT_KEY, item.content.clone())?;
            pane = pane.with_child(page.with_key(index).arc())?;
        }
        BuildOutput::new()
            .with_child(bar.with_key("bar").arc())?
            .with_child(pane.with_key("pane").arc())
    }
}
