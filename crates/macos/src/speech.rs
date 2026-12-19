//! Talking instead of typing: the Mac's own speech recognition, on this
//! Mac alone (`SFSpeechRecognizer`, its requests made with
//! `requiresOnDeviceRecognition`), fed from the microphone through
//! `AVAudioEngine`. From the SDK's headers: Speech (`SFSpeechRecognizer.h`,
//! `SFSpeechRecognitionRequest.h`, `SFSpeechRecognitionResult.h`,
//! `SFTranscription.h`, `SFSpeechRecognitionTask.h`, `SFErrors.h`), AVFAudio
//! (`AVAudioApplication.h`, `AVAudioEngine.h`, `AVAudioNode.h`,
//! `AVAudioBuffer.h`, `AVAudioFormat.h`) and HIToolbox
//! (`TextInputSources.h`).
//!
//! macOS's own `SpeechAnalyzer` of macOS 26 is Swift alone, with no
//! Objective-C face this crate could call; `SFSpeechRecognizer` on device
//! is the whole of what it can.
//!
//! Nothing here asks macOS a question until [`ask_microphone`] or
//! [`ask_recognition`] is called, and neither is called unless the program
//! runs in an app whose Info.plist says why it listens ([`ready`]): macOS
//! ends a program that asks without.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::appkit::Waker;
use crate::block::{BlockPtr, HeapBlock};
use crate::cf;
use crate::dl::framework;
use crate::frameworks::CFTypeRef;
use crate::objc::{self, Id, Retained, Sel, methods};

methods! {
    fn alloc() -> Id = Class c"NSObject" c"alloc";
    fn init() -> Id = Instance c"NSObject" c"init";
    fn instances_respond(selector: Sel) -> bool = Class c"NSObject" c"instancesRespondToSelector:";
    fn main_bundle() -> Id = Class c"NSBundle" c"mainBundle";
    fn info_value(key: Id) -> Id = Instance c"NSBundle" c"objectForInfoDictionaryKey:";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
    fn array_with_objects(objects: *mut Id, count: usize) -> Id = Class c"NSArray" c"arrayWithObjects:count:";
    fn all_objects() -> Id = Instance c"NSSet" c"allObjects";
    fn locale_with_identifier(identifier: Id) -> Id = Class c"NSLocale" c"localeWithLocaleIdentifier:";
    fn locale_identifier() -> Id = Instance c"NSLocale" c"localeIdentifier";
    fn display_name(identifier: Id) -> Id = Instance c"NSLocale" c"localizedStringForLocaleIdentifier:";
    fn preferred_languages() -> Id = Class c"NSLocale" c"preferredLanguages";
    fn error_code() -> isize = Instance c"NSError" c"code";
    fn error_domain() -> Id = Instance c"NSError" c"domain";
    fn error_description() -> Id = Instance c"NSError" c"localizedDescription";

    fn shared_audio_application() -> Id = Class c"AVAudioApplication" c"sharedInstance";
    fn record_permission() -> isize = Instance c"AVAudioApplication" c"recordPermission";
    fn request_record_permission(handler: BlockPtr) = Class c"AVAudioApplication" c"requestRecordPermissionWithCompletionHandler:";
    fn input_node() -> Id = Instance c"AVAudioEngine" c"inputNode";
    fn audio_unit() -> *mut c_void = Instance c"AVAudioIONode" c"audioUnit";
    fn prepare_engine() = Instance c"AVAudioEngine" c"prepare";
    fn start_engine(error: *mut Id) -> bool = Instance c"AVAudioEngine" c"startAndReturnError:";
    fn stop_engine() = Instance c"AVAudioEngine" c"stop";
    fn engine_running() -> bool = Instance c"AVAudioEngine" c"isRunning";
    fn input_format(bus: usize) -> Id = Instance c"AVAudioNode" c"inputFormatForBus:";
    fn output_format(bus: usize) -> Id = Instance c"AVAudioNode" c"outputFormatForBus:";
    fn install_tap(bus: usize, size: u32, format: Id, block: BlockPtr) = Instance c"AVAudioNode" c"installTapOnBus:bufferSize:format:block:";
    fn remove_tap(bus: usize) = Instance c"AVAudioNode" c"removeTapOnBus:";
    fn channel_count() -> u32 = Instance c"AVAudioFormat" c"channelCount";
    fn sample_rate() -> f64 = Instance c"AVAudioFormat" c"sampleRate";
    fn float_channel_data() -> *const c_void = Instance c"AVAudioPCMBuffer" c"floatChannelData";
    fn frame_length() -> u32 = Instance c"AVAudioPCMBuffer" c"frameLength";
    fn buffer_stride() -> usize = Instance c"AVAudioPCMBuffer" c"stride";

    fn authorization_status() -> isize = Class c"SFSpeechRecognizer" c"authorizationStatus";
    fn request_authorization(handler: BlockPtr) = Class c"SFSpeechRecognizer" c"requestAuthorization:";
    fn supported_locales() -> Id = Class c"SFSpeechRecognizer" c"supportedLocales";
    fn init_with_locale(locale: Id) -> Id = Instance c"SFSpeechRecognizer" c"initWithLocale:";
    fn supports_on_device() -> bool = Instance c"SFSpeechRecognizer" c"supportsOnDeviceRecognition";
    fn recognizer_available() -> bool = Instance c"SFSpeechRecognizer" c"isAvailable";
    fn recognition_task(request: Id, handler: BlockPtr) -> Id = Instance c"SFSpeechRecognizer" c"recognitionTaskWithRequest:resultHandler:";
    fn set_partial_results(on: bool) = Instance c"SFSpeechRecognitionRequest" c"setShouldReportPartialResults:";
    fn set_on_device(on: bool) = Instance c"SFSpeechRecognitionRequest" c"setRequiresOnDeviceRecognition:";
    fn set_punctuation(on: bool) = Instance c"SFSpeechRecognitionRequest" c"setAddsPunctuation:";
    fn set_task_hint(hint: isize) = Instance c"SFSpeechRecognitionRequest" c"setTaskHint:";
    fn set_contextual_strings(strings: Id) = Instance c"SFSpeechRecognitionRequest" c"setContextualStrings:";
    fn append_buffer(buffer: Id) = Instance c"SFSpeechAudioBufferRecognitionRequest" c"appendAudioPCMBuffer:";
    fn end_audio() = Instance c"SFSpeechAudioBufferRecognitionRequest" c"endAudio";
    fn cancel_task() = Instance c"SFSpeechRecognitionTask" c"cancel";
    fn best_transcription() -> Id = Instance c"SFSpeechRecognitionResult" c"bestTranscription";
    fn result_is_final() -> bool = Instance c"SFSpeechRecognitionResult" c"isFinal";
    fn formatted_string() -> Id = Instance c"SFTranscription" c"formattedString";
    fn notification_center() -> Id = Class c"NSNotificationCenter" c"defaultCenter";
    fn observe(name: Id, object: Id, queue: Id, block: BlockPtr) -> Id = Instance c"NSNotificationCenter" c"addObserverForName:object:queue:usingBlock:";
    fn remove_observer(observer: Id) = Instance c"NSNotificationCenter" c"removeObserver:";
}

