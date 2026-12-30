//! Where another device is found: by its key, which nobody else can show, and
//! at the addresses and by the names it had when it was last asked. It is kept
//! as that device says it, and handed on to `moonship-link`, which alone makes
//! something of it.
use crate::chat::js::J;

/// The hexadecimal digits of a key.
pub const KEY: usize = 64;

/// The most addresses, and names, of one device.
const MOST: usize = 16;

/// Whether this is a key as all devices write it.
pub fn is_key(text: &str) -> bool {
    text.len() == KEY && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether this is the address of a relay, as a person gives it.
pub fn is_relay(text: &str) -> bool {
    let place = ["https://", "http://"].iter().find_map(|kind| text.strip_prefix(kind));
    place.is_some_and(|place| !place.is_empty()) && text.len() <= 300 && text.bytes().all(|b| b.is_ascii_graphic() && !b"\"'`<>\\".contains(&b))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub key: String,
    at: Vec<String>,
    names: Vec<String>,
    relay: String,
}

impl Way {
    /// None where it names no device. What else is no address or name goes.
    pub fn read(told: &J) -> Option<Self> {
        let short = |field: &str| -> Vec<String> {
            let plain = |word: &&str| !word.is_empty() && word.len() <= 300 && word.bytes().all(|b| b.is_ascii_graphic());
            told.arr(field).iter().filter_map(J::as_str).filter(plain).take(MOST).map(str::to_owned).collect()
        };
        let key = told.str("id").filter(|key| is_key(key))?.to_owned();
        let relay = told.str("relay").filter(|relay| is_relay(relay)).unwrap_or_default().to_owned();
        Some(Self { key, at: short("at"), names: short("names"), relay })
    }

    /// Whether it says the same as another one of that device, in whatever
    /// order.
    pub fn leads_as(&self, other: &Self) -> bool {
        let sorted = |words: &[String]| {
            let mut words = words.to_vec();
            words.sort_unstable();
            words
        };
        self.key == other.key && self.relay == other.relay && sorted(&self.at) == sorted(&other.at) && sorted(&self.names) == sorted(&other.names)
    }

    pub fn json(&self) -> J {
        let words = |words: &[String]| J::Arr(words.iter().map(J::from).collect());
        J::obj().with("id", &self.key).with("at", words(&self.at)).with("names", words(&self.names)).with("relay", &self.relay)
    }

    #[cfg(test)]
    pub fn made_up(key: char, at: &str) -> Self {
        Self { key: key.to_string().repeat(KEY), at: vec![at.to_owned()], names: vec!["studio.local:47762".into()], relay: String::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_kept_as_it_was_told_and_without_what_is_no_address() {
        let way = Way::made_up('a', "192.0.2.7:47762");
        assert_eq!(Way::read(&J::parse(&way.json().text()).unwrap()), Some(way.clone()));
        let told = format!(r#"{{"id":"{}","at":["192.0.2.7:47762","","a b",7],"names":["studio.local:47762"],"relay":"file:///x","more":1}}"#, way.key);
        assert_eq!(Way::read(&J::parse(&told).unwrap()), Some(way));
        for other in [r#"{}"#, r#"{"id":"abc"}"#, r#"{"id":7}"#, "[]"] {
            assert_eq!(Way::read(&J::parse(other).unwrap()), None, "{other}");
        }
        let two = |at: [&str; 2]| Way { at: at.map(str::to_owned).to_vec(), ..Way::made_up('a', "") };
        assert!(two(["192.0.2.7:47762", "198.51.100.4:47762"]).leads_as(&two(["198.51.100.4:47762", "192.0.2.7:47762"])));
        assert!(!two(["192.0.2.7:47762", "198.51.100.4:47762"]).leads_as(&two(["192.0.2.7:47762", "198.51.100.5:47762"])));
        assert!(!is_key(&"A".repeat(KEY)) && !is_key(&"a".repeat(KEY - 1)) && is_key(&"0".repeat(KEY)));
    }
}
