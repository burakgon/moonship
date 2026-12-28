//! Words read aloud by the Mac's own voices, on this Mac alone
//! (`AVSpeechSynthesizer`). From the SDK's header `AVSpeechSynthesis.h` of
//! AVFAudio, which is opened the first time something is read and never by a
//! Moonship that reads nothing.
//!
//! What is to be said is given to a [`Reader`] piece by piece, each under a
//! number of its giver's, and the synthesizer says one after the other. Its
//! delegate is told of each word on whatever thread the synthesizer is on: it
//! writes that down and wakes the window, which takes it with
//! [`Reader::told`].

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::appkit::{NSRange, Waker};
use crate::cf;
use crate::objc::{self, ClassDecl, Id, Retained, Sel, methods};

methods! {
    fn new_object() -> Id = Class c"NSObject" c"new";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";

    fn speech_voices() -> Id = Class c"AVSpeechSynthesisVoice" c"speechVoices";
    fn voice_with_language(code: Id) -> Id = Class c"AVSpeechSynthesisVoice" c"voiceWithLanguage:";
    fn voice_with_identifier(identifier: Id) -> Id = Class c"AVSpeechSynthesisVoice" c"voiceWithIdentifier:";
    fn voice_identifier() -> Id = Instance c"AVSpeechSynthesisVoice" c"identifier";
    fn voice_language() -> Id = Instance c"AVSpeechSynthesisVoice" c"language";
    fn voice_quality() -> isize = Instance c"AVSpeechSynthesisVoice" c"quality";
    fn voice_traits() -> usize = Instance c"AVSpeechSynthesisVoice" c"voiceTraits";

    fn init_with_string(text: Id) -> Id = Instance c"AVSpeechUtterance" c"initWithString:";
    fn set_voice(voice: Id) = Instance c"AVSpeechUtterance" c"setVoice:";
    fn set_rate(rate: f32) = Instance c"AVSpeechUtterance" c"setRate:";

    fn set_delegate(delegate: Id) = Instance c"AVSpeechSynthesizer" c"setDelegate:";
    fn speak_utterance(utterance: Id) = Instance c"AVSpeechSynthesizer" c"speakUtterance:";
    fn stop_speaking(boundary: isize) -> bool = Instance c"AVSpeechSynthesizer" c"stopSpeakingAtBoundary:";
}

/// `AVSpeechBoundaryImmediate`.
const AT_ONCE: isize = 0;
/// `AVSpeechSynthesisVoiceTraitIsNoveltyVoice` and `…IsPersonalVoice`.
const ODD: usize = 1 << 0 | 1 << 1;

/// The framework this needs, opened the first time.
pub fn framework() -> Result<(), String> {
    static OPENED: OnceLock<Result<(), String>> = OnceLock::new();
    OPENED
        .get_or_init(|| {
            crate::os()?;
            crate::dl::open(c"/System/Library/Frameworks/AVFAudio.framework/AVFAudio")?;
            Ok(())
        })
        .clone()
}

/// A voice this Mac has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// What it is asked for by.
    pub id: String,
    /// As `en-US`.
    pub language: String,
    /// 1 as it comes with the Mac, 2 and 3 where its owner had a better one
    /// brought.
    pub quality: isize,
    /// One made for fun, or after the voice of the Mac's owner.
    pub odd: bool,
}

/// The voices this Mac has now. It can take a moment: not for the thread that
/// draws.
pub fn voices() -> Result<Vec<Voice>, String> {
    framework()?;
    let class = objc::class(c"AVSpeechSynthesisVoice").ok_or("no AVSpeechSynthesisVoice")?;
    Ok(objc::autoreleasepool(|| {
        // SAFETY: an array of voices, autoreleased, read within the pool; each
        // tells a string or a number of itself.
        unsafe {
            let all = speech_voices(class);
            let count = if all.is_null() { 0 } else { array_count(all) };
            (0..count)
                .map(|n| array_object_at(all, n))
                .map(|voice| Voice { id: cf::text(voice_identifier(voice)), language: cf::text(voice_language(voice)), quality: voice_quality(voice), odd: voice_traits(voice) & ODD != 0 })
                .collect()
        }
    }))
}

/// What the synthesizer tells of a piece it was given, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    Began(u64),
    /// It says this word of it now: where that begins, and how long it is, in
    /// UTF-16.
    Word(u64, usize, usize),
    Said(u64),
}

#[derive(Debug)]
struct Shared {
    told: Mutex<Vec<Told>>,
    waker: Waker,
}

/// A piece that waits to be said or is being said, by what was made of it,
/// which is all the delegate is told.
struct Piece {
    utterance: Retained,
    n: u64,
    to: Arc<Shared>,
}

