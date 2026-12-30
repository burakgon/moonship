//! What another program keeps in the desktop's key ring under a name of its
//! own, by the library those of the desktop use for it (libsecret), where it
//! is there. The key ring asks the person first where it is locked.
use super::*;

library! {
    c"libglib-2.0.so.0",
    g_hash_table_new_full(hash: Ptr, equal: Ptr, key: Ptr, value: Ptr) -> Ptr;
    g_hash_table_insert(table: Ptr, key: Ptr, value: Ptr) -> i32;
    g_hash_table_unref(table: Ptr);
    g_error_free(error: Ptr);
}

/// `SecretSchema` as version 0.18 on has it: a name, flags, 32 attributes and
/// what is kept for later.
#[repr(C)]
struct Schema {
    name: *const c_char,
    flags: i32,
    attributes: [(*const c_char, i32); 32],
    reserved: i32,
    more: [Ptr; 7],
}

type Lookup = unsafe extern "C" fn(*const Schema, Ptr, Ptr, *mut Ptr) -> *mut c_char;
type Free = unsafe extern "C" fn(*mut c_char);

/// The secret whose attribute `application` is this: it may wait for the
/// person, so it is asked off the window's thread.
pub fn of(application: &str) -> Option<Vec<u8>> {
    let (lib, glib) = (handle(c"libsecret-1.so.0"), handle(c"libglib-2.0.so.0"));
    if lib == 0 || glib == 0 {
        return None;
    }
    // Whatever the item's own schema is called: only the attribute counts.
    const ANY_NAME: i32 = 1 << 1;
    let mut attributes = [(ptr::null(), 0); 32];
    attributes[0] = (c"application".as_ptr(), 0);
    let schema = Schema { name: c"com.bgnresearch.moonship.lookup".as_ptr(), flags: ANY_NAME, attributes, reserved: 0, more: [ptr::null_mut(); 7] };
    let application = name(application);
    // SAFETY: the functions have the ABI of libsecret 0.18 and GLib. Both words
    // outlive the table, which frees neither, and the answer is copied before
    // the library, which wipes it, has it back.
    unsafe {
        let lookup = dlsym(lib as Ptr, c"secret_password_lookupv_sync".as_ptr());
        let free = dlsym(lib as Ptr, c"secret_password_free".as_ptr());
        let (hash, equal) = (dlsym(glib as Ptr, c"g_str_hash".as_ptr()), dlsym(glib as Ptr, c"g_str_equal".as_ptr()));
        if [lookup, free, hash, equal].iter().any(|function| function.is_null()) {
            return None;
        }
        let table = g_hash_table_new_full(hash, equal, ptr::null_mut(), ptr::null_mut());
        g_hash_table_insert(table, c"application".as_ptr() as Ptr, application.as_ptr() as Ptr);
        let mut error = ptr::null_mut();
        let found = std::mem::transmute::<Ptr, Lookup>(lookup)(&schema, table, ptr::null_mut(), &mut error);
        g_hash_table_unref(table);
        if !error.is_null() {
            g_error_free(error);
        }
        if found.is_null() {
            return None;
        }
        let secret = CStr::from_ptr(found).to_bytes().to_vec();
        std::mem::transmute::<Ptr, Free>(free)(found);
        Some(secret).filter(|secret| !secret.is_empty())
    }
}
