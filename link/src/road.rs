//! The endpoint of a computer or a phone, and its connections: one to each
//! other side, which all streams there share.
//!
//! A connection that has died is not waited for. Both sides say each second
//! that they are there, and as soon as nothing was heard for a moment another
//! one is dialled beside it, for whoever wants a stream and for the streams
//! that are open: these end as soon as the new one stands, and go on where
//! only the network was away. Every wait has an end of ours.

use crate::choice::Choice;
use crate::names::Names;
use crate::pace::Pace;
use crate::router::Router;
use crate::stream::{Giver, OPENING, REFUSED, Taker, channel, framed, preface};
use crate::way::{Name, Way};
use iroh::address_lookup::{AddressLookup, EndpointInfo, Error as LookupError, Item};
use iroh::dns::DnsResolver;
use iroh::endpoint::{
    BindOpts, ConnectError, ConnectOptions, ConnectingError, Connection, ConnectionError, Incoming, QuicTransportConfig,
    RecvStream, SendStream, ServerConfig, VarInt, presets,
};
use iroh::{Endpoint, EndpointId, NetReportConfig, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey, TransportAddr, Watcher};
use n0_future::boxed::BoxStream;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, SystemTime};
use tokio::sync::{Notify, Semaphore};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout, timeout_at};

/// How often each connection is looked at.
const BEAT: Duration = Duration::from_secs(1);
/// How long another one may take to stand beside one on which nothing is
/// heard. After it the next one begins, which asks more often at first.
const BESIDE: Duration = Duration::from_secs(5);
/// Without a stream for so long, whoever dialled it lets it go.
const IDLE: Duration = Duration::from_secs(60);
/// While a side is looked for, what is learnt of it so much later still helps.
const LISTENS: Duration = Duration::from_secs(10);
/// How long iroh takes at most to see that a connection has ended.
const SEES: Duration = Duration::from_millis(50);
/// How long a port may still be held by the one that had it before: another
/// one in its place is one where nobody looks.
const LETS_GO: Duration = Duration::from_secs(1);
/// The streams that one side may have open at the other.
const STREAMS: u32 = 256;
/// So many may be coming in at once. A router may have opened the port to
/// everybody there is, and until somebody has shown a key this side holds
/// something for each.
const KNOCKS: usize = 256;
/// With so many, whoever comes has to show first that it is where it says it
/// is, for which this side holds nothing.
const CROWD: usize = 16;

/// Said with the end of a connection.
const REPLACED: u32 = 0;

/// How often the two sides of a connection say that they are there: whoever
/// dials it has the word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Clock {
    /// Somebody looks at what comes, and is to know at once that it no longer
    /// does.
    Quick,
    /// An app that is out of sight and listens: each word wakes the phone.
    /// It is the slowest that iroh lets a way have.
    Quiet,
}

impl Clock {
    /// What both sides have to speak. Another number is another language.
    fn language(self) -> &'static [u8] {
        match self {
            Self::Quick => b"moonship/1",
            Self::Quiet => b"moonship/1/quiet",
        }
    }

    fn of(connection: &Connection) -> Self {
        if connection.alpn() == Self::Quiet.language() { Self::Quiet } else { Self::Quick }
    }

    /// Where nothing else is said for so long, each side says that it is
    /// there.
    fn beat(self) -> Duration {
        match self {
            Self::Quick => BEAT,
            Self::Quiet => BEAT * 5,
        }
    }

    /// A way on which nothing was heard for so long is given up.
    fn gone(self) -> Duration {
        self.beat() * 3
    }

    /// A connection on which nothing was heard for so long is not used for a
    /// new stream: another one is dialled beside it. More than a beat, the
    /// look at it and the way there and back.
    fn fresh(self) -> Duration {
        self.beat() + BEAT * 3 / 2
    }

    /// Where nothing was heard for so long, the other side is asked: before
    /// it says something by itself, so that one of the two is enough.
    fn asks(self) -> Duration {
        match self {
            Self::Quick => BEAT / 2,
            Self::Quiet => BEAT * 7 / 2,
        }
    }
}

/// Why there is no stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nothing answered in time.
    Silent,
    /// It answered, and does not let this side in.
    Refused,
    /// There is no address where it could be looked for.
    Nowhere,
    /// Something else, in words.
    Other(String),
}

impl Why {
    pub fn word(&self) -> &'static str {
        match self {
            Self::Silent => "silent",
            Self::Refused => "refused",
            Self::Nowhere => "nowhere",
            Self::Other(_) => "other",
        }
    }
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Silent => "nothing answered",
            Self::Refused => "it does not let this device in",
            Self::Nowhere => "it has no address",
            Self::Other(words) => words,
        })
    }
}

impl From<&ConnectionError> for Why {
    fn from(why: &ConnectionError) -> Self {
        match why {
            ConnectionError::ApplicationClosed(said) if said.error_code == VarInt::from_u32(REFUSED) => Self::Refused,
            ConnectionError::ApplicationClosed(_)
            | ConnectionError::LocallyClosed
            | ConnectionError::TimedOut
            | ConnectionError::Reset => Self::Silent,
            other => Self::Other(other.to_string()),
        }
    }
}

/// What an endpoint is begun with.
#[derive(Clone, Debug)]
pub struct Settings {
    pub secret: SecretKey,
    /// Asked for first; another one where it is taken. 0 is any.
    pub port: u16,
    /// Hands packets on where two sides find no way to each other. It cannot
    /// read them.
    pub relay: Option<RelayUrl>,
    /// Asks the router to let packets for this port in.
    pub mapper: bool,
    /// Only what is on this computer: for tests.
    pub alone: bool,
}

