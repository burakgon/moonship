//! Property lists, XML or binary, read through CoreFoundation.

use crate::cf::{self, Cf};
use crate::frameworks::{CF_NUMBER_FLOAT64, CFIndex, CFRange, CFTypeRef, Os, PLIST_BINARY, PLIST_XML, UTF8, os};

/// How deep arrays and dictionaries may nest: stops a hostile file from
/// overflowing the stack.
const MAX_DEPTH: usize = 64;

/// How many values a single property list may expand to: stops a binary
/// plist that shares nodes from exploding exponentially while staying
/// shallow.
const MAX_NODES: usize = 100_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Dict(Vec<(String, Value)>),
    Array(Vec<Value>),
    String(String),
    Number(f64),
    Bool(bool),
    Data(Vec<u8>),
    Date(f64),
}

/// Parses an XML or binary property list into plain Rust values.
pub fn parse(bytes: &[u8]) -> Result<Value, String> {
    let os = os()?;
    let data = cf::data(bytes)?;
    let mut format: CFIndex = 0;
    let mut error: CFTypeRef = std::ptr::null();
    // SAFETY: `data` is a live CFData; `format` and `error` point to valid
    // stack slots. Both any returned plist and any returned CFError are owned
    // by this caller and wrapped in `Cf` at once so nothing leaks.
    let (root, error) = unsafe {
        let root = (os.cf.CFPropertyListCreateWithData)(std::ptr::null(), data.as_ptr(), 0, &mut format, &mut error);
        (Cf::take(root), Cf::take(error))
    };
    let Some(root) = root else {
        return Err(error.map_or_else(|| "not a property list".into(), |err| error_text(os, &err)));
    };
    if format != PLIST_XML && format != PLIST_BINARY {
        return Err("property list must be XML or binary".into());
    }
    let mut nodes = 0;
    // SAFETY: `root` stays alive for the whole walk, so every borrowed child
    // pointer obtained from its containers remains live.
    unsafe { convert(os, root.as_ptr(), 0, &mut nodes) }
}