// SAFETY: once it was given to the synthesizer nothing changes an utterance;
// it is held here so that no other has its address, and let go.
unsafe impl Send for Piece {}

fn pieces() -> MutexGuard<'static, Vec<Piece>> {
    static PIECES: Mutex<Vec<Piece>> = Mutex::new(Vec::new());
    PIECES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads aloud what it is given, one piece after the other.
#[derive(Debug)]
pub struct Reader {
    synthesizer: Retained,
    _delegate: Retained,
    shared: Arc<Shared>,
}

impl Reader {
    pub fn new(waker: Waker) -> Result<Reader, String> {
        framework()?;
        let class = objc::class(c"AVSpeechSynthesizer").ok_or("no AVSpeechSynthesizer")?;
        let delegate = delegate()?;
        // SAFETY: a fresh synthesizer, owned here. It holds its delegate
        // weakly; that lives as long as this.
        let synthesizer = unsafe {
            let synthesizer = Retained::take(new_object(class)).ok_or("no speech synthesizer")?;
            set_delegate(synthesizer.id(), delegate.id());
            synthesizer
        };
        Ok(Reader { synthesizer, _delegate: delegate, shared: Arc::new(Shared { told: Mutex::default(), waker }) })
    }

    /// Says `text` after all it was given before: by the voice called `voice`,
    /// else by the one this Mac has for `language`, else by its own. `rate` is
    /// between 0 and 1, and 0.5 as people talk.
    pub fn say(&self, n: u64, text: &str, voice: Option<&str>, language: Option<&str>, rate: f32) -> Result<(), String> {
        let voices = objc::class(c"AVSpeechSynthesisVoice").ok_or("no AVSpeechSynthesisVoice")?;
        let class = objc::class(c"AVSpeechUtterance").ok_or("no AVSpeechUtterance")?;
        let (text, voice, language) = (cf::string(text)?, voice.map(cf::string).transpose()?, language.map(cf::string).transpose()?);
        objc::autoreleasepool(|| {
            // SAFETY: a fresh utterance, owned; a voice, autoreleased, which it
            // keeps, or nil. It is given to the synthesizer once.
            unsafe {
                let utterance = Retained::take(init_with_string(cf::alloc(class), text.as_id())).ok_or("nothing to say")?;
                let mut by = voice.as_ref().map_or(std::ptr::null_mut(), |id| voice_with_identifier(voices, id.as_id()));
                if by.is_null() {
                    by = language.as_ref().map_or(std::ptr::null_mut(), |code| voice_with_language(voices, code.as_id()));
                }
                if !by.is_null() {
                    set_voice(utterance.id(), by);
                }
                set_rate(utterance.id(), rate.clamp(0., 1.));
                pieces().push(Piece { utterance: utterance.clone(), n, to: self.shared.clone() });
                speak_utterance(self.synthesizer.id(), utterance.id());
            }
            Ok(())
        })
    }

    /// Stops at once, and says nothing of what still waited.
    pub fn stop(&self) {
        // SAFETY: a live synthesizer.
        unsafe { stop_speaking(self.synthesizer.id(), AT_ONCE) };
        pieces().retain(|piece| !Arc::ptr_eq(&piece.to, &self.shared));
    }