/// The method that installs a tap and says why it could not, of macOS 27:
/// the older one raises an exception instead, which would end the App.
mod newer {
    use crate::block::BlockPtr;
    use crate::objc::{Id, methods};

    methods! {
        pub fn install_tap_or_fail(bus: usize, size: u32, format: Id, error: *mut Id, block: BlockPtr) -> bool = Instance c"AVAudioNode" c"installTapOnBus:bufferSize:format:error:block:";
    }
}

framework! {
    pub struct InputSources = c"/System/Library/Frameworks/Carbon.framework/Frameworks/HIToolbox.framework/HIToolbox";
    fn {
        fn TISCopyCurrentKeyboardInputSource() -> CFTypeRef;
        fn TISGetInputSourceProperty(source: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    }
    const {
        kTISPropertyInputSourceLanguages: CFTypeRef;
    }
}

framework! {
    /// The name of the notification an engine posts when the microphone it
    /// listens to changes or goes (`AVAudioEngine.h`).
    pub struct Audio = c"/System/Library/Frameworks/AVFAudio.framework/AVFAudio";
    fn {}
    const {
        AVAudioEngineConfigurationChangeNotification: CFTypeRef;
    }
}

// SAFETY: the table holds functions, which any thread may call, and a
// constant string that never changes.
unsafe impl Send for InputSources {}
// SAFETY: as above.
unsafe impl Sync for InputSources {}

/// The frameworks this needs, opened the first time: never by a Moonship
/// that does not listen.
pub fn frameworks() -> Result<(), String> {
    static OPENED: OnceLock<Result<(), String>> = OnceLock::new();
    OPENED
        .get_or_init(|| {
            crate::os()?;
            crate::dl::open(c"/System/Library/Frameworks/AVFAudio.framework/AVFAudio")?;
            crate::dl::open(c"/System/Library/Frameworks/Speech.framework/Speech")?;
            Ok(())
        })
        .clone()
}

/// The methods to check that this macOS has: those of macOS 27 where it is
/// that or newer.
pub fn newer() -> &'static [objc::Signature] {
    if frameworks().is_ok() && objc::class(c"AVAudioNode").is_some_and(|class| {
        // SAFETY: a class, and a selector.
        unsafe { instances_respond(class, objc::sel(c"installTapOnBus:bufferSize:format:error:block:")) }
    }) {
        newer::SIGNATURES
    } else {
        &[]
    }
}

