//! Built-in widgets.

mod button;
mod checkbox;
mod image;
mod label;
mod layout;
mod menu;
mod menu_action;
mod press;
mod scroll_area;
mod scroll_bar;
mod text;
mod text_area;
mod text_input;
mod window;

pub(crate) use self::window::WindowSizeHints;
pub use self::{
    button::Button,
    checkbox::Checkbox,
    image::Image,
    label::{Label, LabelSlot},
    layout::Block,
    menu::Menu,
    menu_action::MenuAction,
    scroll_area::{ScrollArea, ScrollBarPolicy},
    scroll_bar::ScrollBar,
    text::Text,
    text_area::TextArea,
    text_input::TextInput,
    window::{Window, X11WindowType},
};
