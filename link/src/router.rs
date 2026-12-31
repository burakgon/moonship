//! The port that the router of this network opens for this side, by which it
//! is found from outside.
//!
//! iroh can ask for one as well, but without a relay it does so a single time,
//! as it begins. A Mac looks at that moment whether Moonship may speak in the
//! network at all and lets the question fall; a computer that was just
//! switched on has no network yet; a laptop comes into another one. And each
//! time it is another port, while whoever is outside knows the one of before.
//! So the router is asked from here: until it opens one, anew where the
//! network changes, and always for the same port.

use igd_next::aio::Gateway;
use igd_next::aio::tokio::{Tokio, search_gateway};
use igd_next::{PortMappingProtocol, SearchOptions};
use iroh::{Endpoint, EndpointId, Watcher};
use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

/// The router shuts the port by itself where nobody asks for it any longer:
/// this computer was switched off, or taken elsewhere.
const LEASE: Duration = Duration::from_secs(2 * 60 * 60);

/// How often it is asked, and how long it may take to answer.
#[derive(Clone, Copy, Debug)]
struct Clock {
    /// From one question to the next as long as no port is open. A computer
    /// that comes up may have its network in a moment; a router that opens
    /// none is not asked often for long.
    again: [Duration; 5],
    /// The same with the port open: the router may have been switched off
    /// since, and have forgotten it, or be called otherwise by now.
    keeps: Duration,
    /// For its answer to whether it is there.
    answers: Duration,
    /// For all of it.
    done: Duration,
}

const CLOCK: Clock = {
    let seconds = Duration::from_secs;
    Clock { again: [seconds(2), seconds(5), seconds(15), seconds(60), seconds(600)], keeps: seconds(900), answers: seconds(3), done: seconds(20) }
};

/// Asks the router as long as this side is there.
#[derive(Debug)]
pub(crate) struct Router {
    look: Arc<Notify>,
    leave: Arc<Notify>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Router {
    pub(crate) fn begin(endpoint: Endpoint, own: u16) -> Self {
        Self::by(endpoint, own, CLOCK, SearchOptions::default)
    }

    fn by(endpoint: Endpoint, own: u16, clock: Clock, search: fn() -> SearchOptions) -> Self {
        let (look, leave) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let (looks, leaves) = (look.clone(), leave.clone());
        let task = tokio::spawn(async move {
            let mut open = None;
            tokio::select! {
                () = asks(&endpoint, own, clock, search, &looks, &mut open) => {}
                () = leaves.notified() => {}
            }
            if let Some(Open { router, at }) = open {
                let _ = router.remove_port(PortMappingProtocol::UDP, at.port()).await;
            }
        });
        Self { look, leave, task: Mutex::new(Some(task)) }
    }

    /// This device was asleep, or its network is another one.
    pub(crate) fn again(&self) {
        self.look.notify_one();
    }

    /// Has the router shut the port again.
    pub(crate) async fn end(&self) {
        let task = self.task.lock().unwrap_or_else(|broken| broken.into_inner()).take();
        let Some(mut task) = task else { return };
        self.leave.notify_one();
        if timeout(Duration::from_secs(1), &mut task).await.is_err() {
            task.abort();
        }
    }
}

/// What stands open, and at which router.
#[derive(Debug)]
struct Open {
    router: Gateway<Tokio>,
    /// Where others find this side by it.
    at: SocketAddr,
}

/// Why nothing is open.
#[derive(Debug)]
enum Shut {
    /// No router answers, or it opens nothing for anybody.
    Yet,
    /// The provider gives one address to many homes: nobody comes in as far
    /// as this router, whatever it opens.
    Shared,
}

/// Has a port open at the router, and says so to iroh, which tells it to every
/// other side.
async fn asks(endpoint: &Endpoint, own: u16, clock: Clock, search: fn() -> SearchOptions, look: &Notify, open: &mut Option<Open>) {
    let ports = ports(endpoint.id(), own);
    let mut found = endpoint.watch_addr();
    let mut here = networks(&found.get());
    let mut turn = 0;
    loop {
        let mut options = search();
        options.timeout = Some(clock.answers);
        options.single_search_timeout = Some(clock.answers);
        let answer = timeout(clock.done, opens(options, ports, own)).await.unwrap_or(Err(Shut::Yet));
        let wait = match answer {
            Ok(_) | Err(Shut::Shared) => clock.keeps,
            Err(Shut::Yet) => clock.again[turn.min(clock.again.len() - 1)],
        };
        turn = if matches!(answer, Err(Shut::Yet)) { turn + 1 } else { 0 };
        let now = answer.ok();
        let (before, after) = (open.as_ref().map(|open| open.at), now.as_ref().map(|open| open.at));
        *open = now;
        if before != after {
            if let Some(at) = before {
                endpoint.remove_external_addr(&at).await;
            }
            if let Some(at) = after {
                endpoint.add_external_addr(at).await;
            }
        }
        let another = async {
            while let Ok(now) = found.updated().await {
                let now = networks(&now);
                if now != here {
                    here = now;
                    return;
                }
            }
            std::future::pending().await
        };
        tokio::select! {
            () = sleep(wait) => continue,
            () = look.notified() => {}
            () = another => {}
        }
        // It has just come into this network: all of it may take a moment.
        turn = 0;
        sleep(clock.again[0] / 4).await;
    }
}

/// The networks at home that this side is in: where one is another, so is the
/// router.
fn networks(found: &iroh::EndpointAddr) -> BTreeSet<Ipv4Addr> {
    let all = found.ip_addrs().filter_map(|at| match at.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    });
    all.filter(Ipv4Addr::is_private).collect()
}