/// Whether the program may listen: it runs in an app that says, in its
/// Info.plist, why it uses the microphone and speech recognition, and the
/// frameworks open. macOS ends a program that asks for either without.
pub fn ready() -> Result<(), String> {
    frameworks()?;
    let bundle = objc::class(c"NSBundle").ok_or("no NSBundle")?;
    for key in ["NSMicrophoneUsageDescription", "NSSpeechRecognitionUsageDescription"] {
        let name = cf::string(key)?;
        let said = objc::autoreleasepool(|| {
            // SAFETY: the main bundle lives as long as the process; the
            // value, autoreleased, is only compared with nil in the pool.
            unsafe {
                let main = main_bundle(bundle);
                !main.is_null() && !info_value(main, name.as_id()).is_null()
            }
        });
        if !said {
            return Err(format!("the app's Info.plist has no {key}"));
        }
    }
    Ok(())
}

/// What macOS lets the App do, as it says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Never asked: the first press asks.
    NotAsked,
    /// Asked, and the answer has not come yet.
    Asking,
    Allowed,
    Refused,
    /// Not the person's to allow: a profile of the Mac forbids it.
    Restricted,
}

const NOT_ASKED: u8 = 0;
const ASKING: u8 = 1;

/// A question in flight, which macOS answers on a queue of its own.
static MICROPHONE_ASKED: AtomicU8 = AtomicU8::new(NOT_ASKED);
static RECOGNITION_ASKED: AtomicU8 = AtomicU8::new(NOT_ASKED);

/// What macOS says of the microphone.
pub fn microphone() -> Access {
    if ready().is_err() {
        return Access::Refused;
    }
    let Some(class) = objc::class(c"AVAudioApplication") else { return Access::Refused };
    // SAFETY: the shared AVAudioApplication lives as long as the process.
    let said = unsafe {
        let app = shared_audio_application(class);
        if app.is_null() {
            return Access::Refused;
        }
        record_permission(app)
    };
    // 'grnt', 'deny', 'undt' as four characters.
    match said {
        0x6772_6e74 => Access::Allowed,
        0x6465_6e79 => Access::Refused,
        _ if MICROPHONE_ASKED.load(Ordering::Acquire) == ASKING => Access::Asking,
        _ => Access::NotAsked,
    }
}

/// What macOS says of speech recognition.
pub fn recognition() -> Access {
    if ready().is_err() {
        return Access::Refused;
    }
    let Some(class) = objc::class(c"SFSpeechRecognizer") else { return Access::Refused };
    // SAFETY: a class method that only reads.
    match unsafe { authorization_status(class) } {
        3 => Access::Allowed,
        1 => Access::Refused,
        2 => Access::Restricted,
        _ if RECOGNITION_ASKED.load(Ordering::Acquire) == ASKING => Access::Asking,
        _ => Access::NotAsked,
    }
}

/// Asks the person whether the App may use the microphone, once: macOS
/// shows its question; `waker` wakes the window when it is answered.
pub fn ask_microphone(waker: Waker) -> Result<(), String> {
    ready()?;
    let class = objc::class(c"AVAudioApplication").ok_or("no AVAudioApplication")?;
    if MICROPHONE_ASKED.swap(ASKING, Ordering::AcqRel) == ASKING {
        return Ok(());
    }
    let block = HeapBlock::once1(move |_granted: bool| {
        MICROPHONE_ASKED.store(NOT_ASKED, Ordering::Release);
        waker.wake();
    });
    // SAFETY: a class method, and a block of `void (^)(BOOL)`, which it
    // copies.
    unsafe { request_record_permission(class, block.as_ptr()) };
    Ok(())
}

