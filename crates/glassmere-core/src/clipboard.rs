//! What a copy carries.
//!
//! A clipboard holds one thing in several forms at once, which is why this is
//! a struct rather than a choice: a copied shape is bytes to this application
//! and a line of text to everything else, and both go on together.

use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::Image;

/// One copy, in every form it has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// The text form, which other applications can paste. The winit host
    /// writes it to the system clipboard unless it is empty; it writes the
    /// image instead, and not the text, when the clip has an image with pixels
    /// and the host's `images` feature is on.
    pub text: String,
    /// Pixels, when there are some.
    pub image: Option<Image>,
    /// Bytes under a name of the application's own, and that name. These
    /// stay inside this application: the winit host does not put a private
    /// format on the system clipboard. They are shared between its windows,
    /// and come back on a paste only while the system clipboard's text is
    /// still the text this clip was copied with.
    pub custom: Option<(String, Vec<u8>)>,
}

impl Clip {
    /// A clip that carries only text.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// A clip that carries only an image. A text form can be added with
    /// [`Clip::with_text`]; the winit host writes the image and not the text
    /// when the image has pixels and its `images` feature is on.
    #[must_use]
    pub fn image(image: Image) -> Self {
        Self {
            image: Some(image),
            ..Self::default()
        }
    }

    /// Bytes only this application understands. Give it a text form too,
    /// with [`Clip::with_text`], unless nothing else should see anything.
    pub fn custom(format: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            custom: Some((format.into(), bytes)),
            ..Self::default()
        }
    }

    /// Sets the text form, replacing any text the clip already has.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// Sets the image, replacing any image the clip already has.
    #[must_use]
    pub fn with_image(mut self, image: Image) -> Self {
        self.image = Some(image);
        self
    }

    /// The bytes of `format`, when that is what this clip carries.
    #[must_use]
    pub fn bytes(&self, format: &str) -> Option<&[u8]> {
        self.custom
            .as_ref()
            .filter(|(name, _)| name == format)
            .map(|(_, bytes)| bytes.as_slice())
    }

    /// Whether the clip has no text, no image and no custom bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.image.is_none() && self.custom.is_none()
    }
}
