//! PDF documents: Linux has no library every desktop carries that draws
//! them, so their pages are not drawn here; a viewer of the desktop's opens
//! them.

/// What is said where a page would be.
const NONE: &str = "PDF pages are drawn on a Mac; open it in a PDF viewer here";

pub fn pages(_bytes: &[u8]) -> Result<usize, String> {
    Err(NONE.into())
}

pub fn page(_bytes: &[u8], _index: usize, _scale: f64, _side: usize) -> Result<(usize, usize, Vec<u8>), String> {
    Err(NONE.into())
}