/// Asks the person whether the App may recognize speech, once, as above.
pub fn ask_recognition(waker: Waker) -> Result<(), String> {
    ready()?;
    let class = objc::class(c"SFSpeechRecognizer").ok_or("no SFSpeechRecognizer")?;
    if RECOGNITION_ASKED.swap(ASKING, Ordering::AcqRel) == ASKING {
        return Ok(());
    }
    let block = HeapBlock::once1(move |_status: isize| {
        RECOGNITION_ASKED.store(NOT_ASKED, Ordering::Release);
        waker.wake();
    });
    // SAFETY: a class method, and a block of
    // `void (^)(SFSpeechRecognizerAuthorizationStatus)`, which it copies.
    unsafe { request_authorization(class, block.as_ptr()) };
    Ok(())
}

/// A language the recognizer knows: its identifier (`tr-TR`), its name in
/// English, and whether this Mac recognizes it by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub id: String,
    pub name: String,
    pub on_device: bool,
}

/// The languages the recognizer knows, by their names. It asks no
/// question; it may take a moment, so a window calls it beside itself.
pub fn languages() -> Result<Vec<Language>, String> {
    frameworks()?;
    let recognizer = objc::class(c"SFSpeechRecognizer").ok_or("no SFSpeechRecognizer")?;
    let locale = objc::class(c"NSLocale").ok_or("no NSLocale")?;
    let english = cf::string("en")?;
    let mut found = objc::autoreleasepool(|| {
        // SAFETY: an autoreleased set of locales and the array of them,
        // used within the pool; each recognizer made is owned and let go.
        unsafe {
            let set = supported_locales(recognizer);
            if set.is_null() {
                return Vec::new();
            }
            let all = all_objects(set);
            let namer = locale_with_identifier(locale, english.as_id());
            let mut found = Vec::new();
            for i in 0..array_count(all) {
                let each = array_object_at(all, i);
                let identifier = locale_identifier(each);
                let id = cf::text(identifier);
                if id.is_empty() {
                    continue;
                }
                let name = if namer.is_null() { id.clone() } else { cf::text(display_name(namer, identifier)) };
                let made = Retained::take(init_with_locale(alloc(recognizer), each));
                let on_device = made.as_ref().is_some_and(|r| supports_on_device(r.id()));
                found.push(Language { id: id.replace('_', "-"), name: if name.is_empty() { id } else { name }, on_device });
            }
            found
        }
    });
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// The languages of the keyboard in use, as its input source names them
/// (`tr`, `en`): the main thread's to ask.
pub fn keyboard_languages() -> Vec<String> {
    static SOURCES: OnceLock<Option<InputSources>> = OnceLock::new();
    let Some(tis) = SOURCES.get_or_init(|| InputSources::load().ok()) else { return Vec::new() };
    let Ok(os) = crate::os() else { return Vec::new() };
    // SAFETY: an owned input source, let go below; its property is a
    // CFArray of CFStrings it keeps, read before it is let go.
    unsafe {
        let source = (tis.TISCopyCurrentKeyboardInputSource)();
        if source.is_null() {
            return Vec::new();
        }
        let list = (tis.TISGetInputSourceProperty)(source, tis.kTISPropertyInputSourceLanguages);
        let mut found = Vec::new();
        if !list.is_null() && (os.cf.CFGetTypeID)(list) == (os.cf.CFArrayGetTypeID)() {
            for i in 0..(os.cf.CFArrayGetCount)(list) {
                let each = (os.cf.CFArrayGetValueAtIndex)(list, i);
                if !each.is_null() && (os.cf.CFGetTypeID)(each) == (os.cf.CFStringGetTypeID)() {
                    found.push(cf::text(each.cast_mut().cast()));
                }
            }
        }
        (os.cf.CFRelease)(source);
        found
    }
}

/// The languages the person prefers, first the first (`en-TR`, `tr-TR`).
pub fn preferred() -> Vec<String> {
    let Some(locale) = objc::class(c"NSLocale") else { return Vec::new() };
    objc::autoreleasepool(|| {
        // SAFETY: an autoreleased array of strings, read within the pool.
        unsafe {
            let list = preferred_languages(locale);
            if list.is_null() {
                return Vec::new();
            }
            (0..array_count(list)).map(|i| cf::text(array_object_at(list, i))).collect()
        }
    })
}

/// What the recognizer told, in the order it came.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// All it has heard of what is said since it began, as it hears it now;
    /// `last` when it will say no more of it.
    Words { text: String, last: bool },
    /// Why it stopped: the error's domain, code and what it says.
    Failed { domain: String, code: isize, text: String },
}