/// What a computer does with whoever comes. A phone lets nobody in.
pub trait Serves: std::fmt::Debug + Send + Sync + 'static {
    fn admits(&self, who: EndpointId) -> bool;
    fn serve(&self, stream: Stream) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

/// A stream, and whose it is.
#[derive(Debug)]
pub struct Stream {
    pub giver: Giver,
    pub taker: Taker,
    pub channel: u8,
    line: Arc<Use>,
}

impl Stream {
    pub fn who(&self) -> EndpointId {
        self.line.0.connection.remote_id()
    }

    /// The address or the relay that leads there now, and how long a packet
    /// takes there and back.
    pub fn by(&self) -> (String, Duration) {
        self.line.0.by()
    }

    /// Its two sides, and what keeps the connection while either is in use.
    pub fn apart(self) -> (Giver, Taker, impl Send + Sync + std::fmt::Debug + 'static) {
        (self.giver, self.taker, self.line)
    }

    /// The connection is over.
    pub async fn lost(&self) {
        self.line.0.connection.closed().await;
    }
}

/// Whether the other side is to pack what it sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pack {
    Always,
    Never,
    /// Where the way there is so long that the line decides, and not the
    /// computers at its ends.
    Far,
}

/// Further than this is no longer the same house.
const FAR: Duration = Duration::from_millis(15);

/// This side, and the clock of what is dialled by it.
#[derive(Clone, Debug)]
pub struct Road(Arc<Inner>, Clock);

#[derive(Debug)]
struct Inner {
    settings: Settings,
    /// Where others find this side, and what it dials from as a rule.
    base: Base,
    known: Arc<Known>,
    peers: Mutex<HashMap<(EndpointId, Clock), Arc<Peer>>>,
    serves: Option<Arc<dyn Serves>>,
    /// Its own relay, and those that ways it was given lead over.
    relays: Mutex<Vec<RelayUrl>>,
    /// One for each that is coming in.
    knocks: Arc<Semaphore>,
    /// What has the router let others in, where it is to be asked.
    router: Option<Router>,
}

/// An endpoint, and what chooses between the ways from there.
#[derive(Debug)]
struct Base {
    endpoint: Endpoint,
    choice: Arc<Choice>,
}

/// One other side, by one clock: whoever dials it holds `dials`, so that
/// nobody else does.
#[derive(Debug, Default)]
struct Peer {
    dials: tokio::sync::Mutex<()>,
    lines: Mutex<Vec<Arc<Line>>>,
    /// When the last connection of `Inner::base` there ended.
    ended: Mutex<Option<Instant>>,
}

/// One connection.
#[derive(Debug)]
struct Line {
    connection: Connection,
    clock: Clock,
    /// Dialled from here.
    ours: bool,
    /// What it was dialled from, where that was not `Inner::base`.
    own: Option<Base>,
    heard: Mutex<Heard>,
    /// Has something be sent there, which that side says it has.
    asks: Notify,
    /// Ends what the other side opened here.
    out: Notify,
    streams: AtomicUsize,
    used: Mutex<Instant>,
    /// As `Line::why` says, once it has ended.
    ended: OnceLock<Why>,
}

/// What was heard on a connection.
#[derive(Debug)]
struct Heard {
    /// As `Line::count` said.
    count: u64,
    /// When that was another number the last time.
    last: Instant,
    /// This side was not asleep since: before that nothing says anything.
    awake: bool,
}

impl Heard {
    /// How often it was heard that the other side is there. For whoever
    /// dialled that is more than to hear it: one that went into another
    /// network is heard from there for long, and hears nothing itself. So it
    /// is how often it said what has reached it.
    fn count(connection: &Connection, ours: bool) -> u64 {
        let told = connection.stats();
        if ours { told.frame_rx.acks + told.frame_rx.path_acks } else { told.udp_rx.datagrams }
    }

    fn now(connection: &Connection, ours: bool) -> Self {
        Self { count: Self::count(connection, ours), last: Instant::now(), awake: true }
    }
}

/// Counts a stream of a connection while it is there.
#[derive(Debug)]
struct Use(Arc<Line>);

impl Use {
    fn new(line: &Arc<Line>) -> Self {
        line.streams.fetch_add(1, Ordering::Relaxed);
        Self(line.clone())
    }
}