    /// What it told since this was asked last, in its order.
    pub fn told(&self) -> Vec<Told> {
        std::mem::take(&mut *self.shared.told.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.stop();
        // SAFETY: a live synthesizer, whose delegate goes after it.
        unsafe { set_delegate(self.synthesizer.id(), std::ptr::null_mut()) };
    }
}

/// Writes down what the delegate was told of `utterance`; one that was stopped
/// is nobody's any more.
fn tell(utterance: Id, what: impl FnOnce(u64) -> Option<Told>, over: bool) {
    let (to, n) = {
        let mut pieces = pieces();
        let Some(at) = pieces.iter().position(|piece| piece.utterance.id() == utterance) else { return };
        let (to, n) = (pieces[at].to.clone(), pieces[at].n);
        if over {
            pieces.remove(at);
        }
        (to, n)
    };
    if let Some(told) = what(n) {
        to.told.lock().unwrap_or_else(PoisonError::into_inner).push(told);
        to.waker.wake();
    }
}

// What `AVSpeechSynthesizerDelegate` declares, by the header: macOS 27 has the
// protocol in its runtime only once a synthesizer was made, so that
// `tests/signatures.rs` cannot ask for it. Each is told with the very utterance
// that was given, which `tell` finds its piece by.
extern "C" fn did_start(_: Id, _: Sel, _: Id, utterance: Id) {
    tell(utterance, |n| Some(Told::Began(n)), false);
}

extern "C" fn will_speak(_: Id, _: Sel, _: Id, range: NSRange, utterance: Id) {
    tell(utterance, |n| Some(Told::Word(n, range.location, range.length)), false);
}

extern "C" fn did_finish(_: Id, _: Sel, _: Id, utterance: Id) {
    tell(utterance, |n| Some(Told::Said(n)), true);
}

extern "C" fn did_cancel(_: Id, _: Sel, _: Id, utterance: Id) {
    tell(utterance, |_| None, true);
}

fn delegate() -> Result<Retained, String> {
    static CLASS: OnceLock<Result<usize, String>> = OnceLock::new();
    let class = CLASS
        .get_or_init(|| {
            let mut decl = ClassDecl::new(c"MoonshipReader", c"NSObject").ok_or("cannot define MoonshipReader")?;
            let one: [(&std::ffi::CStr, extern "C" fn(Id, Sel, Id, Id)); 3] = [
                (c"speechSynthesizer:didStartSpeechUtterance:", did_start),
                (c"speechSynthesizer:didFinishSpeechUtterance:", did_finish),
                (c"speechSynthesizer:didCancelSpeechUtterance:", did_cancel),
            ];
            let word: extern "C" fn(Id, Sel, Id, NSRange, Id) = will_speak;
            // Before the first synthesizer there is no such protocol yet. A
            // delegate is asked for its methods alone, and told all without it.
            let _ = decl.protocol(c"AVSpeechSynthesizerDelegate");
            let defined = one.into_iter().all(|(name, imp)| decl.method(name, imp)) && decl.method(c"speechSynthesizer:willSpeakRangeOfSpeechString:utterance:", word);
            if !defined {
                return Err("cannot define MoonshipReader's methods".into());
            }
            Ok(decl.register() as usize)
        })
        .clone()?;
    // SAFETY: a class defined above, of plain objects.
    unsafe { Retained::take(new_object(class as Id)) }.ok_or_else(|| "no delegate".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    mod sent {
        use super::{Id, NSRange, methods};

        methods! {
            pub fn started(synthesizer: Id, utterance: Id) = Instance c"MoonshipReader" c"speechSynthesizer:didStartSpeechUtterance:";
            pub fn speaks(synthesizer: Id, range: NSRange, utterance: Id) = Instance c"MoonshipReader" c"speechSynthesizer:willSpeakRangeOfSpeechString:utterance:";
            pub fn finished(synthesizer: Id, utterance: Id) = Instance c"MoonshipReader" c"speechSynthesizer:didFinishSpeechUtterance:";
            pub fn cancelled(synthesizer: Id, utterance: Id) = Instance c"MoonshipReader" c"speechSynthesizer:didCancelSpeechUtterance:";
        }
    }

    /// The delegate as the synthesizer calls it, with no synthesizer: nothing
    /// is said here.
    #[test]
    fn what_the_synthesizer_tells_comes_back_by_the_number_of_the_piece() {
        framework().expect("AVFAudio opens");
        let delegate = delegate().expect("a delegate");
        let wrong: Vec<String> = sent::SIGNATURES.iter().filter_map(|sent| sent.check().err()).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        let shared = Arc::new(Shared { told: Mutex::default(), waker: Waker::default() });
        let class = objc::class(c"AVSpeechUtterance").unwrap();
        let made: Vec<Retained> = ["Done.", "Şimdi bitti."]
            .into_iter()
            .map(|text| {
                let text = cf::string(text).unwrap();
                // SAFETY: a fresh utterance, given to no synthesizer.
                unsafe { Retained::take(init_with_string(cf::alloc(class), text.as_id())) }.unwrap()
            })
            .collect();
        for (n, utterance) in made.iter().enumerate() {
            pieces().push(Piece { utterance: utterance.clone(), n: 7 + n as u64, to: shared.clone() });
        }
        let nobody = std::ptr::null_mut();
        // SAFETY: the delegate made above, told of live utterances.
        unsafe {
            sent::started(delegate.id(), nobody, made[0].id());
            sent::speaks(delegate.id(), nobody, NSRange { location: 0, length: 5 }, made[0].id());
            sent::finished(delegate.id(), nobody, made[0].id());
            // It has nothing more to tell of one that is over.
            sent::speaks(delegate.id(), nobody, NSRange { location: 0, length: 5 }, made[0].id());
            sent::speaks(delegate.id(), nobody, NSRange { location: 6, length: 5 }, made[1].id());
            sent::cancelled(delegate.id(), nobody, made[1].id());
            sent::finished(delegate.id(), nobody, made[1].id());
        }
        let told = std::mem::take(&mut *shared.told.lock().unwrap());
        assert_eq!(told, [Told::Began(7), Told::Word(7, 0, 5), Told::Said(7), Told::Word(8, 6, 5)]);
        assert!(!pieces().iter().any(|piece| Arc::ptr_eq(&piece.to, &shared)));
    }
}