/// What the microphone's thread and the recognizer's queue share with the
/// window.
#[derive(Debug)]
struct Shared {
    heard: Mutex<Vec<Heard>>,
    /// The request the microphone feeds: another one after the recognizer
    /// ended one while the person goes on.
    request: Mutex<Option<Retained>>,
    /// How loud the last moment was: the root of its mean square, and its
    /// loudest sample, as bits of f32; and a count of the moments.
    rms: AtomicU32,
    peak: AtomicU32,
    moments: AtomicU64,
    /// Frames since the window was last woken for the level.
    since: AtomicU64,
    wake_every: u64,
    done: AtomicBool,
    /// macOS stopped the engine: the microphone changed or went.
    moved: AtomicBool,
    /// Recording alone: the sound kept, 16 kHz mono, for a hearer that
    /// takes it whole; the microphone's rate; and where the next sample
    /// falls between two of the microphone's.
    record: bool,
    pcm: Mutex<Vec<i16>>,
    rate: f64,
    phase: Mutex<f64>,
    waker: Waker,
}

/// The rate a recording is kept at: what every hearer of a whole
/// recording takes.
pub const RATE: u32 = 16_000;
/// At most this many samples are kept: ten minutes.
const MOST_SAMPLES: usize = RATE as usize * 600;

// SAFETY: the request is only sent `appendAudioPCMBuffer:`, which Apple's
// samples call from the tap's thread, and is otherwise touched by the
// window's thread, each under the lock.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Shared {
    fn push(&self, heard: Heard) {
        self.heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(heard);
        self.waker.wake();
    }
}

/// The microphone listened to and the recognizer hearing it: until
/// [`Listener::finish`] or [`Listener::cancel`], or until dropped.
#[derive(Debug)]
pub struct Listener {
    engine: Retained,
    input: Id,
    recognizer: Option<Retained>,
    task: Option<Retained>,
    shared: Arc<Shared>,
    words: Vec<String>,
    tapped: bool,
    /// What the notification center gave for the engine's change, to be
    /// taken back when the microphone stops.
    observer: Option<Retained>,
}

/// Why listening could not begin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// This Mac cannot recognize the language by itself: it is not
    /// installed, or not one it knows.
    Language(String),
    /// The recognizer cannot be used now (Siri and Dictation turned off).
    Unavailable,
    /// No microphone is connected: the input's format has no rate or no
    /// channel (a Mac mini with nothing plugged in).
    NoMicrophone,
    /// A microphone that would not start.
    Microphone(String),
    /// The microphone chosen is not connected.
    Absent,
    Other(String),
}

/// What listening is for: the Mac's own recognizer, in a language and told
/// the person's words; or the sound alone, kept for a hearer elsewhere.
#[derive(Debug, Clone, Copy)]
pub enum Mode<'a> {
    Recognize { language: &'a str, words: &'a [String] },
    Record,
}