/// The ports to ask for, one after the other where somebody has it already.
/// They are of this side's key: whoever is outside finds it by the one of
/// before, and two computers in one home do not take each other's.
fn ports(id: EndpointId, own: u16) -> [u16; 4] {
    let key = id.as_bytes();
    let of = |at: usize| 20_000 + u16::from_be_bytes([key[at], key[at + 1]]) % 40_000;
    [of(0), of(2), of(4), own]
}

async fn opens(search: SearchOptions, ports: [u16; 4], own: u16) -> Result<Open, Shut> {
    let router = search_gateway(search).await.map_err(|_| Shut::Yet)?;
    let outside = router.get_external_ip().await.map_err(|_| Shut::Yet)?;
    if outside.is_unspecified() {
        return Err(Shut::Yet);
    }
    if is_shared(outside) {
        return Err(Shut::Shared);
    }
    let here = SocketAddr::new(towards(router.addr).ok_or(Shut::Yet)?, own);
    for port in ports {
        if router.add_port(PortMappingProtocol::UDP, port, here, LEASE.as_secs() as u32, "Moonship").await.is_ok() {
            return Ok(Open { router, at: SocketAddr::new(outside, port) });
        }
    }
    Err(Shut::Yet)
}

/// 100.64.0.0/10, which a provider has between its own router and those of the
/// homes (RFC 6598). Tailscale gives its addresses from it, too: one of these
/// told to others would lead them to somebody else.
fn is_shared(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 64)
}

