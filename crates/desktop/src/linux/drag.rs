//! Files dragged out of the window to a file manager or another application:
//! a copy of each goes where they are let go.
use super::Ptr;
use super::window::View;
use std::ffi::c_char;
use std::sync::atomic::{AtomicUsize, Ordering};

library!(
    c"libgtk-4.so.1",
    gtk_native_get_surface(native: Ptr) -> Ptr;
    gdk_surface_get_display(surface: Ptr) -> Ptr;
    gdk_display_get_default_seat(display: Ptr) -> Ptr;
    gdk_seat_get_pointer(seat: Ptr) -> Ptr;
    gdk_content_provider_new_for_bytes(mime: *const c_char, bytes: Ptr) -> Ptr;
    gdk_drag_begin(surface: Ptr, device: Ptr, content: Ptr, actions: u32, dx: f64, dy: f64) -> Ptr;
    gtk_drag_icon_get_for_drag(drag: Ptr) -> Ptr;
    gtk_drag_icon_set_child(icon: Ptr, child: Ptr);
    gtk_image_new_from_icon_name(name: *const c_char) -> Ptr;
    gtk_image_set_pixel_size(image: Ptr, size: i32);
);
library!(
    c"libglib-2.0.so.0",
    g_bytes_new(data: *const u8, len: usize) -> Ptr;
    g_bytes_unref(bytes: Ptr);
);
library!(
    c"libgobject-2.0.so.0",
    g_object_unref(object: Ptr);
    g_signal_connect_data(object: Ptr, signal: *const c_char, handler: *const (), data: Ptr, destroy: *const (), flags: u32) -> u64;
);

/// How many files are held over a window now: they are put into it once they
/// are let go.
static HELD: AtomicUsize = AtomicUsize::new(0);

pub fn held() -> usize {
    HELD.load(Ordering::Relaxed)
}

pub fn hold(files: usize) {
    HELD.store(files, Ordering::Relaxed);
}

/// GDK_ACTION_COPY: nothing is ever moved out of where it is.
const COPY: u32 = 1;

/// Files as a file manager reads them: an address each, every byte that is
/// none of an address's in two digits.
fn uri_list(paths: &[String]) -> String {
    let coded = |path: &String| path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    paths.iter().map(|path| format!("file://{}\r\n", coded(path))).collect()
}

extern "C" fn finished(drag: Ptr, _: Ptr) {
    // SAFETY: the one reference `gdk_drag_begin` gave, let go once.
    unsafe { g_object_unref(drag) }
}

/// Begins to drag the files at `paths`, while the button is down: whether it
/// did. The view hears nothing of the button after that.
pub fn files(view: View, paths: &[String]) -> bool {
    let Some(native) = view.native().filter(|_| !paths.is_empty()) else { return false };
    let list = uri_list(paths);
    // SAFETY: the main thread and a live window; GLib copies the bytes, the
    // drag holds the provider, and is let go of as it ends.
    unsafe {
        let surface = gtk_native_get_surface(native);
        if surface.is_null() {
            return false;
        }
        let seat = gdk_display_get_default_seat(gdk_surface_get_display(surface));
        let pointer = if seat.is_null() { seat } else { gdk_seat_get_pointer(seat) };
        if pointer.is_null() {
            return false;
        }
        let bytes = g_bytes_new(list.as_ptr(), list.len());
        let content = gdk_content_provider_new_for_bytes(c"text/uri-list".as_ptr(), bytes);
        g_bytes_unref(bytes);
        let drag = gdk_drag_begin(surface, pointer, content, COPY, 0., 0.);
        g_object_unref(content);
        if drag.is_null() {
            return false;
        }
        let image = gtk_image_new_from_icon_name(c"text-x-generic".as_ptr());
        gtk_image_set_pixel_size(image, 48);
        gtk_drag_icon_set_child(gtk_drag_icon_get_for_drag(drag), image);
        g_signal_connect_data(drag, c"dnd-finished".as_ptr(), finished as *const (), std::ptr::null_mut(), std::ptr::null(), 0);
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_are_told_as_addresses() {
        assert_eq!(super::uri_list(&["/a b/ğ%.png".into(), "/c".into()]), "file:///a%20b/%C4%9F%25.png\r\nfile:///c\r\n");
    }
}