impl Listener {
    /// Starts listening: in `language` (`tr-TR`), the recognizer told the
    /// person's `words` (at most a hundred are taken); or recording alone.
    /// `microphone` is the id of the one chosen, none for the Mac's own.
    /// Only after the person allowed what it needs, or macOS would ask now;
    /// never from a test.
    pub fn start(mode: Mode<'_>, microphone_id: Option<&str>, waker: Waker) -> Result<Listener, Fault> {
        ready().map_err(Fault::Other)?;
        let recognizes = matches!(mode, Mode::Recognize { .. });
        if microphone() != Access::Allowed || recognizes && recognition() != Access::Allowed {
            return Err(Fault::Other("not allowed".into()));
        }
        let other = |what: &str| Fault::Other(what.to_owned());
        let engine_class = objc::class(c"AVAudioEngine").ok_or_else(|| other("no AVAudioEngine"))?;
        let (language, words) = match mode {
            Mode::Recognize { language, words } => (language, words),
            Mode::Record => ("", &[][..]),
        };
        objc::autoreleasepool(|| {
            // SAFETY: objects made here are owned (alloc and init) or
            // autoreleased and used within the pool; the input node lives
            // as long as its engine, which the listener keeps.
            unsafe {
                let recognizer = if recognizes {
                    let recognizer_class = objc::class(c"SFSpeechRecognizer").ok_or_else(|| other("no SFSpeechRecognizer"))?;
                    let locale_class = objc::class(c"NSLocale").ok_or_else(|| other("no NSLocale"))?;
                    let id = cf::string(language).map_err(Fault::Other)?;
                    let locale = locale_with_identifier(locale_class, id.as_id());
                    if locale.is_null() {
                        return Err(Fault::Language(language.to_owned()));
                    }
                    let recognizer = Retained::take(init_with_locale(alloc(recognizer_class), locale)).ok_or_else(|| Fault::Language(language.to_owned()))?;
                    if !supports_on_device(recognizer.id()) {
                        return Err(Fault::Language(language.to_owned()));
                    }
                    if !recognizer_available(recognizer.id()) {
                        return Err(Fault::Unavailable);
                    }
                    Some(recognizer)
                } else {
                    None
                };
                let engine = Retained::take(init(alloc(engine_class))).ok_or_else(|| other("no audio engine"))?;
                let input = input_node(engine.id());
                if input.is_null() {
                    return Err(Fault::NoMicrophone);
                }
                // The microphone chosen, before its format is read: the
                // format is then that microphone's.
                if let Some(id) = microphone_id {
                    let unit = audio_unit(input);
                    if unit.is_null() || crate::audio::choose(unit, id).is_err() {
                        return Err(Fault::Absent);
                    }
                }
                // The hardware's side and the side a tap sees: both must
                // have a rate and a channel, or installing a tap raises an
                // exception, which would end the App.
                let mut rate = 0.0;
                for format in [input_format(input, 0), output_format(input, 0)] {
                    if format.is_null() || !usable(sample_rate(format), channel_count(format)) {
                        return Err(Fault::NoMicrophone);
                    }
                    rate = sample_rate(format);
                }
                let shared = Arc::new(Shared {
                    heard: Mutex::new(Vec::new()),
                    request: Mutex::new(None),
                    rms: AtomicU32::new(0),
                    peak: AtomicU32::new(0),
                    moments: AtomicU64::new(0),
                    since: AtomicU64::new(0),
                    // Some twenty times a second.
                    wake_every: (rate / 20.0).max(1.0) as u64,
                    done: AtomicBool::new(false),
                    moved: AtomicBool::new(false),
                    record: !recognizes,
                    pcm: Mutex::new(Vec::new()),
                    rate,
                    phase: Mutex::new(0.0),
                    waker,
                });
                let mut listener = Listener { engine, input, recognizer, task: None, shared, words: words.iter().take(100).cloned().collect(), tapped: false, observer: None };
                if recognizes {
                    listener.recognize()?;
                }
                // macOS stops the engine when the microphone changes or
                // goes, and says so on a queue of its own: the window is
                // woken to finish, with what was heard kept. Nothing else
                // is done there (`AVAudioEngine.h`: the engine must not go
                // from within the handler).
                if let (Ok(audio), Some(center)) = (Audio::load(), objc::class(c"NSNotificationCenter")) {
                    let moved = listener.shared.clone();
                    let block = HeapBlock::new1(move |_note: Id| {
                        if !moved.done.swap(true, Ordering::AcqRel) {
                            moved.moved.store(true, Ordering::Release);
                            moved.waker.wake();
                        }
                    });
                    let name = audio.AVAudioEngineConfigurationChangeNotification as Id;
                    let token = observe(notification_center(center), name, listener.engine.id(), std::ptr::null_mut(), block.as_ptr());
                    listener.observer = Retained::retain(token);
                }
                let tap_shared = listener.shared.clone();
                let tap = HeapBlock::new2(move |buffer: Id, _when: Id| tap_shared.feed(buffer));
                // No format of ours: the bus's own, which cannot disagree
                // with the hardware's (`AVAudioNode.h`: "If non-nil,
                // attempts to apply this as the format").
                let own: Id = std::ptr::null_mut();
                let tapped = if newer().is_empty() {
                    install_tap(input, 0, 1024, own, tap.as_ptr());
                    true
                } else {
                    let mut error: Id = std::ptr::null_mut();
                    let tapped = newer::install_tap_or_fail(input, 0, 1024, own, &mut error, tap.as_ptr());
                    if !tapped {
                        return Err(Fault::Microphone(cf::error_text(error)));
                    }
                    tapped
                };
                listener.tapped = tapped;
                prepare_engine(listener.engine.id());
                let mut error: Id = std::ptr::null_mut();
                if !start_engine(listener.engine.id(), &mut error) {
                    return Err(Fault::Microphone(cf::error_text(error)));
                }
                Ok(listener)
            }
        })
    }

