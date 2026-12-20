//! Surface of an OS window that the widgets are drawn on.

use {
    crate::declarative::{app::App, draw::copy_to_softbuffer, tree::WidgetId},
    anyhow::{Context, anyhow},
    std::{num::NonZeroU32, sync::Arc},
    tiny_skia::Pixmap,
    winit::window::Window,
};

/// Extra size to avoid visual artifacts when resizing the window.
const EXTRA_SURFACE_SIZE: u32 = 50;

/// Displays the widgets of a `Window` widget in its OS window.
///
/// It keeps the OS window open: the window is closed when both the `Window` widget
/// and its surface are dropped.
pub(crate) struct WindowSurface {
    // Drop order must be maintained as `surface` -> `context` -> `window`.
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    _context: softbuffer::Context<Arc<Window>>,
    window: Arc<Window>,
    /// The widgets are drawn into it before it's copied to the surface.
    /// `None` until the first draw.
    pixmap: Option<Pixmap>,
}

impl WindowSurface {
    pub(crate) fn new(window: Arc<Window>) -> anyhow::Result<Self> {
        let context = softbuffer::Context::new(Arc::clone(&window))
            .map_err(|error| anyhow!("failed to create a surface context: {error}"))?;
        let surface = softbuffer::Surface::new(&context, Arc::clone(&window))
            .map_err(|error| anyhow!("failed to create a surface: {error}"))?;
        Ok(Self {
            surface,
            _context: context,
            window,
            pixmap: None,
        })
    }

    /// Draws the `Window` widget `window` of `app` and the widgets in it
    /// (see `Tree::draw_window`) and displays the result in the OS window.
    pub(crate) fn draw(&mut self, app: &mut App, window: WidgetId) -> anyhow::Result<()> {
        let size = self.window.inner_size();
        let width = size.width + EXTRA_SURFACE_SIZE;
        let height = size.height + EXTRA_SURFACE_SIZE;
        let (Some(surface_width), Some(surface_height)) =
            (NonZeroU32::new(width), NonZeroU32::new(height))
        else {
            return Ok(());
        };
        self.surface
            .resize(surface_width, surface_height)
            .map_err(|error| anyhow!("failed to resize the surface: {error}"))?;
        let pixmap = match &mut self.pixmap {
            Some(pixmap) if pixmap.width() == width && pixmap.height() == height => pixmap,
            pixmap => {
                pixmap.insert(Pixmap::new(width, height).context("failed to create a pixmap")?)
            }
        };
        app.draw_window(window, pixmap)?;

        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|error| anyhow!("failed to get the buffer of the surface: {error}"))?;
        copy_to_softbuffer(pixmap.data(), &mut buffer);
        buffer
            .present()
            .map_err(|error| anyhow!("failed to present the surface: {error}"))
    }
}