/// The address of this device in the network of the router. Nothing is sent.
fn towards(router: SocketAddr) -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(router).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road::{Road, Settings};
    use iroh::SecretKey;
    use std::collections::{BTreeMap, HashSet};
    use std::sync::OnceLock;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time::Instant;

    /// Quick enough for a test: nothing here has to be waited for but this.
    const QUICK: Clock = {
        let millis = Duration::from_millis;
        Clock { again: [millis(40); 5], keeps: millis(80), answers: millis(200), done: millis(2000) }
    };

    /// What a router in these tests has, and what it was asked for.
    #[derive(Debug, Default)]
    struct Kept {
        outside: String,
        /// So many who ask hear nothing.
        deaf: usize,
        /// The ports that somebody else has.
        taken: Vec<u16>,
        /// Outside, and where it leads.
        open: BTreeMap<u16, String>,
        asked: HashSet<SocketAddr>,
    }

    type Shared = Arc<Mutex<Kept>>;

    fn kept(router: &Shared) -> std::sync::MutexGuard<'_, Kept> {
        router.lock().unwrap()
    }

    const DEVICE: &str = "<root xmlns=\"urn:schemas-upnp-org:device-1-0\"><device>\
        <deviceType>urn:schemas-upnp-org:device:InternetGatewayDevice:1</deviceType><deviceList><device>\
        <deviceType>urn:schemas-upnp-org:device:WANDevice:1</deviceType><deviceList><device>\
        <deviceType>urn:schemas-upnp-org:device:WANConnectionDevice:1</deviceType><serviceList><service>\
        <serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><serviceId>urn:upnp-org:serviceId:WANIPConn1</serviceId>\
        <controlURL>/control</controlURL><eventSubURL>/events</eventSubURL><SCPDURL>/actions.xml</SCPDURL>\
        </service></serviceList></device></deviceList></device></deviceList></device></root>";

    fn actions() -> String {
        let of = |name: &str, words: &[&str]| {
            let word = |word: &&str| format!("<argument><name>{word}</name><direction>in</direction></argument>");
            format!("<action><name>{name}</name><argumentList>{}</argumentList></action>", words.iter().map(word).collect::<String>())
        };
        let whose = ["NewRemoteHost", "NewExternalPort", "NewProtocol"];
        let more = ["NewInternalPort", "NewInternalClient", "NewEnabled", "NewPortMappingDescription", "NewLeaseDuration"];
        let all = [of("GetExternalIPAddress", &[]), of("AddPortMapping", &[&whose[..], &more[..]].concat()), of("DeletePortMapping", &whose)];
        format!("<scpd xmlns=\"urn:schemas-upnp-org:service-1-0\"><actionList>{}</actionList></scpd>", all.concat())
    }

    fn word<'a>(body: &'a str, name: &str) -> &'a str {
        let (_, rest) = body.split_once(&format!("<{name}>")).unwrap_or_default();
        rest.split_once('<').unwrap_or_default().0
    }

    async fn answers(router: Shared, mut asks: TcpStream) -> Option<()> {
        let (mut all, mut piece) = (Vec::new(), [0; 4096]);
        let (head, body) = loop {
            let count = asks.read(&mut piece).await.ok().filter(|count| *count > 0)?;
            all.extend_from_slice(&piece[..count]);
            let said = String::from_utf8_lossy(&all).into_owned();
            let Some((head, body)) = said.split_once("\r\n\r\n") else { continue };
            let length = head.to_lowercase().split_once("content-length: ").and_then(|(_, rest)| rest.lines().next()?.trim().parse().ok());
            if body.len() >= length.unwrap_or(0) {
                break (head.to_owned(), body.to_owned());
            }
        };
        let (state, said) = if head.starts_with("GET /device.xml") {
            ("200 OK", DEVICE.to_owned())
        } else if head.starts_with("GET /actions.xml") {
            ("200 OK", actions())
        } else {
            let does = head.split_once("WANIPConnection:1#")?.1.split_once('"')?.0;
            let mut kept = router.lock().unwrap();
            let port: u16 = word(&body, "NewExternalPort").parse().unwrap_or(0);
            let done = match does {
                "GetExternalIPAddress" => Ok(format!("<NewExternalIPAddress>{}</NewExternalIPAddress>", kept.outside)),
                "AddPortMapping" if kept.taken.contains(&port) => Err(718),
                "AddPortMapping" => {
                    let leads = format!("{}:{} {} {}", word(&body, "NewInternalClient"), word(&body, "NewInternalPort"), word(&body, "NewProtocol"), word(&body, "NewLeaseDuration"));
                    kept.open.insert(port, leads);
                    Ok(String::new())
                }
                "DeletePortMapping" => kept.open.remove(&port).map(|_| String::new()).ok_or(714),
                _ => Err(401),
            };
            let wrapped = |body: String| {
                format!("<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body>{body}</s:Body></s:Envelope>")
            };
            match done {
                Ok(said) => ("200 OK", wrapped(format!("<u:{does}Response xmlns:u=\"urn:schemas-upnp-org:service:WANIPConnection:1\">{said}</u:{does}Response>"))),
                Err(code) => (
                    "500 Internal Server Error",
                    wrapped(format!(
                        "<s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail>\
                         <UPnPError xmlns=\"urn:schemas-upnp-org:control-1-0\"><errorCode>{code}</errorCode>\
                         <errorDescription>no</errorDescription></UPnPError></detail></s:Fault>"
                    )),
                ),
            }
        };
        let head = format!("HTTP/1.1 {state}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", said.len());
        asks.write_all((head + &said).as_bytes()).await.ok()
    }

    /// Where the routers of these tests are asked: `SearchOptions` come from a
    /// plain function, so each test has a place of its own for it.
    macro_rules! a_router {
        ($kept:expr) => {{
            static PLACE: OnceLock<SocketAddr> = OnceLock::new();
            let (router, place) = stands($kept).await;
            PLACE.set(place).unwrap();
            fn search() -> SearchOptions {
                let mut options = SearchOptions::default();
                options.bind_addr = (Ipv4Addr::LOCALHOST, 0).into();
                options.broadcast_address = *PLACE.get().unwrap();
                // By itself it speaks with no router on this very computer.
                options.allowed_gateway_ips = vec![Ipv4Addr::LOCALHOST.into()];
                options
            }
            (router, search as fn() -> SearchOptions)
        }};
    }

    async fn stands(kept: Kept) -> (Shared, SocketAddr) {
        let router = Arc::new(Mutex::new(kept));
        let speaks = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let hears = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (place, page) = (hears.local_addr().unwrap(), speaks.local_addr().unwrap());
        let (its, asked) = (router.clone(), router.clone());
        tokio::spawn(async move {
            while let Ok((asks, _)) = speaks.accept().await {
                tokio::spawn(answers(its.clone(), asks));
            }
        });
        tokio::spawn(async move {
            let mut packet = [0; 2048];
            while let Ok((_, who)) = hears.recv_from(&mut packet).await {
                let hears_nothing = {
                    let mut kept = asked.lock().unwrap();
                    kept.asked.insert(who);
                    kept.asked.len() <= kept.deaf
                };
                if !hears_nothing {
                    let said = format!("HTTP/1.1 200 OK\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nLOCATION: http://{page}/device.xml\r\n\r\n");
                    let _ = hears.send_to(said.as_bytes(), who).await;
                }
            }
        });
        (router, place)
    }

    async fn a_computer(byte: u8) -> Road {
        let secret = SecretKey::from_bytes(&[byte; 32]);
        Road::begin(Settings { secret, port: 0, relay: None, mapper: false, alone: true }, None).await.unwrap()
    }

    /// Waits until it is so, for five seconds at most.
    async fn until(what: &str, mut is_so: impl AsyncFnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !is_so().await {
            assert!(Instant::now() < end, "{what}");
            sleep(Duration::from_millis(5)).await;
        }
    }

    async fn tells(road: &Road, at: &str) -> bool {
        road.way().await.at.contains(&at.parse().unwrap())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_router_that_does_not_answer_at_first_is_asked_again_and_the_port_is_told_kept_and_given_back() {
        let (router, search) = a_router!(Kept { outside: "192.0.2.7".into(), deaf: 3, ..Kept::default() });
        let road = a_computer(1).await;
        let asks = Router::by(road.endpoint(), road.port(), QUICK, search);
        until("the router was not asked again", async || !kept(&router).open.is_empty()).await;
        let port = ports(road.id(), road.port())[0];
        let leads = format!("127.0.0.1:{} UDP 7200", road.port());
        assert_eq!(kept(&router).open, BTreeMap::from([(port, leads)]));
        assert!(kept(&router).asked.len() > 3);
        let at = format!("192.0.2.7:{port}");
        until("nobody is told of the port", async || tells(&road, &at).await).await;
        // The router was switched off and on: it has forgotten all of it, and
        // the provider calls it otherwise.
        *kept(&router) = Kept { outside: "192.0.2.8".into(), ..Kept::default() };
        let new = format!("192.0.2.8:{port}");
        until("the new address is not told", async || tells(&road, &new).await && !tells(&road, &at).await).await;
        assert!(kept(&router).open.contains_key(&port));
        asks.end().await;
        assert!(kept(&router).open.is_empty(), "the port stays open");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_is_the_same_port_after_every_beginning_and_another_one_where_somebody_has_that() {
        let road = a_computer(2).await;
        let ports = ports(road.id(), road.port());
        let (router, search) = a_router!(Kept { outside: "192.0.2.7".into(), taken: vec![ports[0]], ..Kept::default() });
        for _ in 0..2 {
            let asks = Router::by(road.endpoint(), road.port(), QUICK, search);
            until("no port is open", async || kept(&router).open.contains_key(&ports[1])).await;
            assert_eq!(kept(&router).open.len(), 1);
            asks.end().await;
        }
        let other = a_computer(3).await;
        assert_ne!(super::ports(other.id(), other.port())[..3], ports[..3]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_is_opened_where_the_provider_gives_one_address_to_many() {
        let (router, search) = a_router!(Kept { outside: "100.72.3.4".into(), ..Kept::default() });
        let road = a_computer(4).await;
        let before = road.way().await;
        let asks = Router::by(road.endpoint(), road.port(), QUICK, search);
        until("the router is not asked", async || kept(&router).asked.len() > 1).await;
        assert!(kept(&router).open.is_empty());
        assert_eq!(road.way().await, before);
        // It has an address of its own since: that is seen by itself.
        kept(&router).outside = "192.0.2.9".into();
        until("it is not asked any longer", async || !kept(&router).open.is_empty()).await;
        asks.end().await;
    }

    #[test]
    fn only_what_a_provider_shares_is_left_out() {
        for (ip, shared) in [("100.64.0.1", true), ("100.127.9.9", true), ("100.63.0.1", false), ("100.128.0.1", false), ("192.168.1.2", false)] {
            assert_eq!(is_shared(ip.parse().unwrap()), shared, "{ip}");
        }
    }
}