impl Drop for Use {
    fn drop(&mut self) {
        *locked(&self.0.used) = Instant::now();
        self.0.streams.fetch_sub(1, Ordering::Relaxed);
    }
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Line {
    fn is_open(&self) -> bool {
        self.connection.close_reason().is_none()
    }

    /// Why it ended. What it was dialled from is let go after it, and then
    /// iroh tells of that end instead of what the other side said.
    fn why(&self) -> Option<Why> {
        let told = self.connection.close_reason();
        self.ended.get().cloned().or_else(|| told.map(|why| (&why).into()))
    }

    fn is_fresh(&self) -> bool {
        let heard = locked(&self.heard);
        self.is_open() && heard.awake && heard.last.elapsed() < self.clock.fresh()
    }

    /// Waits until nothing was heard for so long that it is taken for dead.
    async fn stale(&self) {
        while self.is_fresh() {
            sleep(BEAT / 4).await;
        }
    }

    /// Opens a stream and says what it is for. It stands as soon as the other
    /// side said something.
    async fn begin(&self, channel: u8, opening: &[u8], packed: bool) -> Result<(Giver, Taker), Why> {
        let (to, from) = self.connection.open_bi().await.map_err(|why| self.why().unwrap_or_else(|| (&why).into()))?;
        let (mut giver, mut taker) = (Giver::new(to, channel, false), Taker::new(from, packed));
        let mut begun = preface(channel, packed);
        begun.extend_from_slice(opening);
        let said = async {
            giver.give(&begun).await?;
            taker.ready().await
        };
        match said.await {
            Ok(()) => Ok((giver, taker)),
            Err(why) => Err(match self.why() {
                Some(why) => why,
                None if why.kind() == std::io::ErrorKind::PermissionDenied => Why::Refused,
                None => Why::Other(why.to_string()),
            }),
        }
    }

    /// Whether the other side answers on it now.
    async fn answers(&self) -> bool {
        let answered = self.begin(channel::LATENCY, &[], false).await.is_ok();
        if answered {
            *locked(&self.heard) = Heard::now(&self.connection, self.ours);
        }
        answered
    }

    fn listen(&self) {
        if Heard::count(&self.connection, self.ours) != locked(&self.heard).count {
            *locked(&self.heard) = Heard::now(&self.connection, self.ours);
        }
    }

    /// The address there that it goes to.
    fn at(&self) -> Option<SocketAddr> {
        let paths = self.connection.paths();
        paths.iter().find(|path| path.is_selected()).and_then(|path| match path.remote_addr() {
            TransportAddr::Ip(at) => Some(*at),
            _ => None,
        })
    }

    fn replaced(&self) {
        self.connection.close(VarInt::from_u32(REPLACED), b"replaced");
    }

    fn by(&self) -> (String, Duration) {
        let paths = self.connection.paths();
        let taken = paths.iter().find(|path| path.is_selected()).or_else(|| paths.iter().next());
        taken.map_or((String::new(), Duration::MAX), |path| {
            let by = match path.remote_addr() {
                TransportAddr::Ip(at) => at.to_string(),
                TransportAddr::Relay(url) => url.to_string(),
                _ => String::new(),
            };
            (by, path.rtt())
        })
    }
}

/// Where each other side was last known to be. iroh asks while it has no way,
/// and hears what is learnt meanwhile.
#[derive(Debug, Default)]
struct Known(Mutex<HashMap<EndpointId, Kept>>);

#[derive(Debug)]
struct Kept {
    way: Way,
    asks: Vec<UnboundedSender<Places>>,
}

/// Where a side may be found.
type Places = (Vec<SocketAddr>, Option<RelayUrl>);

impl Known {
    fn learn(&self, way: &Way) {
        let mut all = locked(&self.0);
        let kept = all.entry(way.id).or_insert_with(|| Kept { way: Way::new(way.id), asks: Vec::new() });
        let new: Vec<_> = way.at.iter().filter(|at| !kept.way.at.contains(at)).copied().collect();
        let mut newest = way.clone();
        newest.learn(&kept.way);
        kept.way = newest;
        kept.asks.retain(|ask| !ask.is_closed() && (new.is_empty() || ask.send((new.clone(), None)).is_ok()));
    }

    fn way(&self, id: EndpointId) -> Way {
        locked(&self.0).get(&id).map_or_else(|| Way::new(id), |kept| kept.way.clone())
    }
}

impl AddressLookup for Known {
    fn resolve(&self, id: EndpointId) -> Option<BoxStream<Result<Item, LookupError>>> {
        let (tell, told) = unbounded_channel::<Places>();
        let names = {
            let mut all = locked(&self.0);
            let kept = all.get_mut(&id)?;
            let _ = tell.send((kept.way.at.clone(), kept.way.relay.clone()));
            kept.asks.push(tell.clone());
            kept.way.names.clone()
        };
        for name in names {
            let tell = tell.clone();
            tokio::spawn(async move {
                let at = resolved(name).await;
                if !at.is_empty() {
                    let _ = tell.send((at, None));
                }
            });
        }
        let until = Instant::now() + LISTENS;
        Some(Box::pin(n0_future::stream::unfold(told, move |mut told| async move {
            let (at, relay) = timeout_at(until, told.recv()).await.ok()??;
            let info = EndpointInfo::new(id).with_ip_addrs(at);
            let info = relay.into_iter().fold(info, EndpointInfo::with_relay_url);
            Some((Ok(Item::new(info, "moonship", None)), told))
        })))
    }
}

/// The addresses of a name, as every program of this system finds them.
async fn resolved(name: Name) -> Vec<SocketAddr> {
    let found = tokio::net::lookup_host(name).await;
    found.map(|all| all.take(8).collect()).unwrap_or_default()
}

fn transport(serves: bool, clock: Clock) -> QuicTransportConfig {
    let count = |count: u32| VarInt::from_u32(count);
    QuicTransportConfig::builder()
        .congestion_controller_factory(Arc::new(Pace::default()))
        .default_path_keep_alive_interval(clock.beat())
        .default_path_max_idle_timeout(clock.gone())
        // Room for what is on its way on a fast line of 100 ms.
        .stream_receive_window(count(4 << 20))
        .receive_window(count(16 << 20))
        .send_window(8 << 20)
        .max_concurrent_bidi_streams(count(if serves { STREAMS } else { 0 }))
        .max_concurrent_uni_streams(count(0))
        .build()
}

impl Base {
    async fn begin(settings: &Settings, known: &Arc<Known>, serves: bool) -> Result<Self, String> {
        let choice = Arc::new(Choice::default());
        let build = |port: u16| {
            let (four, six) = match settings.alone {
                true => (IpAddr::V4(Ipv4Addr::LOCALHOST), None),
                false => (IpAddr::V4(Ipv4Addr::UNSPECIFIED), Some(IpAddr::V6(Ipv6Addr::UNSPECIFIED))),
            };
            let mut plan = Endpoint::builder(presets::Minimal)
                .secret_key(settings.secret.clone())
                .alpns([Clock::Quick, Clock::Quiet].map(|clock| clock.language().to_vec()).to_vec())
                .relay_mode(RelayMode::Custom(settings.relay.clone().into_iter().collect::<RelayMap>()))
                .transport_config(transport(serves, Clock::Quick))
                .address_lookup(known.clone())
                .path_selector(choice.clone())
                .dns_resolver(DnsResolver::custom(Names))
                .net_report_config(NetReportConfig::minimal())
                .clear_ip_transports()
                .bind_addr((four, port))
                .map_err(|why| why.to_string())?;
            if let Some(six) = six {
                // There are systems without it.
                let may = BindOpts::default().set_is_required(false);
                plan = plan.bind_addr_with_opts((six, port), may).map_err(|why| why.to_string())?;
            }
            Ok::<_, String>(plan)
        };
        let until = Instant::now() + LETS_GO;
        let endpoint = loop {
            match build(settings.port)?.bind().await {
                Ok(endpoint) => break endpoint,
                Err(why) if settings.port == 0 => return Err(why.to_string()),
                Err(_) if Instant::now() < until => sleep(LETS_GO / 20).await,
                Err(_) => break build(0)?.bind().await.map_err(|why| why.to_string())?,
            }
        };
        Ok(Self { endpoint, choice })
    }

