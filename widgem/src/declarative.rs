pub mod app;
pub mod children;
pub mod event;
mod event_loop;
pub mod input;
pub mod key;
pub mod layout;
pub mod property;
pub mod render_context;
pub mod render_output;
pub mod style;
pub mod system;
pub mod tree;
pub mod widget;
pub mod widgets;

#[cfg(test)]
mod my_app;
#[cfg(test)]
mod test_widgets;
