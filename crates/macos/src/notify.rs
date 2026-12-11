//! System notifications through `UserNotifications` (`UNUserNotificationCenter`).
//!
//! `UNUserNotificationCenter` aborts the process with an uncaught Objective-C
//! exception (`bundleProxyForCurrentProcess is nil`) if called outside a real
//! `.app` bundle, so [`Center::start`] checks [`is_app_bundle`] before ever
//! touching it. Completion handlers and delegate callbacks may run on a
//! background queue; they record state atomically or under a mutex and wake the
//! main thread through [`Waker`].

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::appkit::{self, Waker};
use crate::block::{BlockPtr, HeapBlock};
use crate::cf;
use crate::objc::{self, ClassDecl, Id, Owner, Retained, Sel, Signature, methods};

/// `UNAuthorizationOptions`: badge, sound and alert.
const AUTH_BADGE: usize = 1 << 0;
const AUTH_SOUND: usize = 1 << 1;
const AUTH_ALERT: usize = 1 << 2;
const AUTH_OPTIONS: usize = AUTH_BADGE | AUTH_SOUND | AUTH_ALERT;

/// `UNAuthorizationStatus` raw values.
const STATUS_DENIED: isize = 1;
const STATUS_AUTHORIZED: isize = 2;
const STATUS_PROVISIONAL: isize = 3;

/// `UNNotificationPresentationOptions` raw values.
const PRESENT_SOUND: usize = 1 << 1;
const PRESENT_LIST: usize = 1 << 3;
const PRESENT_BANNER: usize = 1 << 4;

/// `UNNotificationDefaultActionIdentifier`: the user clicked the notification.
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";

/// Authorization state of `UNUserNotificationCenter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Auth {
    /// Never asked in this launch and not yet known to be authorized or denied.
    NotAsked = 0,
    /// `requestAuthorizationWithOptions:completionHandler:` is in flight.
    Asking = 1,
    /// Authorized to post notifications.
    Granted = 2,
    /// User denied notifications.
    Denied = 3,
}

impl Auth {
    fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Auth::Asking,
            2 => Auth::Granted,
            3 => Auth::Denied,
            _ => Auth::NotAsked,
        }
    }
}

/// The sound attached to a posted notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound<'a> {
    None,
    Default,
    Named(&'a str),
}

methods! {
    fn current_center() -> Id = Class c"UNUserNotificationCenter" c"currentNotificationCenter";
    fn set_delegate(delegate: Id) = Instance c"UNUserNotificationCenter" c"setDelegate:";
    fn get_settings(handler: BlockPtr) = Instance c"UNUserNotificationCenter" c"getNotificationSettingsWithCompletionHandler:";
    fn request_authorization(options: usize, handler: BlockPtr) = Instance c"UNUserNotificationCenter" c"requestAuthorizationWithOptions:completionHandler:";
    fn add_request(request: Id, handler: BlockPtr) = Instance c"UNUserNotificationCenter" c"addNotificationRequest:withCompletionHandler:";
    fn remove_delivered(identifiers: Id) = Instance c"UNUserNotificationCenter" c"removeDeliveredNotificationsWithIdentifiers:";
    fn authorization_status() -> isize = Instance c"UNNotificationSettings" c"authorizationStatus";
    fn set_title(title: Id) = Instance c"UNMutableNotificationContent" c"setTitle:";
    fn set_body(body: Id) = Instance c"UNMutableNotificationContent" c"setBody:";
    fn set_sound(sound: Id) = Instance c"UNMutableNotificationContent" c"setSound:";
    fn set_thread_identifier(thread: Id) = Instance c"UNMutableNotificationContent" c"setThreadIdentifier:";
    fn sound_named(name: Id) -> Id = Class c"UNNotificationSound" c"soundNamed:";
    fn default_sound() -> Id = Class c"UNNotificationSound" c"defaultSound";
    fn request_with_identifier(identifier: Id, content: Id, trigger: Id) -> Id = Class c"UNNotificationRequest" c"requestWithIdentifier:content:trigger:";
    fn action_identifier() -> Id = Instance c"UNNotificationResponse" c"actionIdentifier";
    fn response_notification() -> Id = Instance c"UNNotificationResponse" c"notification";
    fn notification_request() -> Id = Instance c"UNNotification" c"request";
    fn request_content() -> Id = Instance c"UNNotificationRequest" c"content";
    fn content_thread_identifier() -> Id = Instance c"UNNotificationContent" c"threadIdentifier";
    fn content_sound() -> Id = Instance c"UNNotificationContent" c"sound";
    fn array_with_objects(objects: *mut Id, count: usize) -> Id = Class c"NSArray" c"arrayWithObjects:count:";
    fn new_object() -> Id = Class c"NSObject" c"new";
}

