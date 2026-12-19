//! The values of a profile's variables that the person locked: kept apart
//! from the profiles file, which agents read and write too. On a Mac they
//! are items of the person's login keychain, one for each, under the
//! service `Moonship profile variable` and the account `<profile> <NAME>`,
//! as Keychain Access shows them. On Linux, and wherever Moonship does not
//! run as the account itself (a test, a lab with a home of its own), they
//! are lines of a file beside the profiles that only its owner may read.
//!
//! Only the Core of the profile's computer reads them, and only to start
//! that profile's agent or to read what its plan has left for a person: no
//! answer to a window, a phone or a program carries one.

use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::sync::mpsc;
#[cfg(target_os = "macos")]
use std::time::Duration;

/// The service the keychain's items are kept under.
#[cfg(target_os = "macos")]
pub const SERVICE: &str = "Moonship profile variable";

/// How long a look at the keychain is waited for: where macOS asks the
/// person first, nobody who asked waits for their answer.
#[cfg(target_os = "macos")]
const WAIT: Duration = Duration::from_secs(2);

/// What a person reads where the keychain did not answer in time.
#[cfg(target_os = "macos")]
pub const SLOW: &str = "The Keychain did not answer in time. If macOS asks whether Moonship may use it, choose Always Allow, then try again.";

/// Where the values are kept, as a person reads it beside a locked one.
pub fn kept_in() -> &'static str {
    if keychain() { "In the Keychain" } else { "In a private file" }
}

/// Whether this computer keeps them in the keychain: a Mac, as the account
/// itself, with the settings of its own. Anything else, a test or a lab
/// that sets a home or settings of its own, keeps them in the file, so
/// that none reaches the person's keychain.
fn keychain() -> bool {
    if cfg!(test) || !cfg!(target_os = "macos") || std::env::var_os("MOONSHIP_SETTINGS").is_some() {
        return false;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    home.is_some() && home == crate::sys::account_home()
}

/// The file they are kept in where it is no keychain.
#[cfg_attr(test, allow(dead_code))]
fn file() -> Option<PathBuf> {
    Some(crate::profiles::path()?.with_file_name("profile-secrets"))
}

/// The account of a variable's item: its profile and its name.
#[cfg(target_os = "macos")]
fn account(id: &str, name: &str) -> String {
    format!("{id} {name}")
}

/// What `look` gives, on a thread of its own, waited for no longer than
/// `WAIT`.
#[cfg(target_os = "macos")]
fn apart<T: Send + 'static>(look: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tell, told) = mpsc::channel();
    std::thread::Builder::new().name("profile-secret".into()).spawn(move || drop(tell.send(look()))).map_err(|_| "The Keychain could not be asked.".to_owned())?;
    told.recv_timeout(WAIT).map_err(|_| SLOW.to_owned())?
}

/// What the keychain answered, in words.
#[cfg(target_os = "macos")]
fn status(status: i32) -> String {
    match status {
        -128 => "The Keychain was not allowed to give it: choose Always Allow when macOS asks.".into(),
        -25308 => "The Keychain is locked: unlock it, then try again.".into(),
        status => format!("The Keychain refused it ({status})."),
    }
}

/// The value of the variable `name` of the profile `id`, where it is kept.
pub fn get(id: &str, name: &str) -> Result<Option<String>, String> {
    if keychain() {
        #[cfg(target_os = "macos")]
        {
            let account = account(id, name);
            return apart(move || match crate::sys::keychain_password(SERVICE, &account) {
                Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
                Err(-25300) => Ok(None),
                Err(code) => Err(status(code)),
            });
        }
    }
    Ok(read().into_iter().find(|(of, known, _)| of == id && known == name).map(|(_, _, value)| value))
}

/// The values of the variables `names` of the profile `id`, where they are
/// kept, read in one look at the keychain bounded as each one is: a
/// prompt that stands open costs the asker `WAIT` once, not once a name.
pub fn get_all(id: &str, names: &[String]) -> Result<Vec<(String, String)>, String> {
    if keychain() {
        #[cfg(target_os = "macos")]
        {
            let (id, names) = (id.to_owned(), names.to_vec());
            return apart(move || {
                let mut values = Vec::new();
                for name in names {
                    match crate::sys::keychain_password(SERVICE, &account(&id, &name)) {
                        Ok(bytes) => values.push((name, String::from_utf8_lossy(&bytes).into_owned())),
                        Err(-25300) => {}
                        Err(code) => return Err(status(code)),
                    }
                }
                Ok(values)
            });
        }
    }
    let kept = read();
    Ok(names.iter().filter_map(|name| kept.iter().find(|(of, known, _)| of == id && known == name).map(|(_, _, value)| (name.clone(), value.clone()))).collect())
}