    /// A request and its task: the first, or the next after the recognizer
    /// ended one while the person went on.
    fn recognize(&mut self) -> Result<(), Fault> {
        let class = objc::class(c"SFSpeechAudioBufferRecognitionRequest").ok_or_else(|| Fault::Other("no request".into()))?;
        let strings: Vec<cf::Cf> = self.words.iter().filter_map(|w| cf::string(w).ok()).collect();
        objc::autoreleasepool(|| {
            // SAFETY: an owned request, an autoreleased array of the words,
            // and a task the listener keeps; the handler block is copied by
            // the recognizer.
            unsafe {
                let request = Retained::take(init(alloc(class))).ok_or_else(|| Fault::Other("no request".into()))?;
                set_partial_results(request.id(), true);
                set_on_device(request.id(), true);
                set_punctuation(request.id(), true);
                // SFSpeechRecognitionTaskHintDictation.
                set_task_hint(request.id(), 1);
                if !strings.is_empty() {
                    let mut ids: Vec<Id> = strings.iter().map(cf::Cf::as_id).collect();
                    if let Some(array) = objc::class(c"NSArray") {
                        let list = array_with_objects(array, ids.as_mut_ptr(), ids.len());
                        if !list.is_null() {
                            set_contextual_strings(request.id(), list);
                        }
                    }
                }
                let shared = self.shared.clone();
                let handler = HeapBlock::new2(move |result: Id, error: Id| {
                    if !result.is_null() {
                        let text = objc::autoreleasepool(|| cf::text(formatted_string(best_transcription(result))));
                        shared.push(Heard::Words { text, last: result_is_final(result) });
                    }
                    if !error.is_null() {
                        let (domain, code, text) = objc::autoreleasepool(|| (cf::text(error_domain(error)), error_code(error), cf::text(error_description(error))));
                        shared.push(Heard::Failed { domain, code, text });
                    }
                });
                let Some(recognizer) = &self.recognizer else { return Ok(()) };
                let task = recognition_task(recognizer.id(), request.id(), handler.as_ptr());
                self.task = Retained::retain(task);
                *self.shared.request.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(request);
            }
            Ok(())
        })
    }

