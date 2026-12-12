//! Themes read the dictionary, text and numeric subset of XML and binary
//! property lists. Other values cannot serve as color components.
use super::*;

library!(c"libplist-2.0.so.4",
    plist_from_memory(data: *const u8, size: u32, root: *mut Ptr, format: *mut i32) -> i32;
    plist_get_node_type(node: Ptr) -> i32;
    plist_dict_new_iter(node: Ptr, iter: *mut Ptr);
    plist_dict_next_item(node: Ptr, iter: Ptr, name: *mut *mut c_char, value: *mut Ptr);
    plist_get_string_ptr(node: Ptr, len: *mut u64) -> *const c_char;
    plist_get_int_val(node: Ptr, number: *mut i64);
    plist_get_real_val(node: Ptr, number: *mut f64);
    plist_free(node: Ptr);
    plist_mem_free(p: Ptr);
);

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Dict(Vec<(String, Value)>),
    String(String),
    Number(f64),
    Other,
}

pub fn parse(bytes: &[u8]) -> Result<Value, String> {
    if !(bytes.starts_with(b"bplist") || bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'<')) {
        return Err("expected an XML or binary property list".into());
    }
    if handle(c"libplist-2.0.so.4") == 0 {
        return Err("install libplist 2.4 or later to import iTerm themes".into());
    }
    let mut root = ptr::null_mut();
    let size = bytes.len().try_into().map_err(|_| "theme too large")?;
    // SAFETY: libplist borrows the input during parsing. Every child is
    // borrowed from the owned root, released after conversion.
    unsafe {
        let mut format = 0;
        if plist_from_memory(bytes.as_ptr(), size, &mut root, &mut format) != 0 || root.is_null() {
            return Err("invalid property list".into());
        }
        let result = value(root, 0, &mut 100_000);
        plist_free(root);
        result
    }
}

unsafe fn value(node: Ptr, depth: usize, left: &mut usize) -> Result<Value, String> {
    if depth > 64 || *left == 0 {
        return Err("theme too complex".into());
    }
    *left -= 1;
    // SAFETY: node belongs to the live root. Only call an accessor
    // matching its kind, releasing allocated iterators even on error.
    unsafe {
        Ok(match plist_get_node_type(node) {
            1 => {
                let mut n = 0;
                plist_get_int_val(node, &mut n);
                Value::Number(n as f64)
            }
            2 => {
                let mut n = 0.;
                plist_get_real_val(node, &mut n);
                Value::Number(n)
            }
            3 => Value::String(text(plist_get_string_ptr(node, ptr::null_mut()))),
            5 => {
                let mut entries = Vec::new();
                let mut iter = ptr::null_mut();
                plist_dict_new_iter(node, &mut iter);
                let result = loop {
                    let (mut key, mut item) = (ptr::null_mut(), ptr::null_mut());
                    plist_dict_next_item(node, iter, &mut key, &mut item);
                    if item.is_null() {
                        break Ok(Value::Dict(entries));
                    }
                    let k = text(key);
                    plist_mem_free(key.cast());
                    match value(item, depth + 1, left) {
                        Ok(v) => entries.push((k, v)),
                        Err(e) => break Err(e),
                    }
                };
                plist_mem_free(iter);
                result?
            }
            _ => Value::Other,
        })
    }
}
