//! The desktop end of the public connection card understood by iOS.
//! No permissions change when this opens. The account still needs to sign in.

use super::qr::Code;
use crate::{json::quoted, resume, sys};
use std::net::{IpAddr, Ipv4Addr};

/// The ways a phone can reach this computer, as the card names them: a
/// local network, Tailscale, a VPN, another private network, and the first
/// with Tailscale behind it.
pub const WAYS: [&str; 5] = ["Local network", "Tailscale", "VPN", "Private network", "Local network and Tailscale"];

/// What a way of `WAYS` takes of the phone, in a sentence.
pub fn line(way: &str) -> Option<String> {
    let here = if cfg!(target_os = "linux") { "this computer" } else { "this Mac" };
    Some(match way {
        "Local network" => format!("Works while the phone is on the same network as {here}."),
        "Tailscale" => "Works from anywhere both are signed in to Tailscale.".to_owned(),
        "VPN" => format!("Works while the phone is on the same VPN as {here}."),
        "Private network" => format!("Works while the phone is on the private network {here} is on."),
        "Local network and Tailscale" => format!("Works on the same network as {here}, and from anywhere both are signed in to Tailscale."),
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Network {
    Local,
    Tailnet,
    Private,
    Vpn,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Address {
    network: Network,
    ip: Ipv4Addr,
}

impl Address {
    /// On macOS every packet tunnel is named utun. Use Tailscale’s
    /// documented IPv6 prefix on the same interface to disambiguate it
    /// from other VPNs in the shared carrier range. Never probe peers.
    fn assigned(interfaces: &[(String, IpAddr)]) -> Vec<Self> {
        interfaces.iter().filter_map(|(name, ip)| {
            let IpAddr::V4(ip) = ip else { return None };
            let mut address = Self::known(name, *ip)?;
            if address.network == Network::Vpn && interfaces.iter().any(|(other, ip)| {
                other == name && matches!(ip, IpAddr::V6(v6) if v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0])
            }) {
                address.network = Network::Tailnet;
            }
            Some(address)
        }).collect()
    }

    fn known(interface: &str, ip: Ipv4Addr) -> Option<Self> {
        // An address in shared carrier space alone isn't evidence of a tailnet.
        let [a, b, ..] = ip.octets();
        let network = if a == 100
            && (64..=127).contains(&b)
            && (interface.starts_with("utun") || interface.starts_with("tailscale"))
        {
            if interface.starts_with("tailscale") {
                Network::Tailnet
            } else {
                Network::Vpn
            }
        } else if ip.is_private()
            && ["en", "eth", "wl", "bond"]
                .iter()
                .any(|p| interface.starts_with(p))
        {
            Network::Local
        } else if ip.is_private()
            && ![
                "veth", "virbr", "br-", "docker", "vmnet", "vbox", "podman", "lima", "bridge",
                "cni",
            ]
            .iter()
            .any(|p| interface.starts_with(p))
        {
            Network::Private
        } else {
            return None;
        };
        Some(Self { network, ip })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Route {
    primary: Ipv4Addr,
    alternate: Option<Ipv4Addr>,
    label: &'static str,
}

#[derive(Clone, Debug)]
pub(super) struct Card {
    pub name: String,
    pub user: String,
    pub json: String,
    pub code: Code,
    fingerprints: Vec<String>,
    routes: Vec<Route>,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub(super) enum Problem {
    NoKey,
    NoNetwork,
    NoUser,
    TooLong,
}

impl Problem {
    pub fn instructions(&self) -> (&'static str, &'static str) {
        match self {
            Self::NoKey if cfg!(target_os = "macos") => (
                "Remote Login needs a host key",
                "On this Mac, open System Settings → General → Sharing. Check Remote Login and allow your account, then try again.",
            ),
            Self::NoKey => (
                "SSH needs a host key",
                "Check that the SSH server is installed and has an Ed25519 or ECDSA host key in /etc/ssh. Then try again.",
            ),
            Self::NoNetwork => (
                "Connect to a network",
                "Join the network your phone is on, or Tailscale, then try again. You can also write this computer's address on your phone.",
            ),
            Self::NoUser => (
                "Check your login name",
                "Add this computer on your phone by hand, with the name you use for SSH.",
            ),
            Self::TooLong => (
                "The code would be too large",
                "Add this computer on your phone by hand, with its address.",
            ),
        }
    }
}

impl Card {
    pub fn local() -> Result<Self, Problem> {
        // The headless window tests never read personal addresses or host keys.
        #[cfg(debug_assertions)]
        if std::env::args_os().any(|arg| arg == "--control")
            && let Ok(test) = std::env::var("MOONSHIP_TEST_PHONE_CARD")
        {
            if test == "missing" {
                return Err(Problem::NoKey);
            }
            if test == "example" || test == "one" {
                // Hold the refresh worker while a window test operates the card.
                if let Some(path) = std::env::var_os("MOONSHIP_TEST_PHONE_GATE") {
                    let gate = std::path::Path::new(&path);
                    let start = std::time::Instant::now();
                    while gate.exists() && start.elapsed().as_secs() < 8 {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                }
                let local = Address {
                    network: Network::Local,
                    ip: Ipv4Addr::new(192, 0, 2, 15),
                };
                let tail = Address {
                    network: Network::Tailnet,
                    ip: Ipv4Addr::new(198, 51, 100, 5),
                };
                let keys = [17, 21]
                    .map(|b| format!("SHA256:{}", resume::encoded(&[b; 32]).trim_end_matches('=')));
                // One way alone, where the test asks for that.
                let addresses = if test == "one" { vec![local] } else { vec![local, tail] };
                return Self::new("Studio", "alex".into(), addresses, keys.into());
            }
        }
        let addresses = Address::assigned(&sys::local_addresses());
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_default();
        let name = sys::host_name().unwrap_or_default();
        let keys = ["ed25519", "ecdsa"]
            .into_iter()
            .filter_map(|algorithm| {
                let path = format!("/etc/ssh/ssh_host_{algorithm}_key.pub");
                let meta = std::fs::metadata(&path).ok()?;
                if !meta.is_file() || meta.len() > 8192 {
                    return None;
                }
                fingerprint(&std::fs::read_to_string(path).ok()?)
            })
            .collect();
        Self::new(&name, user, addresses, keys)
    }

    fn new(
        name: &str,
        user: String,
        mut addresses: Vec<Address>,
        fingerprints: Vec<String>,
    ) -> Result<Self, Problem> {
        if fingerprints.is_empty() {
            return Err(Problem::NoKey);
        }
        if user.is_empty()
            || user.len() >= 256
            || user
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || "/@".contains(c))
        {
            return Err(Problem::NoUser);
        }
        addresses.sort();
        addresses.dedup();
        let first = addresses.first().ok_or(Problem::NoNetwork)?;
        let name = name
            .trim()
            .trim_end_matches(".local")
            .split('.')
            .next()
            .unwrap_or_default();
        let name = if name.is_empty() || name.chars().any(char::is_control) || name.len() > 64 {
            first.ip.to_string()
        } else {
            name.to_owned()
        };
        let mut routes: Vec<Route> = addresses
            .iter()
            .map(|address| Route {
                primary: address.ip,
                alternate: None,
                label: match address.network {
                    Network::Local => WAYS[0],
                    Network::Tailnet => WAYS[1],
                    Network::Vpn => WAYS[2],
                    Network::Private => WAYS[3],
                },
            })
            .collect();

        // A second address is shared only after selecting Both. Even on
        // the same machine a VPN and the local LAN are different choices.
        if let Some(tail) = addresses.iter().find(|a| a.network == Network::Tailnet) {
            for lan in addresses.iter().filter(|a| a.network == Network::Local) {
                routes.push(Route {
                    primary: lan.ip,
                    alternate: Some(tail.ip),
                    label: WAYS[4],
                });
            }
        }
        // Keep all navigable choices encodable, including at the byte limit.
        routes.retain(|route| Self::payload(&name, &user, *route, &fingerprints).is_some());
        let first = *routes.first().ok_or(Problem::TooLong)?;
        let (json, code) = Self::encode(&name, &user, first, &fingerprints)?;
        Ok(Self {
            name,
            user,
            json,
            code,
            fingerprints,
            routes,
            selected: 0,
        })
    }

    fn payload(name: &str, user: &str, route: Route, keys: &[String]) -> Option<String> {
        let keys = keys.iter().map(|s| quoted(s)).collect::<Vec<_>>().join(",");
        let user = quoted(user);
        let ip = route.primary;
        let alt = route
            .alternate
            .map(|other| format!(r#","alternate":"{other}""#))
            .unwrap_or_default();
        for label in [name, "Moonship"] {
            let name = quoted(label);
            let json = format!(
                r#"{{"version":1,"name":{name},"endpoint":{{"host":"{ip}","port":22,"user":{user},"fingerprints":[{keys}]}}{alt}}}"#
            );
            if Code::fits(json.len()) {
                return Some(json);
            }
        }
        None
    }

    fn encode(
        name: &str,
        user: &str,
        route: Route,
        keys: &[String],
    ) -> Result<(String, Code), Problem> {
        let json = Self::payload(name, user, route, keys).ok_or(Problem::TooLong)?;
        let code = Code::encode(json.as_bytes()).ok_or(Problem::TooLong)?;
        Ok((json, code))
    }

    pub fn network(&self, index: usize) -> &'static str {
        self.routes[index].label
    }

    pub fn count(&self) -> usize {
        self.routes.len()
    }

    pub fn choose(&mut self, selected: usize) {
        if selected != self.selected
            && let Some(&route) = self.routes.get(selected)
            && let Ok((json, code)) =
                Self::encode(&self.name, &self.user, route, &self.fingerprints)
        {
            self.selected = selected;
            self.json = json;
            self.code = code;
        }
    }

}

fn fingerprint(line: &str) -> Option<String> {
    let mut parts = line.split_ascii_whitespace();
    let name = parts.next()?;
    let blob = resume::base64(parts.next()?.as_bytes())?;
    // Require a complete public key with an embedded algorithm matching
    // the text. Never pass on a file's comment or original key bytes.
    let mut fields = blob.as_slice();
    if field(&mut fields)? != name.as_bytes() {
        return None;
    }
    match name {
        "ssh-ed25519" if field(&mut fields)?.len() == 32 => {}
        "ecdsa-sha2-nistp256" | "ecdsa-sha2-nistp384" | "ecdsa-sha2-nistp521" => {
            let curve = name.strip_prefix("ecdsa-sha2-")?;
            let len = match curve {
                "nistp256" => 65,
                "nistp384" => 97,
                _ => 133,
            };
            if field(&mut fields)? != curve.as_bytes() {
                return None;
            }
            let point = field(&mut fields)?;
            if point.len() != len || point.first() != Some(&4) {
                return None;
            }
        }
        _ => return None,
    }
    if !fields.is_empty() {
        return None;
    }
    let digest = resume::encoded(&sys::sha256(&blob));
    Some(format!("SHA256:{}", digest.trim_end_matches('=')))
}

fn field<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = u32::from_be_bytes(input.split_off(..4)?.try_into().ok()?);
    input.split_off(..len as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_a_phone_can_reach_this_computer_says_what_it_takes() {
        // Each way the card can offer, with a line of its own.
        let lines: Vec<String> = WAYS.iter().map(|way| line(way).unwrap_or_else(|| panic!("{way} has no line"))).collect();
        let mut seen = lines.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), WAYS.len());
        assert!(line("Bluetooth").is_none());
        // And the card offers no other.
        let at = |network, last| Address { network, ip: Ipv4Addr::new(10, 0, 0, last) };
        let addresses = vec![at(Network::Local, 1), at(Network::Tailnet, 2), at(Network::Vpn, 3), at(Network::Private, 4)];
        let card = Card::new("Studio", "alex".into(), addresses, keys()).unwrap();
        let offered: Vec<&str> = (0..card.count()).map(|at| card.network(at)).collect();
        assert!(offered.iter().all(|way| WAYS.contains(way)) && offered.len() == WAYS.len(), "{offered:?}");
    }

    fn keys() -> Vec<String> {
        let mut ed = b"\x00\x00\x00\x0bssh-ed25519\x00\x00\x00\x20".to_vec();
        ed.extend(0..32);
        let key = fingerprint(&format!(
            "ssh-ed25519 {} private-comment",
            resume::encoded(&ed)
        ))
        .unwrap();
        assert_eq!(key.len(), 50);
        let mut ec =
            b"\x00\x00\x00\x13ecdsa-sha2-nistp256\x00\x00\x00\x08nistp256\x00\x00\x00\x41\x04"
                .to_vec();
        ec.extend(0..64);
        let other = fingerprint(&format!("ecdsa-sha2-nistp256 {}", resume::encoded(&ec))).unwrap();
        vec![key, other]
    }

    #[test]
    fn both_addresses_are_included_only_by_explicit_choice() {
        let lan = Address::known("en0", Ipv4Addr::new(192, 168, 1, 15)).unwrap();
        let tail = Address::known("tailscale0", Ipv4Addr::new(100, 96, 0, 24)).unwrap();
        let mut card = Card::new(
            "Studio.local",
            "demo".to_owned(),
            vec![tail, lan.clone(), lan],
            keys(),
        )
        .unwrap();
        assert_eq!(card.count(), 3);
        assert_eq!(card.network(card.selected), "Local network");
        assert!(!card.json.contains("100.96.") && !card.json.contains("comment"));
        let first = card.json.clone();
        let data = crate::json::parse(&first).unwrap();
        assert_eq!(data.get("name").unwrap().as_str(), Some("Studio"));
        let host = data.get("endpoint").unwrap();
        assert_eq!(host.get("user").unwrap().as_str(), Some("demo"));
        assert_eq!(host.get("host").unwrap().as_str(), Some("192.168.1.15"));
        card.choose(1);
        assert_eq!(card.network(card.selected), "Tailscale");
        assert!(card.json.contains("100.96.0.24") && !card.json.contains("192.168."));
        card.choose(2);
        assert_eq!(card.network(card.selected), "Local network and Tailscale");
        let both = crate::json::parse(&card.json).unwrap();
        assert_eq!(both.get("alternate").unwrap().as_str(), Some("100.96.0.24"));
        assert_eq!(
            both.get("endpoint").unwrap().get("host").unwrap().as_str(),
            Some("192.168.1.15")
        );
        card.choose(0);
        assert_eq!(card.json, first);
    }

    #[test]
    fn a_shared_carrier_range_on_its_own_does_not_identify_tailscale() {
        let local = ("utun4".into(), "100.65.0.40".parse().unwrap());
        let other = ("utun7".into(), "fd7a:115c:a1e0::1".parse().unwrap());
        let addresses = Address::assigned(&[local.clone(), other]);
        assert_eq!(addresses[0].network, Network::Vpn);
        let same = ("utun4".into(), "fd7a:115c:a1e0:abcd::1".parse().unwrap());
        let addresses = Address::assigned(&[local, same]);
        assert_eq!(addresses[0].network, Network::Tailnet);
    }

    #[test]
    fn pairing_does_not_guess_public_virtual_or_carrier_addresses() {
        for (name, ip) in [
            ("en0", "100.64.0.8"),
            ("en0", "169.254.13.20"),
            ("docker0", "172.17.1.5"),
            ("eth0", "203.0.113.1"),
            ("br-cafe", "192.168.1.1"),
            ("tailscale0", "100.128.1.1"),
        ] {
            assert_eq!(Address::known(name, ip.parse().unwrap()), None);
        }
        assert!(Address::known("utun7", "100.127.255.254".parse().unwrap()).is_some());
        assert!(Address::known("wlp1s0", "10.1.1.2".parse().unwrap()).is_some());
        for key in [
            "",
            "ssh-ed25519 AAAA",
            "ssh-ed25519 aW52YWxpZA==",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
        ] {
            assert!(fingerprint(key).is_none());
        }
        assert!(matches!(
            Card::new("", "demo".into(), vec![], vec![]),
            Err(Problem::NoKey)
        ));
        assert!(matches!(
            Card::new("", "demo".into(), vec![], keys()),
            Err(Problem::NoNetwork)
        ));
    }
}
