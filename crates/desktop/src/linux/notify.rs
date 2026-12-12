//! Freedesktop notifications. GTK and libnotify dispatch on the same
//! main context, so activating a notification can select its Terminal.
use super::window::Waker;
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

library!(c"libnotify.so.4",
    notify_init(name: *const c_char) -> i32;
    notify_notification_new(title:*const c_char,body:*const c_char,icon:*const c_char) -> Ptr;
    notify_notification_set_hint(notification:Ptr,key:*const c_char,value:Ptr);
    notify_notification_add_action(notification:Ptr,key:*const c_char,label:*const c_char,callback:extern "C" fn(Ptr,Ptr,Ptr),data:Ptr,free:extern "C" fn(Ptr));
    notify_notification_show(notification:Ptr,error:Ptr) -> i32;
    notify_notification_close(notification:Ptr,error:Ptr) -> i32;
    g_variant_new_boolean(value:i32) -> Ptr;
    g_object_unref(object:Ptr);
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    NotAsked,
    Asking,
    Granted,
    Denied,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound<'a> {
    None,
    Default,
    Named(&'a str),
}

pub fn is_app_bundle(_: &str) -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
}
pub fn bundle_has_resource(_: &str) -> bool {
    false
}

type Clicks = Rc<RefCell<Vec<Option<u32>>>>;
struct Action {
    terminal: Option<u32>,
    clicks: Clicks,
    waker: Waker,
}
extern "C" fn clicked(_: Ptr, _: Ptr, data: Ptr) {
    let action = unsafe { &*data.cast::<Action>() };
    action.clicks.borrow_mut().push(action.terminal);
    action.waker.wake();
}
extern "C" fn release(data: Ptr) {
    drop(unsafe { Box::from_raw(data.cast::<Action>()) });
}

#[derive(Debug)]
pub struct Center {
    live: RefCell<HashMap<String, Ptr>>,
    clicks: Clicks,
    waker: Waker,
}

impl Center {
    pub fn start(_: &str, waker: Waker) -> Result<Self, String> {
        if handle(c"libnotify.so.4") == 0 || unsafe { notify_init(c"Moonship".as_ptr()) } == 0 {
            return Err("no freedesktop notifications".into());
        }
        Ok(Self {
            live: RefCell::default(),
            clicks: Rc::default(),
            waker,
        })
    }
    // Freedesktop decides delivery with each post.
    pub fn refresh(&self) {}
    pub fn auth(&self) -> Auth {
        Auth::Granted
    }
    pub fn request_authorization(&self) {
        self.waker.wake();
    }
    pub fn post(&self, id: &str, thread: &str, title: &str, body: &str, sound: Sound<'_>) -> Result<(), String> {
        self.remove(id);
        let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let action = Action {
            terminal: thread.parse().ok(),
            clicks: self.clicks.clone(),
            waker: self.waker.clone(),
        };
        // SAFETY: the notification owns the boxed callback data until
        // its final unref, including when show fails.
        unsafe {
            let notice = notify_notification_new(name(title).as_ptr(), name(&body).as_ptr(), c"moonship".as_ptr());
            if notice.is_null() {
                return Err("cannot create notification".into());
            }
            notify_notification_add_action(
                notice,
                c"default".as_ptr(),
                c"Open".as_ptr(),
                clicked,
                Box::into_raw(Box::new(action)).cast(),
                release,
            );
            if sound == Sound::None {
                notify_notification_set_hint(notice, c"suppress-sound".as_ptr(), g_variant_new_boolean(1));
            }
            if notify_notification_show(notice, ptr::null_mut()) == 0 {
                g_object_unref(notice);
                return Err("notification was declined".into());
            }
            self.live.borrow_mut().insert(id.to_owned(), notice);
        }
        Ok(())
    }
    fn remove(&self, id: &str) {
        if let Some(notice) = self.live.borrow_mut().remove(id) {
            unsafe {
                notify_notification_close(notice, ptr::null_mut());
                g_object_unref(notice);
            }
        }
    }
    pub fn remove_delivered(&self, ids: &[String]) {
        for id in ids {
            self.remove(id);
        }
    }
    pub fn take_clicks(&self) -> Vec<Option<u32>> {
        self.clicks.take()
    }
}
impl Drop for Center {
    fn drop(&mut self) {
        for (_, notice) in self.live.get_mut().drain() {
            unsafe {
                g_object_unref(notice);
            }
        }
    }
}
