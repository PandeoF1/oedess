//! Rendering: Direct3D 11 for everything on screen, Direct2D/DirectWrite only to rasterise text and glyphs into an atlas.

pub mod atlas;
pub mod backdrop;
pub mod device;
pub mod draw;
pub mod glyphs;
pub mod icons;
pub mod image;

pub use backdrop::Backdrop;
pub use device::{Gfx, HIGH, Texture, device_on};
pub use draw::{Draw, GlassSpec};
