//! Pictures of a kind that no model is shown as it is: HEIC, HEIF, TIFF, AVIF
//! and BMP (0.48). macOS reads them all: there a JPEG is made of one as it is
//! put with words to an agent, beside the window and one at a time, upright
//! and no larger than a model looks at. What no JPEG can be made of goes as
//! any other file, by its path.

use desktop::window::Waker;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

const KINDS: [&str; 6] = ["heic", "heif", "tif", "tiff", "avif", "bmp"];
/// How long one may take, before it goes as a file.
const TAKES: Duration = Duration::from_secs(60);

/// Whether a JPEG is made here of a file of this name. A test has one made
/// wherever it runs.
pub fn needed(name: &str) -> bool {
    cfg!(any(target_os = "macos", test)) && name.rsplit_once('.').is_some_and(|(_, kind)| KINDS.iter().any(|one| kind.eq_ignore_ascii_case(one)))
}

/// A JPEG that is being made: where it is once it is there, or why it is not.
#[derive(Debug, Clone)]
pub struct Making {
    told: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    until: Instant,
}

impl Making {
    /// Begins the one of the picture at `path`; `waker` wakes the window
    /// once it is there.
    pub fn of(path: &Path, waker: Option<&Waker>) -> Making {
        let making = Making { told: Arc::default(), until: Instant::now() + TAKES };
        let (told, path, wakes) = (Arc::clone(&making.told), path.to_owned(), waker.cloned());
        let begun = std::thread::Builder::new().name("jpeg".into()).spawn(move || {
            let made = made(&path);
            *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(made);
            if let Some(waker) = wakes {
                waker.wake();
            }
        });
        if let Err(why) = begun {
            *making.told.lock().unwrap_or_else(PoisonError::into_inner) = Some(Err(why.to_string()));
        }
        if let Some(waker) = waker {
            waker.wake_after(TAKES + Duration::from_millis(5));
        }
        making
    }

    /// What came of it; none while it is being made.
    pub fn came(&self) -> Option<Result<PathBuf, String>> {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner).clone();
        told.or_else(|| (Instant::now() >= self.until).then(|| Err("it takes too long".to_owned())))
    }
}

/// Makes the JPEG of the picture at `path`, and says where it is: the one
/// made before, where the picture is as it was then.
fn made(path: &Path) -> Result<PathBuf, String> {
    type Of = (PathBuf, u64, Option<SystemTime>);
    // Held as long as it takes: one at a time.
    static MADE: Mutex<Vec<(Of, PathBuf)>> = Mutex::new(Vec::new());
    let mut all = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    let meta = std::fs::metadata(path).map_err(|why| why.to_string())?;
    let of = (path.to_owned(), meta.len(), meta.modified().ok());
    if let Some((_, to)) = all.iter().find(|(was, to)| *was == of && to.is_file()) {
        return Ok(to.clone());
    }
    let to = place(path).ok_or("there is no folder for it")?;
    jpeg(path, &to).inspect_err(|_| drop(std::fs::remove_file(&to)))?;
    all.retain(|(was, _)| was.0 != of.0);
    all.push((of, to.clone()));
    Ok(to)
}

/// Where the JPEG of the picture at `path` is written, under its name; a
/// test has it beside the picture.
fn place(path: &Path) -> Option<PathBuf> {
    let name: String = path.file_stem()?.to_string_lossy().chars().take(60).collect();
    if cfg!(test) { Some(path.with_file_name(format!("{name} made.jpg"))) } else { desktop::window::picture_file(&name, "jpg") }
}

/// As a model looks at one: its longest edge at most 2,576 pixels. None is
/// read that has more than 64 million.
#[cfg(target_os = "macos")]
fn jpeg(path: &Path, to: &Path) -> Result<(), String> {
    desktop::png::jpeg(path, to, 2576, 0.85, 64 << 20)
}

/// Nothing here reads them all. A test takes the file as it is for one.
#[cfg(not(target_os = "macos"))]
fn jpeg(path: &Path, to: &Path) -> Result<(), String> {
    if cfg!(test) { std::fs::copy(path, to).map(drop).map_err(|why| why.to_string()) } else { Err("only macOS reads it".into()) }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A bitmap of two pixels, one over the other, the upper one red.
    pub fn bitmap() -> Vec<u8> {
        let head = b"BM\x3e\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x02\0\0\0\x01\0\x18\0\0\0\0\0\x08\0\0\0";
        [&head[..], &[0; 16], b"\xff\0\0\0\0\0\xff\0"].concat()
    }

    /// A folder of the test's own.
    pub fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ms-as-jpeg-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_jpeg_is_made_of_what_no_model_is_shown() {
        assert!(["a.heic", "b.HEIF", "c.tif", "d.tiff", "e.avif", "f.x.BMP"].into_iter().all(needed));
        assert!(!["a.png", "b.jpeg", "c.gif", "d.webp", "heic", "e.svg", "f.pdf"].into_iter().any(needed));
    }

    /// What macOS makes of a picture says of itself that it is a JPEG as
    /// large, and is made once.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_makes_a_jpeg_of_a_bitmap_and_none_of_what_is_no_picture() {
        let folder = folder("macos");
        let (picture, words) = (folder.join("two.bmp"), folder.join("words.heic"));
        std::fs::write(&picture, bitmap()).unwrap();
        std::fs::write(&words, "no picture").unwrap();
        let jpeg = made(&picture).unwrap();
        let facts = crate::chat::pictures::of_file(&jpeg).unwrap();
        assert_eq!((facts.kind, facts.width, facts.height), ("image/jpeg", 1, 2));
        assert_eq!(made(&picture).unwrap(), jpeg);
        assert!(made(&words).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
