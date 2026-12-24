//! Whether windows of their own are offered, and whether there is one.
use super::*;

thread_local! {
    static OFFERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a person is offered them: a test alone, until all of it stands.
pub fn offered() -> bool {
    OFFERED.get()
}

pub fn offer() {
    OFFERED.set(true);
    wake_all();
}

/// Whether Moonship has more than its main window now.
pub fn several() -> bool {
    REGISTER.with_borrow(|register| register.open.iter().any(|known| known.window.is_some()))
}
