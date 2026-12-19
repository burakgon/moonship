//! SVG files: Linux has no library every desktop carries that draws them
//! safely, so they are shown as their source here.

/// None is drawn here: what is said instead.
pub fn render(_bytes: &[u8], _scale: f64, _side: usize) -> Result<(usize, usize, Vec<u8>), String> {
    Err("SVG pictures are drawn on a Mac".to_owned())
}
