//! Shared pieces of Window Maker Alya: property lists, software drawing and icon lookup.
pub mod desktop;
pub mod image;
pub mod led;
pub mod look;
pub mod palette;
pub mod prefs;
pub mod proplist;
pub mod text;
pub mod texture;
pub use image::Image;
pub use prefs::tr;
pub use proplist::Pl;
pub mod saver;
