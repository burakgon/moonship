//! The pictures that lie in words copied as rich text with what is attached
//! to them (RTFD), as Notes, Mail and TextEdit copy them.

use crate::objc::{self, Id, Retained, methods};
use crate::{cf, os};

methods! {
    fn init_with_serialized(data: Id) -> Id = Instance c"NSFileWrapper" c"initWithSerializedRepresentation:";
    fn file_wrappers() -> Id = Instance c"NSFileWrapper" c"fileWrappers";
    fn is_regular_file() -> bool = Instance c"NSFileWrapper" c"isRegularFile";
    fn is_directory() -> bool = Instance c"NSFileWrapper" c"isDirectory";
    fn regular_file_contents() -> Id = Instance c"NSFileWrapper" c"regularFileContents";
    fn all_keys() -> Id = Instance c"NSDictionary" c"allKeys";
    fn object_for_key(key: Id) -> Id = Instance c"NSDictionary" c"objectForKey:";
    fn array_count() -> usize = Instance c"NSArray" c"count";
    fn array_object_at(index: usize) -> Id = Instance c"NSArray" c"objectAtIndex:";
}

/// What a file of pictures is called at its end.
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "tiff", "tif", "heic"];

fn ending(name: &str) -> String {
    name.rsplit_once('.').map(|(_, end)| end.to_ascii_lowercase()).unwrap_or_default()
}

/// The bytes of a data object, which lives while this runs.
fn bytes_of(data: Id) -> Option<Vec<u8>> {
    let os = os().ok()?;
    if data.is_null() {
        return None;
    }
    // SAFETY: a live CFData, copied at once.
    unsafe {
        let (bytes, length) = ((os.cf.CFDataGetBytePtr)(data.cast()), (os.cf.CFDataGetLength)(data.cast()));
        (!bytes.is_null() && length > 0).then(|| std::slice::from_raw_parts(bytes, length as usize).to_vec())
    }
}

/// The files that are in `rtfd`, by their names.
fn files(rtfd: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    os().ok()?;
    let class = objc::class(c"NSFileWrapper")?;
    let data = cf::data(rtfd).ok()?;
    objc::autoreleasepool(|| {
        // SAFETY: a fresh NSFileWrapper given data, nil where it is none; only
        // one of a folder is asked for what is in it, and its dictionary, that
        // one's keys and values live while it does.
        unsafe {
            let folder = Retained::take(init_with_serialized(cf::alloc(class), data.as_id()))?;
            if !is_directory(folder.id()) {
                return None;
            }
            let within = file_wrappers(folder.id());
            let names = if within.is_null() { return None } else { all_keys(within) };
            let mut files = Vec::new();
            for at in 0..array_count(names) {
                let name = array_object_at(names, at);
                let file = object_for_key(within, name);
                if !file.is_null() && is_regular_file(file) && let Some(bytes) = bytes_of(regular_file_contents(file)) {
                    files.push((cf::text(name), bytes));
                }
            }
            Some(files)
        }
    })
}

/// The pictures in `rtfd` in the order its words have them, each with what
/// its name ends in.
pub fn pictures(rtfd: &[u8]) -> Vec<(String, Vec<u8>)> {
    let Some(files) = files(rtfd) else { return Vec::new() };
    let words = files.iter().find(|(name, _)| ending(name) == "rtf").map(|(_, words)| String::from_utf8_lossy(words).into_owned()).unwrap_or_default();
    let mut pictures: Vec<(usize, String, Vec<u8>)> = files.into_iter().filter(|(name, _)| PICTURES.contains(&ending(name).as_str())).map(|(name, bytes)| (words.find(&name).unwrap_or(usize::MAX), name, bytes)).collect();
    pictures.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    pictures.into_iter().map(|(_, name, bytes)| (ending(&name), bytes)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    methods! {
        fn init_folder(files: Id) -> Id = Instance c"NSFileWrapper" c"initDirectoryWithFileWrappers:";
        fn add_file(data: Id, name: Id) -> Id = Instance c"NSFileWrapper" c"addRegularFileWithContents:preferredFilename:";
        fn serialized() -> Id = Instance c"NSFileWrapper" c"serializedRepresentation";
        fn empty_dictionary() -> Id = Class c"NSDictionary" c"dictionary";
    }

    #[test]
    fn the_pictures_of_words_come_in_their_order() {
        os().unwrap();
        assert_eq!(SIGNATURES.len(), 4);
        let made = objc::autoreleasepool(|| {
            // SAFETY: a folder of files made here, and its bytes copied while
            // the pool is open.
            unsafe {
                let class = objc::class(c"NSFileWrapper").unwrap();
                let empty = empty_dictionary(objc::class(c"NSDictionary").unwrap());
                let folder = Retained::take(init_folder(cf::alloc(class), empty)).unwrap();
                for (name, bytes) in [("a.png", &b"second"[..]), ("b.jpeg", b"first"), ("notes.txt", b"x"), ("TXT.rtf", b"{\\rtf1 One {{\\NeXTGraphic b.jpeg \\width1}} two {{\\NeXTGraphic a.png}}}")] {
                    let (data, name) = (cf::data(bytes).unwrap(), cf::string(name).unwrap());
                    add_file(folder.id(), data.as_id(), name.as_id());
                }
                bytes_of(serialized(folder.id())).unwrap()
            }
        });
        assert_eq!(pictures(&made), [("jpeg".to_owned(), b"first".to_vec()), ("png".to_owned(), b"second".to_vec())]);
        assert!(pictures(b"no such thing").is_empty());
    }
}