    fn port(&self) -> u16 {
        let all = self.endpoint.bound_sockets();
        all.iter().find(|at| at.is_ipv4()).or(all.first()).map_or(0, SocketAddr::port)
    }

    /// Says to every other side that it is gone.
    async fn end(&self) {
        let _ = timeout(Duration::from_secs(3), self.endpoint.close()).await;
    }

    /// Has its choice know what each other side has said of its addresses
    /// until now: `lines` are the connections from here to one of them.
    fn looks<'a>(&self, lines: impl Iterator<Item = &'a Arc<Line>>) {
        let (mut taken, mut left) = (None, 0);
        for line in lines {
            left += line.connection.paths().iter().map(|path| path.stats().frame_rx.remove_address).sum::<u64>();
            taken = line.at().or(taken);
        }
        if let Some(at) = taken {
            self.choice.saw(at, left);
        }
    }
}

impl Road {
    pub async fn begin(settings: Settings, serves: Option<Arc<dyn Serves>>) -> Result<Self, String> {
        let known = Arc::new(Known::default());
        let base = Base::begin(&settings, &known, serves.is_some()).await?;
        let relays = Mutex::new(settings.relay.clone().into_iter().collect());
        let knocks = Arc::new(Semaphore::new(KNOCKS));
        let router = settings.mapper.then(|| Router::begin(base.endpoint.clone(), base.port()));
        let road = Self(Arc::new(Inner { settings, base, known, peers: Mutex::default(), serves, relays, knocks, router }), Clock::Quick);
        if road.0.serves.is_some() {
            tokio::spawn(road.clone().doors());
        }
        tokio::spawn(watch(Arc::downgrade(&road.0)));
        Ok(road)
    }

    pub fn id(&self) -> EndpointId {
        self.0.base.endpoint.id()
    }

    /// The same side, for whoever only listens: what is dialled by this one
    /// lets the device sleep, and has a connection of its own.
    pub fn quietly(&self) -> Self {
        self.with(Clock::Quiet)
    }

    fn with(&self, clock: Clock) -> Self {
        Self(self.0.clone(), clock)
    }

    /// The port that others find this side on.
    pub fn port(&self) -> u16 {
        self.0.base.port()
    }

    #[cfg(test)]
    pub(crate) fn endpoint(&self) -> Endpoint {
        self.0.base.endpoint.clone()
    }

    /// Where this side can be found: the addresses of its networks, what the
    /// router opened, and the relay. They come a moment after its beginning.
    pub async fn way(&self) -> Way {
        let mut told = self.0.base.endpoint.watch_addr();
        let until = Instant::now() + Duration::from_secs(1);
        let mut now = told.get();
        while now.ip_addrs().next().is_none() {
            match timeout_at(until, told.updated()).await {
                Ok(Ok(newer)) => now = newer,
                _ => break,
            }
        }
        let mut way = Way::new(self.id());
        way.relay = now.relay_urls().next().cloned();
        // Read again, by which what leads nowhere elsewhere is left out.
        way.at = now.ip_addrs().copied().collect();
        Way::read(&way.json()).unwrap_or(way)
    }

