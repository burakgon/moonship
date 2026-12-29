//! A page in a place of a window's view: no web view is known here that every
//! desktop has and that shows in the window's own picture. A page opens large
//! in the browser instead.
use super::window::View;

pub fn ready() -> bool {
    false
}

pub fn prepare() {}

/// What a page is made of, and with, as in `macos::web`.
#[derive(Clone, Copy, Debug)]
pub struct Made<'a> {
    pub html: &'a str,
    pub runs: bool,
    pub first: &'a str,
    pub beside: &'a str,
    pub door: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;

/// None is ever open.
#[derive(Debug)]
pub struct Page(u32);

impl Page {
    pub fn open(_: View, _: u32, _: &Made, _: (f64, f64), _: f64) -> Result<Page, String> {
        Err("no web view here".into())
    }

    pub fn id(&self) -> u32 {
        self.0
    }

    pub fn stand(&self, _: Place, _: Option<Place>) {}
    pub fn zoom(&self, _: f64) {}
    pub fn run(&self, _: &str) {}
    pub fn picture(&self, _: usize) {}
    pub fn scrolls(&self, _: u8) {}
    pub fn types(&self, _: bool) {}

    pub fn takes_press(&self) -> bool {
        false
    }

    pub fn takes_kept(&self, _: &Press) {}
}

/// A press of the left button, kept for a page that is not there yet.
#[derive(Debug)]
pub struct Press;

pub fn press_kept() -> Option<Press> {
    None
}

pub fn with_keys(_: View) -> Option<u32> {
    None
}

pub fn take_keys_back(_: View) -> bool {
    false
}