/// Keeps `value` as the variable `name` of the profile `id`.
pub fn put(id: &str, name: &str, value: &str) -> Result<(), String> {
    if keychain() {
        #[cfg(target_os = "macos")]
        {
            let (account, value) = (account(id, name), value.to_owned());
            return apart(move || crate::sys::keychain_put(SERVICE, &account, value.as_bytes()).map_err(status));
        }
    }
    let mut kept = read();
    kept.retain(|(of, known, _)| !(of == id && known == name));
    kept.push((id.to_owned(), name.to_owned(), value.to_owned()));
    write(&kept)
}

/// Takes the variable `name` of the profile `id` away; one not kept is no
/// failure.
pub fn remove(id: &str, name: &str) -> Result<(), String> {
    if keychain() {
        #[cfg(target_os = "macos")]
        {
            let account = account(id, name);
            return apart(move || crate::sys::keychain_delete(SERVICE, &account).map_err(status));
        }
    }
    let mut kept = read();
    let before = kept.len();
    kept.retain(|(of, known, _)| !(of == id && known == name));
    if kept.len() == before { Ok(()) } else { write(&kept) }
}

/// Every value the file keeps: its profile, its name and its value.
fn read() -> Vec<(String, String, String)> {
    #[cfg(test)]
    {
        tests::KEPT.with(|kept| kept.borrow().clone())
    }
    #[cfg(not(test))]
    {
        // A test's stand-in for a keychain that is slow to answer: the
        // file store only, which no person's keychain is.
        if let Some(wait) = std::env::var("MOONSHIP_TEST_SECRETS_WAIT_MS").ok().and_then(|ms| ms.trim().parse::<u64>().ok()) {
            std::thread::sleep(std::time::Duration::from_millis(wait.min(10_000)));
        }
        let text = file().and_then(|file| std::fs::read(file).ok()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        parse(&text)
    }
}

/// The file's lines: `<profile> <NAME> <value>`, the value with `\`, a line's
/// end and a carriage return written as `\\`, `\n` and `\r`.
fn parse(text: &str) -> Vec<(String, String, String)> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.splitn(3, ' ');
            let (id, name) = (words.next()?, words.next()?);
            (!id.is_empty() && !name.is_empty()).then(|| (id.to_owned(), name.to_owned(), unescaped(words.next().unwrap_or_default())))
        })
        .collect()
}

fn escaped(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            (c, false) => out.push(c),
        }
    }
    out
}

fn text_of(kept: &[(String, String, String)]) -> String {
    let lines: String = kept.iter().map(|(id, name, value)| format!("{id} {name} {}\n", escaped(value))).collect();
    format!("# The values of profiles' variables kept apart from the profiles file. Only you may read this file.\n{lines}")
}

/// Writes the file for its owner alone; one that keeps nothing goes.
fn write(kept: &[(String, String, String)]) -> Result<(), String> {
    #[cfg(test)]
    {
        tests::KEPT.with(|known| *known.borrow_mut() = kept.to_vec());
        let _ = text_of(kept);
        Ok(())
    }
    #[cfg(not(test))]
    {
        let file = file().ok_or("There is no home folder to keep the values in.")?;
        if kept.is_empty() {
            return if file.exists() { crate::hooks::write(&file, None, true) } else { Ok(()) };
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        crate::hooks::write(&file, Some(text_of(kept)), true)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// What a test's file keeps: no test reads or writes a person's.
        pub(crate) static KEPT: RefCell<Vec<(String, String, String)>> = const { RefCell::new(Vec::new()) };
    }

    #[test]
    fn a_value_with_any_character_comes_back_as_it_went_and_one_taken_away_is_gone() {
        KEPT.with(|kept| kept.borrow_mut().clear());
        let odd = "sk-a b\\c\nd\re \\n";
        put("claude@work", "ANTHROPIC_API_KEY", odd).unwrap();
        put("claude@work", "OTHER", "1").unwrap();
        put("claude@work", "OTHER", "2").unwrap();
        assert_eq!(get("claude@work", "ANTHROPIC_API_KEY").unwrap().as_deref(), Some(odd));
        assert_eq!(get("claude@work", "OTHER").unwrap().as_deref(), Some("2"));
        assert_eq!(get("claude@home", "OTHER").unwrap(), None);
        // Through the file's own words too.
        assert_eq!(parse(&text_of(&read())), read());
        remove("claude@work", "OTHER").unwrap();
        remove("claude@work", "OTHER").unwrap();
        assert_eq!(get("claude@work", "OTHER").unwrap(), None);
        assert!(!keychain());
    }
}
