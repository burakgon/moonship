//! Where a computer or a phone is found: its key, which is what it is known
//! by, and every address, name and relay that may lead there. Nothing here
//! needs to be right: whoever answers has to have the key.

use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use serde_json::{Map, Value, json};
use std::net::{IpAddr, SocketAddr};

/// The port that every computer asks for first.
pub const PORT: u16 = 47762;

/// The most of each kind that are kept: all of them are tried at once.
const MOST: usize = 16;

/// A name of a computer, which is looked up when it is needed, and the port.
pub type Name = (String, u16);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub id: EndpointId,
    pub at: Vec<SocketAddr>,
    pub names: Vec<Name>,
    pub relay: Option<RelayUrl>,
}

impl Way {
    pub fn new(id: EndpointId) -> Self {
        Self { id, at: Vec::new(), names: Vec::new(), relay: None }
    }

    /// Reads `{"id": …, "at": […], "names": […], "relay": …}`. What it cannot
    /// read of the addresses it leaves out: a later version may tell more.
    pub fn read(said: &Value) -> Option<Self> {
        let texts = |key: &str| {
            let list = said.get(key).and_then(Value::as_array);
            list.into_iter().flatten().filter_map(Value::as_str).take(4 * MOST)
        };
        let id = said.get("id")?.as_str()?;
        if id.len() != 64 {
            return None;
        }
        let mut way = Self::new(id.parse().ok()?);
        way.at = texts("at").filter_map(|text| text.parse().ok()).filter(is_place).take(MOST).collect();
        way.names = texts("names").filter_map(name).take(MOST).collect();
        way.relay = said.get("relay").and_then(Value::as_str).filter(|url| !url.is_empty()).and_then(|url| url.parse().ok());
        Some(way)
    }

    pub fn json(&self) -> Value {
        let mut all = Map::new();
        all.insert("id".into(), json!(self.id.to_string()));
        all.insert("at".into(), self.at.iter().map(ToString::to_string).collect());
        all.insert("names".into(), self.names.iter().map(|(name, port)| format!("{name}:{port}")).collect());
        all.insert("relay".into(), json!(self.relay.as_ref().map(ToString::to_string).unwrap_or_default()));
        Value::Object(all)
    }

    /// Takes in what is known of the same one from before: behind what is
    /// newer, and never more than a few.
    pub fn learn(&mut self, older: &Self) {
        fn join<T: Clone + PartialEq>(all: &mut Vec<T>, more: &[T]) {
            for one in more {
                if all.len() < MOST && !all.contains(one) {
                    all.push(one.clone());
                }
            }
        }
        join(&mut self.at, &older.at);
        join(&mut self.names, &older.names);
        self.relay = self.relay.take().or_else(|| older.relay.clone());
    }

    pub(crate) fn address(&self) -> EndpointAddr {
        let ways = self.at.iter().copied().map(TransportAddr::Ip);
        EndpointAddr::from_parts(self.id, ways.chain(self.relay.clone().map(TransportAddr::Relay)))
    }
}

/// Whether something can be reached there at all.
fn is_place(at: &SocketAddr) -> bool {
    let goes = match at.ip() {
        IpAddr::V4(ip) => !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),
        // One that counts on a single link only says nothing elsewhere.
        IpAddr::V6(ip) => !ip.is_unspecified() && !ip.is_multicast() && !ip.is_unicast_link_local(),
    };
    goes && at.port() != 0
}

/// `studio.local:47762`, or without the port.
fn name(text: &str) -> Option<Name> {
    let (name, port) = match text.rsplit_once(':') {
        Some((name, port)) => (name, port.parse().ok().filter(|port| *port != 0)?),
        None => (text, PORT),
    };
    is_name(name).then(|| (name.to_owned(), port))
}

/// Whether it may be looked up: a name of a computer and nothing else.
pub fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 253
        && !text.starts_with('-')
        && text.bytes().all(|letter| letter.is_ascii_alphanumeric() || b".-_".contains(&letter))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";

    #[test]
    fn a_way_is_told_and_read_the_same_and_what_is_unknown_is_left_out() {
        let said = json!({"id": ID, "at": ["192.0.2.7:47762", "[2001:db8::7]:5000"], "names": ["studio.local:47762"],
            "relay": "https://relay.example/"});
        let way = Way::read(&said).unwrap();
        assert_eq!(way.json(), said);
        let more = json!({"id": ID, "at": ["what", "0.0.0.0:3", "192.0.2.7:0", "[fe80::1]:9", "192.0.2.8:9"],
            "names": ["orbit", "-x:3", "a b:3", ":4", "orbit:0"], "relay": "", "new": 7});
        let way = Way::read(&more).unwrap();
        assert_eq!(way.at, ["192.0.2.8:9".parse().unwrap()]);
        assert_eq!(way.names, [("orbit".to_owned(), PORT)]);
        assert_eq!(way.relay, None);
        for wrong in [json!({}), json!({"id": "ae58"}), json!({"id": "z".repeat(64)}), json!([ID])] {
            assert_eq!(Way::read(&wrong), None);
        }
    }

    #[test]
    fn the_newest_addresses_come_first_and_there_are_never_many() {
        let at = |last: u8| SocketAddr::from(([192, 0, 2, last], PORT));
        let mut new = Way::new(ID.parse().unwrap());
        new.at = vec![at(1), at(2)];
        let mut old = new.clone();
        old.at = (0..60).map(at).collect();
        old.relay = "https://relay.example/".parse().ok();
        new.learn(&old);
        assert_eq!(new.at.len(), MOST);
        assert_eq!(new.at[..3], [at(1), at(2), at(0)]);
        assert_eq!(new.relay, old.relay);
    }
}
