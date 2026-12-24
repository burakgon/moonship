//! What each window has of its own outside its `Viewer`. The parts that draw
//! a window remember its last picture by themselves, as which button its
//! menu opened from and where a control stood, for the press that comes
//! next. They keep that in an [`Each`]: another window's picture never
//! takes its place.
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

/// All that a window has so. Its `Viewer` holds it, and it goes with that.
#[derive(Clone, Default)]
pub struct Own(Rc<RefCell<Vec<Kept>>>);

/// The value of one [`Each`], by the place of its byte.
type Kept = (usize, Rc<dyn Any>);

thread_local! {
    /// What the window at hand has: nobody's where none is, as before the
    /// first opens.
    static HERE: RefCell<Own> = RefCell::default();
}

/// Has a window at hand for as long as this lives, and after it the one that
/// was before: one window can hear something in the middle of another's
/// event.
pub struct Here(Own);

#[must_use]
pub fn enter(own: &Own) -> Here {
    Here(HERE.replace(own.clone()))
}

impl Drop for Here {
    fn drop(&mut self) {
        HERE.replace(std::mem::take(&mut self.0));
    }
}

/// A value that every window has one of, a `static` where another would be a
/// `thread_local!`. It is never held over a call that gives a window an
/// event. The byte gives each a place in memory that no other has.
pub struct Each<T>(u8, PhantomData<fn() -> T>);

impl<T: Default + 'static> Each<T> {
    pub const fn new() -> Each<T> {
        Each(0, PhantomData)
    }

    /// Does something with the value of the window at hand.
    pub fn with<R>(&'static self, act: impl FnOnce(&T) -> R) -> R {
        let (own, place) = (HERE.with_borrow(Own::clone), std::ptr::from_ref(&self.0) as usize);
        let kept = own.0.borrow().iter().find(|(at, _)| *at == place).map(|(_, value)| value.clone());
        let value = kept.unwrap_or_else(|| {
            let first: Rc<dyn Any> = Rc::new(T::default());
            own.0.borrow_mut().push((place, first.clone()));
            first
        });
        act(value.downcast_ref().expect("a value is kept by its own place"))
    }
}

impl<T: Copy + Default + 'static> Each<Cell<T>> {
    pub fn get(&'static self) -> T {
        self.with(Cell::get)
    }

    pub fn set(&'static self, value: T) {
        self.with(|kept| kept.set(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_has_its_own() {
        static COUNT: Each<Cell<u32>> = Each::new();
        static OTHER: Each<Cell<u32>> = Each::new();
        static WORDS: Each<RefCell<Vec<Rc<str>>>> = Each::new();
        let (one, two) = (Own::default(), Own::default());
        let word: Rc<str> = "kept".into();
        {
            let _here = enter(&one);
            COUNT.set(1);
            WORDS.with(|words| words.borrow_mut().push(word.clone()));
            {
                // The second hears something in the middle of that.
                let _here = enter(&two);
                assert_eq!((COUNT.get(), WORDS.with(|words| words.borrow().len())), (0, 0));
                COUNT.set(2);
            }
            assert_eq!((COUNT.get(), OTHER.get()), (1, 0));
        }
        // With none at hand it is nobody's, and each finds its own again.
        assert_eq!(COUNT.get(), 0);
        for (own, count) in [(&one, 1), (&two, 2)] {
            let _here = enter(own);
            assert_eq!(COUNT.get(), count);
        }
        // What a window has goes with it.
        assert_eq!(Rc::strong_count(&word), 2);
        drop(one);
        assert_eq!(Rc::strong_count(&word), 1);
    }
}