/// The `UNUserNotificationCenterDelegate` callbacks implemented here, for
/// `tests/signatures.rs` to verify against the runtime.
pub const DELEGATE_CALLBACKS: &[Signature] = &[
    Signature {
        owner: Owner::Protocol(c"UNUserNotificationCenterDelegate"),
        selector: c"userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:",
        declared: || <extern "C" fn(Id, Sel, Id, Id, BlockPtr) as objc::Imp>::encoding(),
    },
    Signature {
        owner: Owner::Protocol(c"UNUserNotificationCenterDelegate"),
        selector: c"userNotificationCenter:willPresentNotification:withCompletionHandler:",
        declared: || <extern "C" fn(Id, Sel, Id, Id, BlockPtr) as objc::Imp>::encoding(),
    },
];

/// Whether the running process lives inside a real `.app` bundle whose
/// `CFBundleIdentifier` matches `expected_id`, decided from `NSBundle.mainBundle`.
pub fn is_app_bundle(expected_id: &str) -> bool {
    let Some(id) = appkit::bundle() else { return false };
    let Some(path) = appkit::bundle_path() else { return false };
    id == expected_id && path.ends_with(".app")
}

/// Whether `name` exists directly in the main bundle's `Contents/Resources/`
/// folder, where `+[UNNotificationSound soundNamed:]` searches.
pub fn bundle_has_resource(name: &str) -> bool {
    appkit::bundle_path().is_some_and(|path| Path::new(&path).join("Contents/Resources").join(name).is_file())
}

/// Shared state between `Center` (main thread) and the notification delegate /
/// completion handlers (which run on arbitrary queues).
#[derive(Debug)]
struct Shared {
    auth: AtomicU8,
    clicks: Mutex<VecDeque<Option<u32>>>,
    waker: Waker,
}

static DELEGATE_STATE: OnceLock<Arc<Shared>> = OnceLock::new();

fn log_add_error(error: Id) {
    if !error.is_null() {
        // SAFETY: `error` is a live `NSError` passed by `UNUserNotificationCenter`.
        let message = objc::autoreleasepool(|| unsafe { cf::error_text(error) });
        eprintln!("moonship: cannot post a notification: {message}");
    }
}

crate::global_block! {
    static ADD_COMPLETION(error: Id) = log_add_error;
}

/// Live handle to `UNUserNotificationCenter` for a bundled App.
#[derive(Debug)]
pub struct Center {
    center: Id,
    _delegate: Retained,
    shared: Arc<Shared>,
}

impl Center {
    /// Connects to `UNUserNotificationCenter`, installs its delegate, and
    /// quietly reads existing authorization settings without prompting.
    /// Refuses to touch `UNUserNotificationCenter` unless [`is_app_bundle`] is
    /// true for `expected_bundle_id`.
    pub fn start(expected_bundle_id: &str, waker: Waker) -> Result<Center, String> {
        crate::os()?;
        if !is_app_bundle(expected_bundle_id) {
            return Err("not running in a Moonship.app bundle".into());
        }
        let center_class = objc::class(c"UNUserNotificationCenter").ok_or("no UNUserNotificationCenter")?;
        let delegate_cls = delegate_class()?;
        let shared = Arc::new(Shared {
            auth: AtomicU8::new(Auth::NotAsked as u8),
            clicks: Mutex::new(VecDeque::new()),
            waker,
        });
        DELEGATE_STATE.set(shared.clone()).map_err(|_| "notification delegate is already set")?;
        // SAFETY: running inside a verified `.app` bundle; `currentNotificationCenter`
        // lives for the process and its delegate is retained by `Center`.
        let (center, delegate) = unsafe {
            let center = current_center(center_class);
            if center.is_null() {
                return Err("no UNUserNotificationCenter".into());
            }
            let delegate = Retained::take(new_object(delegate_cls)).ok_or("no notification delegate")?;
            set_delegate(center, delegate.id());
            (center, delegate)
        };
        let center = Center { center, _delegate: delegate, shared };
        // An already authorized user gets notifications on the very first
        // background Alert, without being asked.
        center.refresh();
        Ok(center)
    }