    /// Opens a stream there and says what it is for. It stands as soon as the
    /// other side said something, which `Taker` reads first. It has `within`
    /// to be reached, and from then on `answers` to say something.
    pub async fn open(
        &self,
        way: &Way,
        channel: u8,
        opening: &[u8],
        pack: Pack,
        within: Duration,
        answers: Duration,
    ) -> Result<Stream, Why> {
        if way.id == self.id() {
            return Err(Why::Other("it is this one itself".into()));
        }
        self.learns(way);
        if let Some(relay) = &way.relay {
            self.goes_over(relay).await;
        }
        let mut last = Why::Silent;
        // Twice: one that stood may just have ended.
        for _ in 0..2 {
            let line = Use::new(&timeout(within, self.line(way.id)).await.map_err(|_| Why::Silent)??);
            let line = Arc::new(line);
            let packed = match pack {
                Pack::Always => true,
                Pack::Never => false,
                Pack::Far => line.0.by().1 >= FAR,
            };
            let opened = tokio::select! {
                opened = timeout(answers, line.0.begin(channel, opening, packed)) => {
                    // The connection stands, and this stream is not answered.
                    opened.map_err(|_| Why::Silent)?
                }
                () = line.0.stale() => match line.0.why() {
                    // It ended while it was asked, and may have said why.
                    Some(why) => Err(why),
                    None => continue,
                },
            };
            match opened {
                Ok((giver, taker)) => return Ok(Stream { giver, taker, channel, line }),
                Err(why) => last = why,
            }
            if last == Why::Refused || line.0.connection.close_reason().is_none() {
                break;
            }
        }
        Err(last)
    }

    /// Another side may be found here as well: whoever is looking for it hears
    /// of it at once.
    pub fn learns(&self, way: &Way) {
        self.0.known.learn(way);
    }

    /// Another side is reached over a relay only by who is there, too.
    async fn goes_over(&self, relay: &RelayUrl) {
        {
            let mut relays = locked(&self.0.relays);
            if relays.contains(relay) {
                return;
            }
            relays.push(relay.clone());
        }
        self.0.base.endpoint.insert_relay(relay.clone(), Arc::new(RelayConfig::from(relay.clone()))).await;
    }

    /// The connection there that is alive, or a new one.
    async fn line(&self, id: EndpointId) -> Result<Arc<Line>, Why> {
        let peer = self.peer(id);
        if let Some(line) = peer.fresh() {
            return Ok(line);
        }
        let _alone = peer.dials.lock().await;
        if let Some(line) = peer.fresh() {
            return Ok(line);
        }
        self.dial(&peer, id).await
    }

    /// A new connection, for whoever holds `Peer::dials`.
    async fn dial(&self, peer: &Peer, id: EndpointId) -> Result<Arc<Line>, Why> {
        let Some(former) = peer.open() else { return self.dialled(id).await };
        // One that may still be alive is asked at the same time, so that what
        // runs on it goes on where only this device was asleep for a moment.
        let answers = async {
            if !former.answers().await {
                std::future::pending().await
            }
        };
        let mut answers = std::pin::pin!(answers);
        let line = tokio::select! {
            () = &mut answers => return Ok(former.clone()),
            line = self.dialled(id) => line?,
        };
        // On a line that loses packets the answer may just be late.
        if timeout(line.by().1.min(BEAT / 4) * 2, answers).await.is_ok() {
            line.replaced();
            return Ok(former.clone());
        }
        for former in locked(&peer.lines).iter().filter(|former| former.ours && !Arc::ptr_eq(former, &line)) {
            former.replaced();
        }
        Ok(line)
    }

    async fn dialled(&self, id: EndpointId) -> Result<Arc<Line>, Why> {
        let way = self.0.known.way(id);
        if way.at.is_empty() && way.names.is_empty() && way.relay.is_none() {
            return Err(Why::Nowhere);
        }
        // As long as an endpoint has a connection there, dead or not, iroh
        // sends the first packets of another one where that went, and nowhere
        // else. From one of its own it goes to every address that is known.
        let mut own = None;
        let all = [Clock::Quick, Clock::Quiet].map(|clock| self.with(clock).peer(id));
        if !all.iter().all(|peer| peer.is_free()) {
            if way.relay.is_none() {
                let plain = Settings { port: 0, mapper: false, ..self.0.settings.clone() };
                own = Some(Base::begin(&plain, &self.0.known, self.0.serves.is_some()).await.map_err(Why::Other)?);
            } else {
                // A relay knows one endpoint by each key.
                all.iter().for_each(|peer| peer.clear());
                sleep(SEES).await;
            }
        }
        let from = own.as_ref().unwrap_or(&self.0.base);
        let by = ConnectOptions::new().with_transport_config(transport(self.0.serves.is_some(), self.1));
        let connects = async { Ok::<_, ConnectError>(from.endpoint.connect_with_opts(way.address(), self.1.language(), by).await?.await?) };
        let connection = connects.await.map_err(undialled)?;
        Ok(self.keep(connection, true, own))
    }

    /// Looks after a connection of ours on which nothing is heard while
    /// streams are open: whoever uses them is told that they are over as soon
    /// as the other side is reached by another one, and begins them anew.
    async fn mend(self, line: Arc<Line>) {
        let road = self.with(line.clock);
        let peer = road.peer(line.connection.remote_id());
        // Somebody is about it already.
        let Ok(_alone) = peer.dials.try_lock() else { return };
        if peer.fresh().is_none() {
            // Where nothing answers the network may be away, and it stays.
            let _ = timeout(BESIDE, road.dial(&peer, line.connection.remote_id())).await;
        } else if timeout(BEAT * 2, line.answers()).await != Ok(true) && !line.is_fresh() {
            line.replaced();
        }
    }

