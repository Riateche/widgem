use {
    crate::types::{PhysicalPixels, PpxSuffix, Size},
    anyhow::Context as _,
    std::{path::Path, sync::Arc},
};

/// An immutable image that is cheap to clone.
///
/// Two pixmaps are equal if they share the same pixel data, i.e. if one is a clone of another.
#[derive(Debug, Clone)]
pub struct Pixmap(Arc<tiny_skia::Pixmap>);

impl PartialEq for Pixmap {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Pixmap {}

impl Pixmap {
    pub fn load_png<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        tiny_skia::Pixmap::load_png(path.as_ref())
            .with_context(|| format!("failed to load file as png: {:?}", path.as_ref().display()))
            .map(Arc::new)
            .map(Self)
    }

    /// Renders an SVG image. The size of the result is the size of the image
    /// multiplied by `scale` and rounded up.
    ///
    /// Returns an error if `data` is not a valid SVG image or if the resulting size is not valid.
    pub(crate) fn from_svg(data: &[u8], scale: f32) -> anyhow::Result<Self> {
        let tree = usvg::Tree::from_data(data, &Default::default(), &Default::default())?;
        let width = (tree.size().width() * scale).ceil() as u32;
        let height = (tree.size().height() * scale).ceil() as u32;
        let mut pixmap = tiny_skia::Pixmap::new(width, height)
            .with_context(|| format!("invalid size of an image: {width}x{height}"))?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        Ok(pixmap.into())
    }

    pub fn as_tiny_skia_ref(&self) -> tiny_skia::PixmapRef<'_> {
        (*self.0).as_ref()
    }

    pub fn size(&self) -> Size {
        Size::new(
            (self.0.width() as i32).ppx(),
            (self.0.height() as i32).ppx(),
        )
    }

    pub fn size_x(&self) -> PhysicalPixels {
        (self.0.width() as i32).ppx()
    }

    pub fn size_y(&self) -> PhysicalPixels {
        (self.0.height() as i32).ppx()
    }
}

impl From<tiny_skia::Pixmap> for Pixmap {
    fn from(value: tiny_skia::Pixmap) -> Self {
        Self(Arc::new(value))
    }
}

impl From<Arc<tiny_skia::Pixmap>> for Pixmap {
    fn from(value: Arc<tiny_skia::Pixmap>) -> Self {
        Self(value)
    }
}