    /// Reads the authorization again, quietly, never asking: the user may
    /// have allowed or turned off Moonship's notifications in System
    /// Settings since. Turned off, the App sounds its Alerts itself again.
    /// A question in flight stays one until it is answered.
    pub fn refresh(&self) {
        let state = self.shared.clone();
        let block = HeapBlock::once1(move |settings: Id| {
            if settings.is_null() {
                return;
            }
            // SAFETY: `settings` is a live `UNNotificationSettings`.
            let status = unsafe { authorization_status(settings) };
            let next = match status {
                STATUS_AUTHORIZED | STATUS_PROVISIONAL => Auth::Granted,
                STATUS_DENIED => Auth::Denied,
                _ => Auth::NotAsked,
            };
            let _ = state.auth.try_update(Ordering::AcqRel, Ordering::Acquire, |now| (next != Auth::NotAsked || now != Auth::Asking as u8).then_some(next as u8));
        });
        // SAFETY: `self.center` is live and `block` matches `void (^)(UNNotificationSettings *)`.
        unsafe { get_settings(self.center, block.as_ptr()) };
    }

    pub fn auth(&self) -> Auth {
        Auth::from_u8(self.shared.auth.load(Ordering::Acquire))
    }

    /// Asks macOS for alert, sound and badge authorization the first time a
    /// notification would be posted.
    pub fn request_authorization(&self) {
        if self.shared.auth.compare_exchange(Auth::NotAsked as u8, Auth::Asking as u8, Ordering::AcqRel, Ordering::Acquire).is_err() {
            return;
        }
        let state = self.shared.clone();
        let block = HeapBlock::once2(move |granted: bool, error: Id| {
            if !error.is_null() {
                // SAFETY: `error` is a live `NSError`.
                let message = objc::autoreleasepool(|| unsafe { cf::error_text(error) });
                eprintln!("moonship: notification authorization error: {message}");
            }
            let next = if granted { Auth::Granted } else { Auth::Denied };
            state.auth.store(next as u8, Ordering::Release);
            state.waker.wake();
        });
        // SAFETY: `self.center` is live and `block` matches `void (^)(BOOL, NSError *)`.
        unsafe { request_authorization(self.center, AUTH_OPTIONS, block.as_ptr()) };
    }

    /// Posts an immediate local notification through `UNUserNotificationCenter`.
    pub fn post(&self, identifier: &str, thread: &str, title: &str, body: &str, sound: Sound<'_>) -> Result<(), String> {
        let content_class = objc::class(c"UNMutableNotificationContent").ok_or("no UNMutableNotificationContent")?;
        let request_class = objc::class(c"UNNotificationRequest").ok_or("no UNNotificationRequest")?;
        let sound_class = objc::class(c"UNNotificationSound").ok_or("no UNNotificationSound")?;
        let identifier = cf::string(identifier)?;
        let thread = cf::string(thread)?;
        let title = cf::string(title)?;
        let body = (!body.is_empty()).then(|| cf::string(body)).transpose()?;
        let sound_name = match sound {
            Sound::Named(name) => Some(cf::string(name)?),
            Sound::None | Sound::Default => None,
        };
        objc::autoreleasepool(|| {
            // SAFETY: newly allocated `UNMutableNotificationContent` and
            // autoreleased `UNNotificationSound` / `UNNotificationRequest`
            // used within the pool; `ADD_COMPLETION` is a static global block.
            unsafe {
                let content = Retained::take(new_object(content_class)).ok_or("no notification content")?;
                set_title(content.id(), title.as_id());
                if let Some(body) = &body {
                    set_body(content.id(), body.as_id());
                }
                set_thread_identifier(content.id(), thread.as_id());
                let ns_sound = match sound {
                    Sound::None => std::ptr::null_mut(),
                    Sound::Default => default_sound(sound_class),
                    Sound::Named(_) => sound_named(sound_class, sound_name.as_ref().expect("sound name").as_id()),
                };
                if !ns_sound.is_null() {
                    set_sound(content.id(), ns_sound);
                }
                let request = request_with_identifier(request_class, identifier.as_id(), content.id(), std::ptr::null_mut());
                if request.is_null() {
                    return Err("no notification request".into());
                }
                add_request(self.center, request, ADD_COMPLETION.as_ptr());
                Ok(())
            }
        })
    }

