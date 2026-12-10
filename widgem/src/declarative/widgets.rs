//! Built-in widgets.

mod image;
mod line;
mod text;

pub use self::{
    image::Image,
    line::{Line, Orientation},
    text::Text,
};
