mod fixtures;
pub use fixtures::*;
use image::RgbaImage;

pub fn decoded(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory(bytes).unwrap().into_rgba8()
}