    /// Removes delivered notifications with `identifiers` from Notification Center.
    pub fn remove_delivered(&self, identifiers: &[String]) {
        if identifiers.is_empty() {
            return;
        }
        let Some(array_class) = objc::class(c"NSArray") else { return };
        let Ok(strings): Result<Vec<_>, _> = identifiers.iter().map(|id| cf::string(id)).collect() else { return };
        let mut ids: Vec<Id> = strings.iter().map(|s| s.as_id()).collect();
        objc::autoreleasepool(|| {
            // SAFETY: `ids` holds valid `NSString` pointers for the call.
            unsafe {
                let array = array_with_objects(array_class, ids.as_mut_ptr(), ids.len());
                if !array.is_null() {
                    remove_delivered(self.center, array);
                }
            }
        });
    }

    /// Drains any notification clicks delivered since the last wake.
    pub fn take_clicks(&self) -> Vec<Option<u32>> {
        let mut clicks = self.shared.clicks.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        clicks.drain(..).collect()
    }
}

fn delegate_class() -> Result<Id, String> {
    static CLASS: OnceLock<Result<usize, String>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            let mut decl = ClassDecl::new(c"MoonshipNotificationDelegate", c"NSObject").ok_or("cannot define MoonshipNotificationDelegate")?;
            let did_receive: extern "C" fn(Id, Sel, Id, Id, BlockPtr) = did_receive_response;
            let will_present: extern "C" fn(Id, Sel, Id, Id, BlockPtr) = will_present_notification;
            if !(decl.protocol(c"UNUserNotificationCenterDelegate")
                && decl.method(c"userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:", did_receive)
                && decl.method(c"userNotificationCenter:willPresentNotification:withCompletionHandler:", will_present))
            {
                return Err("cannot define MoonshipNotificationDelegate's methods".into());
            }
            Ok(decl.register() as usize)
        })
        .clone()
        .map(|class| class as Id)
}

extern "C" fn did_receive_response(_: Id, _: Sel, _: Id, response: Id, completion: BlockPtr) {
    if let Some(state) = DELEGATE_STATE.get()
        && !response.is_null()
    {
        let clicked = objc::autoreleasepool(|| {
            // SAFETY: `response` is a live `UNNotificationResponse`.
            unsafe {
                let action = cf::text(action_identifier(response));
                if action != DEFAULT_ACTION {
                    return None;
                }
                let notification = response_notification(response);
                let request = if notification.is_null() { std::ptr::null_mut() } else { notification_request(notification) };
                let content = if request.is_null() { std::ptr::null_mut() } else { request_content(request) };
                let thread = if content.is_null() { String::new() } else { cf::text(content_thread_identifier(content)) };
                Some(thread.parse::<u32>().ok())
            }
        });
        if let Some(id) = clicked {
            state.clicks.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back(id);
            state.waker.wake();
        }
    }
    if !completion.is_null() {
        // SAFETY: `UserNotifications` passes a `void (^)(void)` completion block
        // that must be called exactly once.
        unsafe { completion.call::<_, ()>(()) };
    }
}

extern "C" fn will_present_notification(_: Id, _: Sel, _: Id, notification: Id, completion: BlockPtr) {
    let has_sound = !notification.is_null()
        && objc::autoreleasepool(|| {
            // SAFETY: `notification` is a live `UNNotification`.
            unsafe {
                let request = notification_request(notification);
                let content = if request.is_null() { std::ptr::null_mut() } else { request_content(request) };
                !content.is_null() && !content_sound(content).is_null()
            }
        });
    let options = PRESENT_LIST | PRESENT_BANNER | if has_sound { PRESENT_SOUND } else { 0 };
    if !completion.is_null() {
        // SAFETY: `UserNotifications` passes a `void (^)(UNNotificationPresentationOptions)`
        // completion block that must be called exactly once.
        unsafe { completion.call::<_, ()>((options,)) };
    }
}