/// Converts a live Core Foundation property list value, borrowed from its
/// parent, into a Rust [`Value`].
///
/// # Safety
/// `object` must be a live, non-null Core Foundation object.
unsafe fn convert(os: &Os, object: CFTypeRef, depth: usize, nodes: &mut usize) -> Result<Value, String> {
    if depth > MAX_DEPTH {
        return Err("property list is nested too deeply".into());
    }
    *nodes += 1;
    if *nodes > MAX_NODES {
        return Err("property list has too many values".into());
    }
    // SAFETY: `object` is a live CF object; all `*GetTypeID` calls have no
    // preconditions.
    let kind = unsafe { (os.cf.CFGetTypeID)(object) };
    // SAFETY: each branch checks the runtime CFTypeID before calling that
    // type's getters, and borrowed child objects remain live under `root`.
    unsafe {
        if kind == (os.cf.CFDictionaryGetTypeID)() {
            let count = (os.cf.CFDictionaryGetCount)(object);
            let len = usize::try_from(count).map_err(|_| "negative dictionary count")?;
            if len == 0 {
                return Ok(Value::Dict(Vec::new()));
            }
            let mut keys = vec![std::ptr::null(); len];
            let mut values = vec![std::ptr::null(); len];
            (os.cf.CFDictionaryGetKeysAndValues)(object, keys.as_mut_ptr(), values.as_mut_ptr());
            let string_type = (os.cf.CFStringGetTypeID)();
            let mut entries = Vec::with_capacity(len);
            for (key, value) in keys.into_iter().zip(values) {
                if key.is_null() || (os.cf.CFGetTypeID)(key) != string_type {
                    return Err("property list dictionary key is not a string".into());
                }
                if value.is_null() {
                    return Err("property list dictionary holds a null value".into());
                }
                entries.push((read_string(os, key)?, convert(os, value, depth + 1, nodes)?));
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(Value::Dict(entries))
        } else if kind == (os.cf.CFArrayGetTypeID)() {
            let count = (os.cf.CFArrayGetCount)(object);
            let len = usize::try_from(count).map_err(|_| "negative array count")?;
            let mut items = Vec::with_capacity(len);
            for i in 0..count {
                let item = (os.cf.CFArrayGetValueAtIndex)(object, i);
                if item.is_null() {
                    return Err("property list array holds a null value".into());
                }
                items.push(convert(os, item, depth + 1, nodes)?);
            }
            Ok(Value::Array(items))
        } else if kind == (os.cf.CFStringGetTypeID)() {
            Ok(Value::String(read_string(os, object)?))
        } else if kind == (os.cf.CFBooleanGetTypeID)() {
            Ok(Value::Bool((os.cf.CFBooleanGetValue)(object) != 0))
        } else if kind == (os.cf.CFNumberGetTypeID)() {
            let mut number = 0.0f64;
            if (os.cf.CFNumberGetValue)(object, CF_NUMBER_FLOAT64, (&mut number as *mut f64).cast()) == 0 {
                return Err("cannot read property list number".into());
            }
            Ok(Value::Number(number))
        } else if kind == (os.cf.CFDataGetTypeID)() {
            let length = (os.cf.CFDataGetLength)(object);
            let len = usize::try_from(length).map_err(|_| "negative data length")?;
            if len == 0 {
                return Ok(Value::Data(Vec::new()));
            }
            let ptr = (os.cf.CFDataGetBytePtr)(object);
            if ptr.is_null() {
                return Err("property list data has no bytes".into());
            }
            Ok(Value::Data(std::slice::from_raw_parts(ptr, len).to_vec()))
        } else if kind == (os.cf.CFDateGetTypeID)() {
            Ok(Value::Date((os.cf.CFDateGetAbsoluteTime)(object)))
        } else {
            Err("unsupported property list value".into())
        }
    }
}

/// Copies the UTF-8 text of a live `CFString`, preserving embedded NUL bytes
/// and rejecting unpaired UTF-16 surrogates.
///
/// # Safety
/// `string` must be a live `CFStringRef`.
unsafe fn read_string(os: &Os, string: CFTypeRef) -> Result<String, String> {
    // SAFETY: `string` is a live CFString; first call measures the UTF-8 byte
    // count without writing, second call fills a buffer of that exact length.
    unsafe {
        let len = (os.cf.CFStringGetLength)(string);
        if len <= 0 {
            return Ok(String::new());
        }
        let range = CFRange { location: 0, length: len };
        let mut needed: CFIndex = 0;
        let converted = (os.cf.CFStringGetBytes)(string, range, UTF8, 0, 0, std::ptr::null_mut(), 0, &mut needed);
        if converted != len {
            return Err("property list string is not valid UTF-8".into());
        }
        let byte_len = usize::try_from(needed).map_err(|_| "negative string length")?;
        if byte_len == 0 {
            return Ok(String::new());
        }
        let mut bytes = vec![0u8; byte_len];
        let mut written: CFIndex = 0;
        let converted = (os.cf.CFStringGetBytes)(string, range, UTF8, 0, 0, bytes.as_mut_ptr(), needed, &mut written);
        if converted != len || written != needed {
            return Err("cannot read property list string".into());
        }
        String::from_utf8(bytes).map_err(|_| "property list string is not valid UTF-8".into())
    }
}

/// Human-readable description of a `CFError`, releasing the copied string.
fn error_text(os: &Os, error: &Cf) -> String {
    // SAFETY: `error` is a live CFError; CopyDescription returns an owned
    // CFString that `Cf::take` releases when dropped.
    let description = unsafe { Cf::take((os.cf.CFErrorCopyDescription)(error.as_ptr())) };
    description
        .and_then(|text| unsafe { read_string(os, text.as_ptr()) }.ok())
        .unwrap_or_else(|| "not a property list".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal binary property list (`bplist00`) from raw encoded
    /// objects, with object 0 as the root. Used to craft valid, malformed
    /// and hostile binary plists without depending on external files.
    fn bplist(objects: &[&[u8]]) -> Vec<u8> {
        let mut out = b"bplist00".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for object in objects {
            offsets.push(out.len());
            out.extend_from_slice(object);
        }
        let offset_size: u8 = if out.len() < 256 { 1 } else { 2 };
        let table = out.len() as u64;
        for offset in offsets {
            if offset_size == 1 {
                out.push(offset as u8);
            } else {
                out.extend_from_slice(&(offset as u16).to_be_bytes());
            }
        }
        out.extend_from_slice(&[0u8; 6]);
        out.push(offset_size);
        out.push(1);
        out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
        out.extend_from_slice(&0u64.to_be_bytes());
        out.extend_from_slice(&table.to_be_bytes());
        out
    }

    #[test]
    fn xml_plist_with_every_value_type_parses() {
        let xml = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
            "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\">\n",
            "<dict>\n",
            "  <key>array</key>\n",
            "  <array><integer>1</integer><string>two</string><array/></array>\n",
            "  <key>data</key>\n",
            "  <data>AAEC/w==</data>\n",
            "  <key>date</key>\n",
            "  <date>2001-01-01T00:01:00Z</date>\n",
            "  <key>empty</key>\n",
            "  <dict/>\n",
            "  <key>empty_data</key>\n",
            "  <data></data>\n",
            "  <key>empty_string</key>\n",
            "  <string></string>\n",
            "  <key>false</key>\n",
            "  <false/>\n",
            "  <key>int</key>\n",
            "  <integer>-42</integer>\n",
            "  <key>real</key>\n",
            "  <real>0.625</real>\n",
            "  <key>text</key>\n",
            "  <string>merhaba dünya 🚀</string>\n",
            "  <key>true</key>\n",
            "  <true/>\n",
            "</dict>\n",
            "</plist>\n",
        );
        let value = parse(xml.as_bytes()).unwrap();
        assert_eq!(
            value,
            Value::Dict(vec![
                ("array".into(), Value::Array(vec![Value::Number(1.0), Value::String("two".into()), Value::Array(vec![])])),
                ("data".into(), Value::Data(vec![0, 1, 2, 255])),
                ("date".into(), Value::Date(60.0)),
                ("empty".into(), Value::Dict(vec![])),
                ("empty_data".into(), Value::Data(vec![])),
                ("empty_string".into(), Value::String(String::new())),
                ("false".into(), Value::Bool(false)),
                ("int".into(), Value::Number(-42.0)),
                ("real".into(), Value::Number(0.625)),
                ("text".into(), Value::String("merhaba dünya 🚀".into())),
                ("true".into(), Value::Bool(true)),
            ])
        );
    }

    #[test]
    fn binary_plist_with_every_value_type_parses() {
        // Object table:
        // 0: dict { 1->8, 2->9, 3->10, 4->11, 5->12, 6->13, 7->14 }
        // 1..7: keys "arr", "bin", "date", "flag", "num", "real", "str"
        // 8: array [15], 9: data [0xde, 0xad], 10: date 60.0,
        // 11: true, 12: int 7, 13: f64 0.5, 14: utf16 "a\0ü", 15: false
        let mut date_obj = vec![0x33u8];
        date_obj.extend_from_slice(&60.0f64.to_be_bytes());
        let mut real_obj = vec![0x23u8];
        real_obj.extend_from_slice(&0.5f64.to_be_bytes());
        // UTF-16BE for "a\0ü" (3 code units: 0x0061, 0x0000, 0x00fc)
        let utf16_obj = [0x63u8, 0x00, 0x61, 0x00, 0x00, 0x00, 0xfc];
        let bytes = bplist(&[
            &[0xd7, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
            b"\x53arr",
            b"\x53bin",
            b"\x54date",
            b"\x54flag",
            b"\x53num",
            b"\x54real",
            b"\x53str",
            &[0xa1, 15],
            &[0x42, 0xde, 0xad],
            &date_obj,
            &[0x09],
            &[0x10, 7],
            &real_obj,
            &utf16_obj,
            &[0x08],
        ]);
        let value = parse(&bytes).unwrap();
        assert_eq!(
            value,
            Value::Dict(vec![
                ("arr".into(), Value::Array(vec![Value::Bool(false)])),
                ("bin".into(), Value::Data(vec![0xde, 0xad])),
                ("date".into(), Value::Date(60.0)),
                ("flag".into(), Value::Bool(true)),
                ("num".into(), Value::Number(7.0)),
                ("real".into(), Value::Number(0.5)),
                ("str".into(), Value::String("a\0ü".into())),
            ])
        );
    }

    #[test]
    fn long_strings_are_not_truncated() {
        let long = "ş".repeat(2000);
        let xml = format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><string>{long}</string></plist>");
        assert_eq!(parse(xml.as_bytes()).unwrap(), Value::String(long));
    }

    #[test]
    fn malformed_truncated_and_non_plist_bytes_fail() {
        assert!(parse(b"").is_err());
        assert!(parse(b"not a plist").is_err());
        // OpenStep ASCII plists are not XML or binary.
        assert!(parse(b"hello").is_err());
        assert!(parse(b"{ a = 1; }").is_err());
        // Truncated XML plist.
        assert!(parse(b"<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>a</key>").is_err());
        assert!(parse(b"<plist version=\"1.0\"></plist>").is_err());
        // Truncated binary plist: header only, and a valid binary plist cut short.
        assert!(parse(b"bplist00").is_err());
        let valid = bplist(&[&[0x09]]);
        for cut in [0, 8, valid.len() / 2, valid.len() - 1] {
            assert!(parse(&valid[..cut]).is_err(), "cut at {cut} should fail");
        }
    }

    #[test]
    fn nesting_at_the_limit_parses_and_one_deeper_fails() {
        let nested = |depth| {
            format!(
                "<?xml version=\"1.0\"?><plist version=\"1.0\">{}<integer>1</integer>{}</plist>",
                "<array>".repeat(depth),
                "</array>".repeat(depth),
            )
        };
        assert!(parse(nested(MAX_DEPTH).as_bytes()).is_ok());
        assert!(parse(nested(MAX_DEPTH + 1).as_bytes()).unwrap_err().contains("deeply"));
    }

    #[test]
    fn hostile_plists_fail_without_overflow_or_hanging() {
        // Deeply nested XML dicts beyond the recursion bound.
        let deep_dict = format!(
            "<?xml version=\"1.0\"?><plist version=\"1.0\">{}<true/>{}</plist>",
            "<dict><key>k</key>".repeat(100),
            "</dict>".repeat(100),
        );
        assert!(parse(deep_dict.as_bytes()).unwrap_err().contains("deeply"));

        // Cyclic binary plist: array[0] refers to itself.
        let cycle = bplist(&[&[0xa1, 0]]);
        assert!(parse(&cycle).is_err());

        // Binary plist with a non-string dictionary key: { 7: "v" }.
        let int_key = bplist(&[&[0xd1, 1, 2], &[0x10, 7], b"\x51v"]);
        assert!(parse(&int_key).is_err());

        // Binary plist containing CFNull (0x00) or CFKeyedArchiverUID (0x80 0x01),
        // which CoreFoundation decodes but are not Value variants.
        let with_null = bplist(&[&[0xa1, 1], &[0x00]]);
        assert!(parse(&with_null).unwrap_err().contains("unsupported"));
        let with_uid = bplist(&[&[0xa1, 1], &[0x80, 0x01]]);
        assert!(parse(&with_uid).unwrap_err().contains("unsupported"));

        // Exponential DAG binary plist: 40 levels of [next, next] = 2^40 leaves.
        let mut dag_objects: Vec<Vec<u8>> = Vec::new();
        for i in 0..40u8 {
            dag_objects.push(vec![0xa2, i + 1, i + 1]);
        }
        dag_objects.push(vec![0x09]);
        let slices: Vec<&[u8]> = dag_objects.iter().map(Vec::as_slice).collect();
        let dag = bplist(&slices);
        assert!(parse(&dag).unwrap_err().contains("too many"));
    }
}