    fn peer(&self, id: EndpointId) -> Arc<Peer> {
        locked(&self.0.peers).entry((id, self.1)).or_default().clone()
    }

    /// Keeps a connection, dialled from here or come in, until it ends, and
    /// what it was dialled from.
    fn keep(&self, connection: Connection, ours: bool, own: Option<Base>) -> Arc<Line> {
        let line = Arc::new(Line {
            heard: Mutex::new(Heard::now(&connection, ours)),
            clock: Clock::of(&connection),
            connection,
            ours,
            own,
            asks: Notify::new(),
            out: Notify::new(),
            streams: AtomicUsize::new(0),
            used: Mutex::new(Instant::now()),
            ended: OnceLock::new(),
        });
        let peer = self.with(line.clock).peer(line.connection.remote_id());
        let mut lines = locked(&peer.lines);
        // Another one that came in says that the one before is dead, but where
        // something is heard on it.
        for before in lines.iter().filter(|before| !ours && !before.ours && !before.is_fresh()) {
            before.replaced();
        }
        lines.push(line.clone());
        drop(lines);
        if ours {
            tokio::spawn(self.clone().follows(line.clone()));
        }
        let (road, kept) = (self.clone(), line.clone());
        tokio::spawn(async move {
            match road.0.serves.clone() {
                Some(serves) => road.take(&kept, serves).await,
                None => drop(kept.connection.closed().await),
            }
            if let Some(why) = kept.connection.close_reason() {
                let _ = kept.ended.set((&why).into());
            }
            locked(&peer.lines).retain(|line| !Arc::ptr_eq(line, &kept));
            match &kept.own {
                Some(own) => own.end().await,
                None => *locked(&peer.ended) = Some(Instant::now()),
            }
        });
        line
    }

    /// Hears from the other side where it is found, as long as the connection
    /// lasts, and asks it over the same stream whether it hears this one.
    async fn follows(self, line: Arc<Line>) {
        let Ok((mut giver, mut taker)) = line.begin(channel::WAY, &[], false).await else { return };
        let mut answer = [0];
        if taker.exactly(&mut answer).await.is_err() || answer != [1] {
            return;
        }
        let asks = async {
            loop {
                line.asks.notified().await;
                if giver.give(&[0]).await.is_err() {
                    return;
                }
            }
        };
        let hears = async {
            let mut before = Vec::new();
            while let Ok(told) = taker.message(OPENING).await {
                let told = serde_json::from_slice(&told).ok().and_then(|told| Way::read(&told));
                let Some(way) = told.filter(|way| way.id == line.connection.remote_id()) else { return };
                self.learns(&way);
                let (at, (_, takes)) = (line.at(), line.by());
                let left = at.is_some_and(|at| before.contains(&at) && !way.at.contains(&at));
                before = way.at;
                // It has left the address that the connection goes to, which
                // goes over to another one by itself, as a rule.
                if left {
                    sleep(takes.min(BEAT / 4) * 4 + SEES).await;
                    if line.at() == at {
                        locked(&line.heard).awake = false;
                        tokio::spawn(self.clone().mend(line.clone()));
                    }
                }
            }
        };
        tokio::select! {
            () = asks => {}
            () = hears => {}
        }
    }

    /// Tells the other side where this one is found, now and whenever that is
    /// another place.
    async fn tells(&self, giver: &mut Giver) -> std::io::Result<()> {
        let mut found = self.0.base.endpoint.watch_addr();
        giver.give(&[1]).await?;
        loop {
            giver.give(&framed(self.way().await.json().to_string().as_bytes())).await?;
            found.updated().await.map_err(std::io::Error::other)?;
        }
    }

    /// Lets in whoever may, and nobody else.
    async fn doors(self) {
        let quiet = self.0.base.endpoint.create_server_config_builder(vec![Clock::Quiet.language().to_vec()]);
        let quiet = Arc::new(quiet.set_transport_config(transport(true, Clock::Quiet)).build());
        while let Some(incoming) = self.0.base.endpoint.accept().await {
            let knocks = &self.0.knocks;
            if KNOCKS - knocks.available_permits() >= CROWD && !incoming.remote_addr_validated() {
                let _ = incoming.retry();
                continue;
            }
            let Ok(knock) = knocks.clone().try_acquire_owned() else {
                // It asks again by itself.
                incoming.ignore();
                continue;
            };
            let (road, quiet) = (self.clone(), quiet.clone());
            tokio::spawn(async move {
                let comes = timeout(Duration::from_secs(5), let_in(incoming, quiet)).await;
                drop(knock);
                let Ok(Some(connection)) = comes else { return };
                if road.0.serves.as_ref().is_some_and(|serves| serves.admits(connection.remote_id())) {
                    road.keep(connection, false, None);
                } else {
                    connection.close(VarInt::from_u32(REFUSED), b"refused");
                }
            });
        }
    }

    /// The streams that the other side opens, until the connection ends.
    async fn take(&self, line: &Arc<Line>, serves: Arc<dyn Serves>) {
        while let Ok((mut to, from)) = line.connection.accept_bi().await {
            // On one dialled from here, too: whoever may come in may come by it.
            if !serves.admits(line.connection.remote_id()) {
                let _ = to.reset(VarInt::from_u32(REFUSED));
                continue;
            }
            let (road, line, serves) = (self.clone(), Arc::new(Use::new(line)), serves.clone());
            tokio::spawn(async move {
                let its = line.clone();
                tokio::select! {
                    () = road.gives(to, from, line, serves) => {}
                    () = its.0.out.notified() => {}
                }
            });
        }
    }