    /// What was heard since the last time.
    pub fn take(&self) -> Vec<Heard> {
        std::mem::take(&mut *self.shared.heard.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// How loud the last moment was: the root of its mean square and its
    /// loudest sample, from 0 to 1; and how many moments there were.
    pub fn level(&self) -> (f32, f32, u64) {
        let shared = &self.shared;
        (f32::from_bits(shared.rms.load(Ordering::Acquire)), f32::from_bits(shared.peak.load(Ordering::Acquire)), shared.moments.load(Ordering::Acquire))
    }

    /// Whether macOS stopped listening because the microphone changed or
    /// went: what was heard is kept, and [`Listener::finish`] recognizes
    /// the rest.
    pub fn moved(&self) -> bool {
        self.shared.moved.load(Ordering::Acquire)
    }

    /// Whether the microphone still gives sound: macOS stops it when the
    /// microphone goes, or another is chosen.
    pub fn running(&self) -> bool {
        // SAFETY: a live engine.
        unsafe { engine_running(self.engine.id()) }
    }

    /// Hears on after the recognizer ended what it heard, while the person
    /// goes on talking.
    pub fn again(&mut self) -> Result<(), Fault> {
        if self.shared.done.load(Ordering::Acquire) || self.recognizer.is_none() {
            return Ok(());
        }
        self.recognize()
    }

    /// Stops the microphone: what was said is recognized to its end, and
    /// told as words that are `last`.
    pub fn finish(&mut self) {
        self.stop_microphone();
        let request = self.shared.request.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if let Some(request) = request {
            // SAFETY: a live request.
            unsafe { end_audio(request.id()) };
        }
    }

    /// The sound recorded so far, 16 kHz mono, taken: none when it
    /// recognizes.
    pub fn recorded(&self) -> Vec<i16> {
        std::mem::take(&mut *self.shared.pcm.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// Stops listening, and throws away what was heard.
    pub fn cancel(&mut self) {
        self.stop_microphone();
        self.shared.request.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if let Some(task) = self.task.take() {
            // SAFETY: a live task.
            unsafe { cancel_task(task.id()) };
        }
    }

    fn stop_microphone(&mut self) {
        self.shared.done.store(true, Ordering::Release);
        // SAFETY: the engine is live and its input node with it; the
        // observer is the center's token, taken back once.
        unsafe {
            if let (Some(observer), Some(center)) = (self.observer.take(), objc::class(c"NSNotificationCenter")) {
                remove_observer(notification_center(center), observer.id());
            }
            if std::mem::take(&mut self.tapped) {
                remove_tap(self.input, 0);
            }
            stop_engine(self.engine.id());
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if !self.shared.done.load(Ordering::Acquire) || self.task.is_some() || self.tapped || self.observer.is_some() {
            self.cancel();
        }
    }
}

/// Whether a microphone's format can be listened to: a rate above 0 and at
/// least one channel. A Mac with no microphone gives 0 Hz and no channel,
/// and a tap on that raises an exception.
fn usable(rate: f64, channels: u32) -> bool {
    rate.is_finite() && rate > 0.0 && channels > 0
}

impl Shared {
    /// Keeps a moment of sound at 16 kHz, its first channel, each sample
    /// drawn between the two of the microphone's it falls between.
    ///
    /// # Safety
    /// `buffer` is a live buffer of float samples, as the input node gives.
    unsafe fn keep(&self, buffer: Id) {
        // SAFETY: as the caller says.
        let (first, frames, stride) = unsafe {
            let channels = float_channel_data(buffer).cast::<*const f32>();
            if channels.is_null() || (*channels).is_null() {
                return;
            }
            (*channels, frame_length(buffer) as usize, buffer_stride(buffer).max(1))
        };
        let step = self.rate / f64::from(RATE);
        if !step.is_finite() || step <= 0.0 {
            return;
        }
        let mut pcm = self.pcm.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut phase = self.phase.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let sample = |i: usize| -> f32 {
            // SAFETY: `i` is below `frames`, each `stride` apart.
            let value = unsafe { *first.add(i * stride) };
            if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 }
        };
        while *phase < frames as f64 && pcm.len() < MOST_SAMPLES {
            let at = *phase as usize;
            let between = (*phase - at as f64) as f32;
            let next = if at + 1 < frames { sample(at + 1) } else { sample(at) };
            let value = sample(at) * (1.0 - between) + next * between;
            pcm.push((value * f32::from(i16::MAX)) as i16);
            *phase += step;
        }
        *phase -= frames as f64;
        if *phase < 0.0 {
            *phase = 0.0;
        }
    }

    /// A moment of sound from the microphone, on its thread: to the
    /// recognizer, and how loud it is for the window.
    fn feed(&self, buffer: Id) {
        if buffer.is_null() || self.done.load(Ordering::Acquire) {
            return;
        }
        // SAFETY: a live buffer of float samples, as the input node gives;
        // its first channel's samples, `frameLength` of them `stride` apart.
        let (rms, peak, frames) = unsafe {
            let frames = frame_length(buffer) as usize;
            let stride = buffer_stride(buffer).max(1);
            let channels = float_channel_data(buffer).cast::<*const f32>();
            if channels.is_null() || (*channels).is_null() || frames == 0 {
                (0.0, 0.0, frames)
            } else {
                let first = *channels;
                let (mut sum, mut peak) = (0.0f64, 0.0f32);
                for i in 0..frames {
                    let sample = *first.add(i * stride);
                    let sample = if sample.is_finite() { sample } else { 0.0 };
                    sum += f64::from(sample) * f64::from(sample);
                    peak = peak.max(sample.abs());
                }
                (((sum / frames as f64).sqrt()) as f32, peak.min(1.0), frames)
            }
        };
        if self.record {
            // SAFETY: as above.
            unsafe { self.keep(buffer) };
        } else if let Some(request) = self.request.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
            // SAFETY: a live request, and the buffer the tap was given.
            unsafe { append_buffer(request.id(), buffer) };
        }
        self.rms.store(rms.to_bits(), Ordering::Release);
        self.peak.store(peak.to_bits(), Ordering::Release);
        self.moments.fetch_add(1, Ordering::AcqRel);
        let since = self.since.fetch_add(frames as u64, Ordering::AcqRel) + frames as u64;
        if since >= self.wake_every {
            self.since.store(0, Ordering::Release);
            self.waker.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::usable;

    #[test]
    fn a_format_without_a_rate_or_a_channel_is_no_microphone() {
        assert!(usable(48_000.0, 1));
        assert!(usable(44_100.0, 2));
        assert!(!usable(0.0, 1));
        assert!(!usable(48_000.0, 0));
        assert!(!usable(0.0, 0));
        assert!(!usable(-1.0, 1));
        assert!(!usable(f64::NAN, 1));
        assert!(!usable(f64::INFINITY, 1));
    }
}
