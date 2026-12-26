pub mod accessibility;
pub mod app;
pub mod bind;
pub mod build_context;
pub mod build_output;
pub mod children;
pub mod draw;
pub mod event;
pub(crate) mod event_loop;
pub mod input;
pub mod key;
pub mod layout;
pub mod menu;
pub mod property;
pub mod style;
mod surface;
pub mod system;
pub mod timer;
pub mod tree;
pub mod ui;
pub mod widget;
pub mod widgets;

#[cfg(test)]
mod my_app;
#[cfg(test)]
mod test_widgets;
