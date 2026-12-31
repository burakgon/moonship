//! The word that an emulator of Android Studio's wants. It takes none but
//! those signed with a key that lies in a folder of its own, which only this
//! login can write into: whoever can lay one there may use it. The signing is
//! left to the system's `openssl`; no part of that is Moonship's own.
use super::super::tool;
use crate::chat::js::{J, now_ms};
use crate::network::me::hex;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const QUICK: Duration = Duration::from_secs(5);
/// How long one word is good for, in seconds.
const GOOD: u64 = 3600;

pub struct Signer {
    /// Under which name the emulator knows the key.
    name: String,
    key: PathBuf,
    laid: PathBuf,
}

impl Drop for Signer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.key);
        let _ = std::fs::remove_file(&self.laid);
    }
}

fn openssl(words: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let ran = tool::run(Command::new("openssl").args(words), Some(input), QUICK)?;
    if ran.fine { Ok(ran.out) } else { Err("This computer’s openssl cannot sign for the emulator.".into()) }
}

fn letters(bytes: &[u8]) -> String {
    crate::hearing::base64(bytes).trim_end_matches('=').replace('+', "-").replace('/', "_")
}

impl Signer {
    /// Lays a new key into the emulator's folder and waits until it has taken
    /// it up. The private half goes into `own`, a folder of this login's.
    pub fn new(folder: &Path, own: &Path) -> Result<Self, String> {
        let mut random = [0; 12];
        crate::sys::random(&mut random).map_err(|why| why.to_string())?;
        let name = format!("moonship-{}", hex(&random));
        let key = openssl(&["ecparam", "-name", "prime256v1", "-genkey", "-noout"], b"")?;
        let public = openssl(&["ec", "-pubout", "-outform", "DER"], &key)?;
        // It ends with the two halves of the point.
        let (x, y) = public.last_chunk::<64>().ok_or("openssl made no key.")?.split_at(32);
        let told = J::obj().with("kty", "EC").with("crv", "P-256").with("x", letters(x)).with("y", letters(y)).with("alg", "ES256").with("use", "sig").with("key_ops", vec![J::from("verify")]).with("kid", name.as_str());
        let signer = Self { key: own.join(format!("{name}.pem")), laid: folder.join(format!("{name}.jwk")), name };
        tool::private(&signer.key, &key).map_err(|why| why.to_string())?;
        std::fs::write(&signer.laid, J::obj().with("keys", vec![told]).text()).map_err(|why| why.to_string())?;
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if crate::sys::small_text(&folder.join("active.jwk"), 1 << 20).is_some_and(|active| active.contains(&signer.name)) {
                return Ok(signer);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("The emulator does not take a key.".into())
    }

    /// A word that is good for an hour from now.
    pub fn word(&self) -> Result<String, String> {
        let now = (now_ms() / 1000.) as u64;
        let head = J::obj().with("alg", "ES256").with("typ", "JWT").with("kid", self.name.as_str());
        let says = J::obj().with("iss", "android-studio").with("iat", now).with("exp", now + GOOD);
        let words = format!("{}.{}", letters(head.text().as_bytes()), letters(says.text().as_bytes()));
        let signed = openssl(&["dgst", "-sha256", "-sign", &self.key.to_string_lossy()], words.as_bytes())?;
        let plain = halves(&signed).ok_or("openssl signed in a way that is not known.")?;
        Ok(format!("{words}.{}", letters(&plain)))
    }
}

/// The two numbers of a signature, each in 32 bytes, from how openssl packs
/// them: without the noughts before them, and with one where it would else
/// be taken for less than nothing.
fn halves(signed: &[u8]) -> Option<Vec<u8>> {
    let rest = signed.strip_prefix(&[0x30])?;
    let mut rest = &rest[1..];
    let mut out = Vec::new();
    for _ in 0..2 {
        let (head, more) = rest.split_at_checked(2)?;
        let (number, more) = more.split_at_checked(head[1].into())?;
        let number = &number[number.iter().take_while(|&&byte| byte == 0).count()..];
        if head[0] != 2 || number.len() > 32 {
            return None;
        }
        out.extend(std::iter::repeat_n(0, 32 - number.len()));
        out.extend(number);
        rest = more;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_signed_as_the_emulator_reads_it() {
        let folder = std::env::temp_dir().join(format!("ms-devices-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        // The emulator, which takes up whatever is laid there.
        let there = folder.clone();
        let takes = std::thread::spawn(move || {
            for _ in 0..500 {
                let laid = std::fs::read_dir(&there).unwrap().flatten().find(|one| one.file_name().to_string_lossy().ends_with(".jwk"));
                if let Some(text) = laid.and_then(|one| std::fs::read_to_string(one.path()).ok()).filter(|text| J::parse(text).is_some()) {
                    std::fs::write(there.join("active.jwk"), &text).unwrap();
                    return J::parse(&text).unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no key was laid there");
        });
        let signer = Signer::new(&folder, &folder).unwrap();
        let laid = takes.join().unwrap();
        let key = &laid.arr("keys")[0];
        assert_eq!((key.str("kty"), key.str("x").map(str::len), key.str("y").map(str::len)), (Some("EC"), Some(43), Some(43)));
        let word = signer.word().unwrap();
        let parts: Vec<_> = word.split('.').collect();
        assert_eq!((parts.len(), parts[2].len()), (3, 86));
        let kept = signer.key.clone();
        drop(signer);
        assert!(!kept.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn both_halves_of_a_signature_have_their_full_length() {
        let mut signed = vec![0x30, 0x24, 2, 33, 0];
        signed.extend([0x80; 32]);
        signed.extend([2, 1, 7]);
        let plain = halves(&signed).unwrap();
        assert_eq!((plain.len(), plain[0], plain[62], plain[63]), (64, 0x80, 0, 7));
        assert_eq!(halves(&[0x30, 2, 2, 9]), None);
    }
}