    /// Does for a stream of the other side what that is for, to its end.
    async fn gives(&self, to: SendStream, from: RecvStream, line: Arc<Use>, serves: Arc<dyn Serves>) {
        let mut taker = Taker::new(from, false);
        let Ok(Ok((channel, packs))) = timeout(Duration::from_secs(5), taker.preface()).await else { return };
        let mut giver = Giver::new(to, channel, packs);
        if channel != channel::WAY {
            return serves.serve(Stream { giver, taker, channel, line }).await;
        }
        // What is asked is only whether it comes.
        let ends = async { while taker.take(&mut [0; 64]).await.is_ok_and(|count| count > 0) {} };
        tokio::select! {
            _ = self.tells(&mut giver) => {}
            () = ends => {}
        }
    }

    /// Ends all that those have open here who may not come in any longer. A
    /// connection that was dialled from here stands on, for what is open
    /// there. To be called again and again: a stream that just comes is ended
    /// the next time.
    pub fn sort_out(&self) {
        let Some(serves) = &self.0.serves else { return };
        for line in self.lines().iter().filter(|line| !serves.admits(line.connection.remote_id())) {
            if line.ours {
                line.out.notify_waiters();
            } else {
                line.connection.close(VarInt::from_u32(REFUSED), b"refused");
            }
        }
    }

    fn peers(&self) -> Vec<Arc<Peer>> {
        locked(&self.0.peers).values().cloned().collect()
    }

    fn lines(&self) -> Vec<Arc<Line>> {
        self.peers().iter().flat_map(|peer| locked(&peer.lines).clone()).collect()
    }

    fn looks(&self) {
        for peer in self.peers() {
            let lines = locked(&peer.lines).clone();
            self.0.base.looks(lines.iter().filter(|line| line.own.is_none()));
            for line in &lines {
                if let Some(own) = &line.own {
                    own.looks(std::iter::once(line));
                }
            }
        }
    }

    /// This device was asleep, or its app was: no connection is taken for
    /// alive until something is heard on it.
    pub fn woken(&self) {
        for line in self.lines() {
            let mut heard = locked(&line.heard);
            (heard.last, heard.awake) = (Instant::now(), false);
        }
    }

    /// The network of this device changed: ways are looked for at once.
    pub async fn moved(&self) {
        if let Some(router) = &self.0.router {
            router.again();
        }
        self.0.base.endpoint.network_change().await;
        for line in self.lines() {
            if let Some(own) = &line.own {
                own.endpoint.network_change().await;
            }
        }
    }

    /// Who is connected, for a person who asks.
    pub fn connected(&self) -> Value {
        let lines = self.lines();
        lines
            .iter()
            .filter(|line| line.is_open())
            .map(|line| {
                let (by, takes) = line.by();
                json!({
                    "id": line.connection.remote_id().to_string(),
                    "by": by,
                    "rtt": (takes != Duration::MAX).then_some(takes.as_secs_f64() * 1e3),
                    "ours": line.ours,
                    "heard": line.is_fresh(),
                    "streams": line.streams.load(Ordering::Relaxed),
                })
            })
            .collect()
    }

    /// Says to every other side that this one is gone.
    pub async fn close(&self) {
        let mut ends = JoinSet::new();
        for line in self.lines() {
            line.replaced();
            ends.spawn(async move {
                if let Some(own) = &line.own {
                    own.end().await;
                }
            });
        }
        let shuts = async {
            if let Some(router) = &self.0.router {
                router.end().await;
            }
        };
        tokio::join!(shuts, self.0.base.end(), async { while ends.join_next().await.is_some() {} });
    }
}

impl Peer {
    /// One that is alive: rather one dialled from here, and the newest.
    fn fresh(&self) -> Option<Arc<Line>> {
        let lines = locked(&self.lines);
        lines.iter().filter(|line| line.is_fresh()).max_by_key(|line| line.ours).cloned()
    }

    /// The last one dialled from here that has not ended.
    fn open(&self) -> Option<Arc<Line>> {
        locked(&self.lines).iter().rev().find(|line| line.ours && line.is_open()).cloned()
    }

    /// Whether `Inner::base` has no connection there.
    fn is_free(&self) -> bool {
        locked(&self.lines).iter().all(|line| line.own.is_some()) && locked(&self.ended).is_none_or(|ended| ended.elapsed() > SEES)
    }

    /// Ends those on which nothing is heard.
    fn clear(&self) {
        locked(&self.lines).iter().filter(|line| !line.is_fresh()).for_each(|line| line.replaced());
    }
}

/// Hears whether each connection is alive, lets those go that nobody uses,
/// and sees where this device was asleep: then no clock of a connection ran.
async fn watch(road: Weak<Inner>) {
    let mut last = SystemTime::now();
    loop {
        sleep(BEAT).await;
        let Some(road) = road.upgrade().map(|road| Road(road, Clock::Quick)) else { return };
        let now = SystemTime::now();
        // A phone that listens sleeps from one word to the next, and that is
        // no reason to doubt what it hears them by.
        let listens = road.lines().iter().any(|line| line.ours && line.clock == Clock::Quiet);
        let most = if listens { Clock::Quiet } else { Clock::Quick }.beat() * 4;
        let slept = now.duration_since(last).is_ok_and(|gone| gone > most);
        last = now;
        if slept {
            road.woken();
            let road = road.clone();
            tokio::spawn(async move { road.moved().await });
        }
        road.looks();
        for line in road.lines() {
            line.listen();
            if !line.ours {
                // Whoever dialled it came by another one since.
                let unheard = locked(&line.heard).last.elapsed() > line.clock.fresh() * 2;
                if unheard && road.with(line.clock).peer(line.connection.remote_id()).fresh().is_some() {
                    line.replaced();
                }
                continue;
            }
            if line.streams.load(Ordering::Relaxed) > 0 {
                if line.is_open() && !line.is_fresh() {
                    tokio::spawn(road.clone().mend(line));
                } else if locked(&line.heard).last.elapsed() > line.clock.asks() {
                    // Where nothing is sent there, nothing is said of it.
                    line.asks.notify_one();
                }
            } else if locked(&line.used).elapsed() > IDLE {
                line.connection.close(VarInt::from_u32(REPLACED), b"not in use");
            }
        }
    }
}

/// Who comes says in its first packet by which clock it speaks. Where that
/// cannot be read there, this side is as quick as ever.
async fn let_in(incoming: Incoming, quiet: Arc<ServerConfig>) -> Option<Connection> {
    let mut speaks = incoming.decrypt().and_then(|first| first.alpns()).into_iter().flatten();
    let listens = speaks.any(|one| one.is_ok_and(|one| one == Clock::Quiet.language()));
    let comes = if listens { incoming.accept_with(quiet) } else { incoming.accept() };
    comes.ok()?.await.ok()
}

/// The other side may end it before or after this one has heard that it
/// stands.
fn undialled(why: ConnectError) -> Why {
    match &why {
        ConnectError::Connection { source, .. }
        | ConnectError::Connecting { source: ConnectingError::ConnectionError { source, .. }, .. } => source.into(),
        _ => Why::Other(why.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Says that it is there, and nothing more.
    #[derive(Debug)]
    struct Silent;

    impl Serves for Silent {
        fn admits(&self, _: EndpointId) -> bool {
            true
        }

        fn serve(&self, mut stream: Stream) -> Pin<Box<dyn Future<Output = ()> + Send>> {
            Box::pin(async move {
                stream.giver.give(&[1]).await.unwrap();
                stream.lost().await;
            })
        }
    }

    async fn begins(byte: u8, serves: Option<Arc<dyn Serves>>) -> Road {
        let secret = SecretKey::from_bytes(&[byte; 32]);
        Road::begin(Settings { secret, port: 0, relay: None, mapper: false, alone: true }, serves).await.unwrap()
    }

    /// A computer, and where a phone finds it.
    async fn a_computer() -> (Road, Way) {
        let computer = begins(1, Some(Arc::new(Silent))).await;
        let way = Way { at: vec![([127, 0, 0, 1], computer.port()).into()], ..Way::new(computer.id()) };
        (computer, way)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_crowd_that_knocks_and_says_nothing_more_holds_little_and_keeps_nobody_out() {
        let (computer, way) = a_computer().await;
        // Whoever looks for the computer at this place is heard there no
        // further than by its first packets.
        let place = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let crowd = begins(3, None).await;
        let there = Way { at: vec![place.local_addr().unwrap()], ..way.clone() }.address();
        for _ in 0..CROWD * 4 {
            let (endpoint, there) = (crowd.0.base.endpoint.clone(), there.clone());
            tokio::spawn(async move { endpoint.connect(there, Clock::Quick.language()).await.is_ok() });
        }
        let (mut packet, mut count) = ([0; 2048], 0);
        while count < CROWD * 4 {
            let (size, from) = timeout(BEAT * 5, place.recv_from(&mut packet)).await.expect("nobody knocks").unwrap();
            if from != way.at[0] {
                place.send_to(&packet[..size], way.at[0]).await.unwrap();
                count += 1;
            }
        }
        sleep(BEAT / 4).await;
        assert_eq!(KNOCKS - computer.0.knocks.available_permits(), CROWD);
        let phone = begins(2, None).await;
        let comes = timeout(BEAT, phone.open(&way, 1, &[], Pack::Never, BEAT, BEAT)).await;
        assert!(matches!(comes, Ok(Ok(_))), "{comes:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_phone_that_only_listens_is_woken_seldom_over_a_connection_of_its_own() {
        let ((computer, way), phone) = (a_computer().await, begins(2, None).await);
        let within = BEAT * 5;
        let looks = phone.open(&way, 1, &[], Pack::Never, within, within).await.unwrap();
        let listens = phone.quietly().open(&way, 1, &[], Pack::Never, within, within).await.unwrap();
        for road in [&phone, &computer] {
            let clocks: Vec<_> = road.lines().iter().map(|line| line.clock).collect();
            assert!(clocks.len() == 2 && clocks.contains(&Clock::Quick) && clocks.contains(&Clock::Quiet), "{clocks:?}");
        }
        let heard = |stream: &Stream| stream.line.0.connection.stats().udp_rx.datagrams;
        // What a new connection has to say is said by then.
        sleep(BEAT * 2).await;
        let before = (heard(&looks), heard(&listens));
        sleep(BEAT * 9).await;
        let (quick, quiet) = (heard(&looks) - before.0, heard(&listens) - before.1);
        assert!(quick >= 8 && quiet >= 1 && quiet * 2 <= quick, "{quick} and {quiet}");
        assert!(looks.line.0.is_fresh() && listens.line.0.is_fresh(), "one of them was given up");
    }
}
