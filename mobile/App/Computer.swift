import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import Observation
import UserNotifications

enum ConnectionState: Equatable {
    case idle, dialing, online, suspended, login
    case verify(String)
    case stopped(String)
    case replaced
}

/// Recover from the first break immediately. An endpoint that repeatedly
/// accepts a login then closes before a full heartbeat must still back off.
struct ConnectionRetry {
    private(set) var failures = 0
    mutating func delay(
        liveFor: Duration?, outage: Duration? = nil, conserving: Bool = false, jitter: Int = Int.random(in: 0...100)
    ) -> Duration {
        if let liveFor, liveFor >= .seconds(1) { failures = 0 }
        let previous = failures
        failures = min(7, failures + 1)
        if previous == 0 && liveFor != nil { return .zero }
        var interval = 180 << min(6, previous)
        // The network can stay up while a service is temporarily unavailable.
        // A visible terminal can still recover its port for two minutes. Use
        // the shorter retry window on constrained paths and in Low Power Mode.
        if let outage {
            if outage < .seconds(8) {
                interval = min(interval, 460)
            } else if outage < .seconds(conserving ? 30 : 120) {
                interval = min(interval, 1500)
            }
        }
        return .milliseconds(min(8000, interval + jitter))
    }
}

/// By how many seconds a computer's clock is ahead of this phone's, as each
/// Sidebar tells it (0.24). What they differ by is kept while it is a second or
/// two more or less, which is the way there, not the clock.
///
/// One that waited, as while the phone slept, seems to be of a clock that is
/// less far ahead, by as long as it waited: all in the list would have been
/// written in just now. So less counts at once only of the first on a link,
/// which was asked for just then, or of a clock that was set back, and else
/// once it is told again a while later.
struct ClockAhead {
    /// None from a computer that does not tell it.
    private(set) var seconds: Double?
    /// What that clock said last, and none on a link that told nothing yet.
    private var last: UInt64?
    /// Since when it seems to be ahead by less, and by how much.
    private var less: (since: Date, by: Double)?

    /// A link begins.
    mutating func begin() { last = nil }

    mutating func take(_ clock: UInt64, at now: Date) -> Double? {
        guard clock > 0 else {
            self = Self()
            return nil
        }
        let ahead = Double(clock) - now.timeIntervalSince1970
        func near(_ other: Double?) -> Bool { other.map { abs(ahead - $0) <= 2 } ?? false }
        let asked = last.map { clock < $0 } ?? true
        let again = near(less?.by) && less.map { now.timeIntervalSince($0.since) > 60 } == true
        last = clock
        if near(seconds) {
            less = nil
        } else if asked || again || ahead > seconds ?? ahead {
            (seconds, less) = (ahead, nil)
        } else if !near(less?.by) {
            less = (now, ahead)
        }
        return seconds
    }
}

/// It is reached through another computer: over which, by what name, and what
/// its Moonship answers on.
struct Crossing: Sendable {
    let over: UUID
    let way: ThroughComputer
    let pipe: any BridgePipe
}

/// It is only reached through other computers, and none of them is here.
private struct NoWay: Error {}

/// It does not let this phone in, however often that is tried.
private struct TurnedAway: Error {}

/// The server can finish opening a terminal after the user selects another
/// tab. Keep that request separate from permission to focus its result.
@MainActor
struct TerminalOpening {
    private let id = UUID()
    private let host: Computer
    private let source: Terminal?
    let bridge: Bridge

    init?(on host: Computer, from source: Terminal?) {
        guard host.workspaceOpening == nil, host.canInteract, let bridge = host.bridge else { return nil }
        self.host = host
        self.source = source
        self.bridge = bridge
        host.workspaceOpening = id
        host.opens = nil
        host.opensBehind = false
        source?.pendingOpen = id
    }

    var current: Bool { host.bridge === bridge && host.workspaceOpening == id }
    var shouldSelect: Bool {
        current && host.canInteract && !host.opensBehind && (source == nil || source?.pendingOpen == id)
    }

    func finish() {
        if source?.pendingOpen == id { source?.pendingOpen = nil }
        if host.workspaceOpening == id { host.workspaceOpening = nil }
    }
}

@Observable @MainActor
final class Computer: Identifiable {
    let id: UUID
    var profile: Profile
    var state: ConnectionState = .idle
    var online: Bool { state == .online }
    private(set) var checking = false
    private(set) var connectionID = UUID()
    var canInteract: Bool { online && !checking && !background }
    /// Its work is in sight and the app in front.
    var inFront: Bool { showing && !background }
    /// It can be told how large a Terminal is here: also while its line has yet
    /// to prove that it still goes.
    var takesSizes: Bool { inFront && bridge?.ready == true }
    var allowsRoamingInput: Bool {
        !background && !userStopped && profile.usesMosh && (online || state == .suspended || state == .dialing)
    }
    var inBackground: Bool { background }
    var notice: String?
    var keeperLoss: (since: Date, mac: Bool)?
    var detail: String?
    /// The kind of the key it showed last, where it is known by none or by
    /// another: SSH's own name for it, as "ssh-ed25519".
    var offeredKind = ""
    var latency: Double?
    var address = ""
    var layout = Sidebar()
    /// How many seconds this computer's clock is ahead of this phone's, as
    /// its Sidebars told (0.24): none from a computer of before.
    private(set) var clockOffset: Double?
    @ObservationIgnored private var clockAhead = ClockAhead()
    let projects = Projects()
    let conversations = ComputerConversations()
    @ObservationIgnored private(set) lazy var sleeping = SleepBook(self)
    @ObservationIgnored private(set) lazy var joins = Joins(self)
    let unsent = UnsentMessages()
    /// The files of it that were opened on this device.
    @ObservationIgnored var opened = OpenedFiles()
    /// What the column beside the work shows: one thing for every computer, as
    /// a person left it.
    var inspectorTool: InspectorTool {
        get { Preferences.shared.tool }
        set { Preferences.shared.tool = newValue }
    }
    /// The file whose changes were asked for, where the column shows them.
    var diffAsked = DiffAsked()
    /// What of About was asked for, where the column shows it.
    var aboutAsked = AboutAsked()
    /// And of which repository the pull request.
    var pullAsked = PullAsked()
    var facts = [TerminalID: Facts]()
    var terminals = [TerminalID: Terminal]()
    /// A Sidebar of this computer carried `talks` while the app runs: it
    /// follows conversations, and never takes one over without being asked.
    @ObservationIgnored var followsConversations = false
    var selected: TerminalID?
    /// The chat whose field has the caret: with two beside each other it need not be the selected one.
    private(set) var writtenIn: TerminalID?
    private var documentID: UUID?
    var activeDocument: ProjectDraft? {
        guard let documentID else { return nil }
        return selectedTerminal?.projectDrafts.first { $0.id == documentID }
    }
    var zoomed = false
    var roomForPanes = true
    var fullScreen = false
    var fixedDivision = false
    var expanded = false
    var providers = [String]()
    /// What the plan behind each profile had left when last read, by the
    /// profile's id: shown at once the next time, while it is asked again.
    var plans = [String: PlanReading]()
    /// The profiles whose plans are being asked now.
    var askingPlans = Set<String>()
    /// Whether this computer's list takes the kinds the phone names (0.31);
    /// nil until asked.
    var listNamesKinds: Bool?
    /// Its notifications as last read, for their page and its tab's badge.
    let inbox = InboxBook()
    /// Each agent's models as this computer last listed them, by agent.
    var modelLists = [String: [ModelChoice]]()
    /// The agents that listed no models when last asked.
    var listedNone = Set<String>()
    /// The questions for an agent's models that are under way.
    @ObservationIgnored var askingModels = [String: Task<Void, Never>]()
    var errorCount = 0
    var health = ConnectionHealth()
    var firstScreenMs: Int?
    var authenticatedMs: Int?
    private(set) var firstGridMs: Int?
    private(set) var lastRecoveryMs: Int?
    private(set) var roundTrips = TimingSamples()
    @ObservationIgnored private var waitingForGrid: TerminalID?
    @ObservationIgnored private var lostAt: (id: TerminalID, time: ContinuousClock.Instant)?
    let standby = Standby()
    var visible: [TerminalID] = []
    var ssh: SSHSession?
    private(set) var directDestination: DirectDestination?
    private var directFiles: DirectFileSession?
    /// It is reached through another computer now, and how.
    private(set) var crossing: Crossing?
    private var crossingFiles: ThroughFiles?
    var fileSession: (any FileSession)? {
        #if DEBUG && targetEnvironment(simulator)
            if let testFiles { return testFiles }
        #endif
        if let directFiles { return directFiles }
        if let crossingFiles { return crossingFiles }
        return ssh
    }
    var transportName: String {
        guard directDestination != nil else { return profile.usesMosh ? "Mosh" : "SSH" }
        return overRelay ? "Relay · QUIC" : "Direct · QUIC"
    }
    /// A relay hands on what this phone and the computer say to each other: no
    /// way leads from the one to the other yet.
    var overRelay: Bool {
        guard directDestination?.byRoad == true, let id = profile.link?.id else { return false }
        return PhoneRoad.shared.ways()[id]?.hasPrefix("http") == true
    }
    /// The road found it nowhere the last time, on the network that this phone
    /// is on: a sign-in does not wait for it as long.
    @ObservationIgnored private var roadSilent = false
    /// What it says of this phone and of its other computers.
    let neighbours = Neighbours()
    /// It does not let this phone in any more: the phone was removed there, or
    /// its time is over. It is still tried now and then.
    private(set) var turnedAway = false
    /// It no longer knows this phone: a person decides whether it is to.
    var forgot: Bool { online ? crossing == nil && neighbours.forgot : turnedAway }
    /// Its Moonship is being updated, or was a moment ago (`Updates`).
    var renews = false
    /// It is away for some seconds by that, and comes back by itself.
    var updating: Bool { renews && ComputerStand.away(state) }
    /// It is on its way: nobody has to connect it.
    var returns: Bool { state == .dialing || updating }
    /// How often it was tried in vain since it was there, or since a person
    /// or the system had it tried anew.
    private(set) var misses = 0
    @ObservationIgnored private var auxiliary: Task<Void, Never>?
    @ObservationIgnored private var toolsEndpoint: Endpoint?
    @ObservationIgnored private var toolsRetry = StandbyRetry()
    @ObservationIgnored private var upgrading: Task<Void, Never>?
    // Scoped to the current sign-in attempt, including host-key confirmation.
    // Never persist a request or send it from a different scene.
    @ObservationIgnored var requestDirect = false
    @ObservationIgnored private var enrollment: Task<Void, Never>?
    @ObservationIgnored private var directRetry = DirectRetry()
    var bridge: Bridge?
    var workspaceOpening: UUID?
    /// The workspace that is, where its row was pressed.
    @ObservationIgnored var opens: String?
    /// New work came in front of what is still opening, or something was
    /// done on its page since: what opens stays behind that.
    @ObservationIgnored var opensBehind = false
    /// The profiles of its browser, and what the pages of all of them share,
    /// whichever Terminal they are beside.
    @ObservationIgnored private(set) lazy var pageProfiles = PageProfiles(of: id)
    @ObservationIgnored private(set) lazy var pageHome = makePageHome()
    @ObservationIgnored var reaching: (connection: UUID, able: Bool)?
    /// What it has of simulators and emulators, once it has said so.
    var devices: DeviceGlance?
    /// The one of them that this phone looked at last.
    @ObservationIgnored var deviceInFront: Device.ID?
    @ObservationIgnored var deviceSaid: (connection: UUID, able: Bool)?
    @ObservationIgnored private lazy var standaloneBrowser = Browser { [weak self] in
        self?.pageHome
    } profile: { [weak self] in
        self?.pageProfile(beside: nil)
    }
    var browser: Browser { selectedTerminal?.browser ?? standaloneBrowser }
    var browsers: [Browser] { [standaloneBrowser] + terminals.values.map(\.browser) }

    var shells = ShellLayout()
    @ObservationIgnored var lookup: ((UUID) -> Computer?)?
    @ObservationIgnored var changed: (() -> Void)?
    /// It is connected, by itself: what is reached through it can go on.
    @ObservationIgnored var arrived: (() -> Void)?
    /// A person let go of it: what is reached through it goes with it.
    @ObservationIgnored var left: (() -> Void)?
    @ObservationIgnored var onSelect: (() -> Void)?
    /// Terminals have left, with the one that was in front until then.
    @ObservationIgnored var onLeave: (([Terminal], TerminalID?) -> Void)?
    /// Another list is here, with what was on its way in the one before.
    @ObservationIgnored var onListed: (([ComingProject]) -> Void)?
    /// Whether nothing of its window lies over the session in front.
    @ObservationIgnored var inSight: (() -> Bool)?
    @ObservationIgnored var onStatus: ((Facts) -> Void)?
    /// A tab is still there, though it was asked to close.
    @ObservationIgnored var onUnclosed: ((String) -> Void)?
    /// The tabs asked to close whose answer the connection broke before.
    @ObservationIgnored var unanswered = [Terminal]()
    /// What would be alerted as an error waits for the next Sidebar answer,
    /// which tells whether it is a plan's stop (0.29).
    @ObservationIgnored let heldAlerts = HeldAlerts()
    #if DEBUG && targetEnvironment(simulator)
        @ObservationIgnored var testFrame: ((Terminal) -> Void)?
        /// Stands in for the files of a computer that a test made.
        @ObservationIgnored var testFiles: (any FileSession)?
        /// The lab's computer takes keys alone: the words that stand for one.
        static var testPassword: (words: String, key: Credential)?

        /// As if it had been tried in vain.
        func missed() { (crossing, state, misses) = (nil, .suspended, 2) }
        /// As if it were reached through `hop`, which gives it to this phone.
        func crossed(over hop: Computer) {
            guard let passage = ScriptedNetwork.passage, let phone = ThisPhone.shared.id,
                let installation = profile.installation,
                let name = profile.ways.first(where: { $0.over == hop.id })?.name,
                let way = try? ThroughComputer(name, installation: installation, over: passage, phone: phone)
            else { return }
            (crossing, state) = (Crossing(over: hop.id, way: way, pipe: ScriptedNetwork.StillPipe()), .online)
        }
        /// It leads to `other`, which stands then as its script says of it.
        private func leads(to other: Computer) {
            let row = neighbours.script?.rows.first { $0.installation == other.profile.installation }
            other.state = .dialing
            Task { [weak self, weak other] in
                try? await Task.sleep(for: .milliseconds(600))
                guard let self, let other, other.state == .dialing else { return }
                if row?.state == "online" { other.crossed(over: self) } else { other.missed() }
            }
        }
        /// As if it did not let this phone in any more.
        func turnAway() { (state, turnedAway) = (.suspended, true) }
    #endif
    @ObservationIgnored private var link: Task<Void, Never>?
    @ObservationIgnored private var generation = UUID()
    @ObservationIgnored private var temporaryCredential: Credential?
    /// What it was signed in with last, where that is not kept.
    var login: Credential? { temporaryCredential }
    /// Its sign-in is kept on this phone.
    var keepsLogin: Bool { ((try? Vault.read(Credential.self, profile.key)) ?? nil) != nil }
    @ObservationIgnored private var pendingStorage: Bool?
    @ObservationIgnored private var userStopped = false
    @ObservationIgnored var constrainedPath = false {
        didSet { bridge?.conserving = constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled }
    }
    private var background = false
    @ObservationIgnored private var started: ContinuousClock.Instant?
    @ObservationIgnored private var seenSidebar = false
    @ObservationIgnored private var liveSince: ContinuousClock.Instant?
    @ObservationIgnored private var pendingShells = false
    @ObservationIgnored private var earlyScreen: Terminal?
    @ObservationIgnored private var healthCheck: Task<Void, Never>?
    @ObservationIgnored private var checkingSince: ContinuousClock.Instant?
    @ObservationIgnored private var activeProbe: Task<Void, Never>?
    @ObservationIgnored private var focusedTerminal: TerminalID?
    /// The Terminals of which its computer was told that they were looked at,
    /// for as long as it still has them as new.
    @ObservationIgnored private var toldSeen = Set<TerminalID>()
    /// Those that a person marked as unread here (`ListUnread`).
    @ObservationIgnored private var keptUnread: Set<TerminalID>?
    var markedUnread: Set<TerminalID> {
        get {
            access(keyPath: \.markedUnread)
            if let keptUnread { return keptUnread }
            let kept = ListUnread.read(self)
            keptUnread = kept
            return kept
        }
        set { withMutation(keyPath: \.markedUnread) { keptUnread = newValue } }
    }
    @ObservationIgnored private var selectionCheck: Task<Void, Never>?
    @ObservationIgnored private var recent: [TerminalID] = []
    @ObservationIgnored private var lastRoute = 0

    init(_ profile: Profile) {
        self.profile = profile
        id = profile.id
        selected = profile.selected
        letGo = Self.gone.contains(profile.id.uuidString)
        userStopped = letGo
        heldAlerts.tell = { [weak self] facts in self?.onStatus?(facts) }
    }

    var selectedTerminal: Terminal? { selected.flatMap { terminals[$0] } }
    /// A pane has the whole screen: no bar, no place and no clock beside it.
    var immersive: Bool { fullScreen && selectedTerminal != nil }
    // The window, not the last way the user entered a pane, determines
    // how many terminals can be presented. Keep the desktop tree intact.
    var canShowPanes: Bool { expanded && roomForPanes }
    var group: Pane? {
        guard let selected else { return nil }
        if canShowPanes && !fullScreen && !zoomed, let node = layout.mobileGroup(containing: selected) {
            return node
        }
        return .terminal(selected)
    }

    func presentPane(_ id: TerminalID, split: Bool) {
        guard terminals[id] != nil else { return }
        if canShowPanes {
            if split { fullScreen = false }
            if !fullScreen {
                zoomed = !split && (layout.mobileGroup(containing: id)?.ids.count ?? 0) > 1
            }
        }
        select(id)
    }

    func toggleFullScreen(_ id: TerminalID) {
        guard terminals[id] != nil else { return }
        fullScreen.toggle()
        if selected == id {
            fitOnShow = true
            reconcile()
        } else {
            selectFromKeyboard(id)
        }
    }

    func togglePane(_ id: TerminalID) {
        guard canShowPanes, !fullScreen, let tree = layout.mobileGroup(containing: id), tree.ids.count > 1
        else {
            toggleFullScreen(id)
            return
        }
        presentPane(id, split: group?.ids != tree.ids)
    }

    func setStandby(_ enabled: Bool) {
        guard profile.supportsStandby, profile.usesStandby != enabled else { return }
        profile.standby = enabled ? true : nil
        if enabled { standby.retryIfUnavailable() }
        reconcile()
        changed?()
    }

    /// Its person disconnected it: it is out of the list, also once the app was
    /// closed, until they connect it again.
    private(set) var letGo: Bool {
        didSet {
            guard letGo != oldValue else { return }
            Self.gone = Self.gone.filter { $0 != id.uuidString } + (letGo ? [id.uuidString] : [])
        }
    }
    private static let goneKey = "let-go"
    private static var gone: [String] {
        get { UserDefaults.standard.stringArray(forKey: goneKey) ?? [] }
        set { UserDefaults.standard.set(newValue.isEmpty ? nil : newValue, forKey: goneKey) }
    }

    /// As its page's Disconnect does.
    func leave() {
        disconnect()
        letGo = true
    }

    /// Nothing of it is kept on this device any more.
    static func forget(_ id: UUID) { gone.removeAll { $0 == id.uuidString } }

    func connect(credential: Credential? = nil, remember: Bool = false) {
        disconnect(permanent: false)
        userStopped = false
        letGo = false
        if let credential {
            temporaryCredential = credential
            #if DEBUG && targetEnvironment(simulator)
                if case .password(let words) = credential, let known = Self.testPassword, known.words == words {
                    temporaryCredential = known.key
                }
            #endif
            pendingStorage = remember
        }
        #if DEBUG && targetEnvironment(simulator)
            if !profile.byItself, let hop, hop.neighbours.script != nil { return hop.leads(to: self) }
        #endif
        do {
            let login = try temporaryCredential ?? Vault.read(Credential.self, profile.key)
            guard login != nil || profile.activeDirect != nil || !profile.ways.isEmpty else {
                if profile.lapsed { (turnedAway, state) = (true, .suspended) } else { state = .login }
                return
            }
            let token = generation
            state = .dialing
            // Start dialing before layout of the first window occupies the
            // main actor. SSHSession connects on a concurrent executor.
            link = Task.immediate { [weak self] in await self?.run(login, token: token) }
        } catch { state = .stopped(error.localizedDescription) }
    }

    /// The person says that this key is the computer's: from now on it is
    /// known by it, and it is connected. Only the key it shows now can be
    /// meant, and only while it is known by none.
    func trust(_ key: String) {
        guard case .verify(let shown) = state, shown == key, profile.endpoint.fingerprints.isEmpty else { return }
        profile.endpoint.fingerprints = [key]
        // That it was asked is no failure of what comes now.
        detail = nil
        changed?()
        connect()
    }

    func connectionRoute() async throws -> SSHRoute {
        switch profile.route {
        case nil: return .direct
        case .proxy(let proxy): return .proxy(proxy)
        case .jump(let id):
            guard id != self.id, let hop = lookup?(id),
                !hop.profile.endpoint.fingerprints.isEmpty
            else {
                throw BridgeFailure.remote(String(localized: "Select a verified SSH jump host."))
            }
            let next: SSHRoute
            switch hop.profile.route {
            case nil: next = .direct
            case .proxy(let settings): next = .proxy(settings)
            case .jump:
                throw BridgeFailure.remote(String(localized: "The jump host cannot depend on another jump host."))
            }
            if let session = hop.ssh, session.active, hop.canInteract { return .jump(session) }
            let saved = hop.profile
            guard let login = try Vault.read(Credential.self, saved.key) else {
                throw BridgeFailure.remote(String(localized: "Sign in to your jump host first."))
            }
            do {
                let (session, _) = try await SSHSession.connect(routes: saved.routes, using: login, via: next)
                guard lookup?(id) === hop, hop.profile.endpoint == saved.endpoint else {
                    session.close()
                    throw BridgeFailure.disconnected
                }
                return .jump(session)
            } catch BridgeFailure.hostKey, BridgeFailure.authentication {
                throw BridgeFailure.remote(String(localized: "Verify the jump host and sign in to it first."))
            }
        }
    }

    // Read the addresses when opening a path. The phone can learn a
    // second address from a reviewed QR code during a live session.
    var connectionAddresses: [Endpoint] {
        let current = profile.routes
        return lastRoute == 1 && current.count == 2 ? current.reversed() : current
    }

    /// A Direct handover can finish before the parallel SSH probe.
    /// Carry its original deadline across the handover instead of making
    /// slow networks wait for a second channel open and timeout.
    private struct ToolsCheck {
        let session: SSHSession
        let reads: UInt64
        let deadline: ContinuousClock.Instant

        init(_ session: SSHSession, timeout: Int) {
            self.session = session
            reads = session.inboundGeneration
            deadline = .now + .milliseconds(timeout)
        }

        var progressed: Bool { session.active && session.inboundGeneration != reads }
    }

    /// What a connection begins on, whichever way it came.
    private enum Found: Sendable {
        case direct(DirectConnection)
        case login(SSHSession, Endpoint)
        case across(Crossing)

        func close() {
            switch self {
            case .direct(let direct): direct.pipe.close()
            case .login(let session, _): session.close()
            case .across(let crossing): crossing.pipe.close()
            }
        }
    }

    /// Its own address goes first. Where another computer that is here reaches
    /// it too, that way begins as soon as the first one has failed or has
    /// taken a moment, and the one that answers is taken: on either its
    /// greeting says which computer it is. Nil, where it is reached by its own
    /// address alone and there is nothing to sign in with.
    private func begin(_ credential: Credential?, routes: [Endpoint], token: UUID) async throws -> Found? {
        // A login that is being tried is tried at its own address.
        let ways = pendingStorage == nil ? openWays : []
        let own = profile.byItself && (credential != nil || profile.activeDirect != nil)
        guard own || !ways.isEmpty else {
            if profile.lapsed { throw TurnedAway() }
            if profile.byItself { return nil }
            throw NoWay()
        }
        guard !ways.isEmpty else { return try await ownWay(credential, routes: routes, token: token) }
        let across = ways.map { hop, name -> Race<Found>.Way in
            { .across(try await self.cross(hop, as: name)) }
        }
        let mine: Race<Found>.Way = { try await self.ownWay(credential, routes: routes, token: token) }
        return try await Race<Found>(headStart: .milliseconds(1500), discard: { $0.close() })
            .run(own ? [mine] + across : across)
    }

    /// The computers that are connected now and lead to it, and what each of
    /// them calls it.
    private var openWays: [(Computer, String)] {
        guard profile.mode == .moonship, profile.installation != nil else { return [] }
        return profile.ways.compactMap { way in
            guard way.over != id, ThroughRequest.isName(way.name), let hop = lookup?(way.over), hop.passage != nil
            else { return nil }
            return (hop, way.name)
        }
    }

    /// Goes to it through `hop`.
    private func cross(_ hop: Computer, as name: String) async throws -> Crossing {
        guard let installation = profile.installation, let phone = ThisPhone.shared.id else {
            throw BridgeFailure.disconnected
        }
        let way = try ThroughComputer(name, installation: installation, over: await hop.onward(), phone: phone)
        return Crossing(over: hop.id, way: way, pipe: try await way.terminal())
    }

    /// A connection to this one for a computer that is reached through it.
    /// Over SSH that is a sign-in of its own: a server opens ten things on
    /// one, and a few computers with their files and pages would use those up.
    private func onward() async throws -> Passage {
        guard let passage else { throw BridgeFailure.disconnected }
        guard case .ssh = passage else { return passage }
        do {
            guard let login = try temporaryCredential ?? Vault.read(Credential.self, profile.key) else {
                throw BridgeFailure.disconnected
            }
            let path = try await connectionRoute()
            let (session, _) = try await SSHSession.connect(routes: connectionAddresses, using: login, via: path)
            // Let go of meanwhile: that is for this one too.
            guard self.passage != nil else {
                session.close()
                throw BridgeFailure.disconnected
            }
            return .ssh(session)
        } catch {
            // Whatever it is, it is this one's: the other waits for it.
            throw error is CancellationError ? error : BridgeFailure.disconnected
        }
    }

    /// A sign-in of its own, for what only that does while the road carries the
    /// work. The caller closes it.
    func signsIn() async -> SSHSession? {
        guard directDestination?.byRoad == true, profile.connects == .automatic, !profile.endpoint.fingerprints.isEmpty,
            let login = temporaryCredential ?? (try? Vault.read(Credential.self, profile.key)) ?? nil,
            let path = try? await connectionRoute()
        else { return nil }
        return try? await SSHSession.connect(routes: connectionAddresses, using: login, via: path).0
    }

    /// The connection that questions about this phone and ways on to other
    /// computers go over: none, where this one is itself reached through another.
    var passage: Passage? {
        guard online, profile.mode == .moonship, bridge != nil, crossing == nil else { return nil }
        #if DEBUG && targetEnvironment(simulator)
            if neighbours.script != nil { return ScriptedNetwork.passage }
        #endif
        if let directDestination { return .direct(host: directDestination.host, ticket: directDestination.ticket) }
        guard let ssh, ssh.active else { return nil }
        return .ssh(ssh)
    }

    /// A computer that it is reached through is there now, or says that it can
    /// be reached: nobody has to press Connect for that. Not where a person
    /// disconnected it, nor for a Moonship that was started anew.
    func wake() {
        guard !userStopped, !background, !profile.ways.isEmpty else { return }
        switch state {
        case .suspended, .login, .stopped: connect()
        case .idle: if profile.automatic { connect() }
        case .dialing, .online, .verify, .replaced: break
        }
    }

    /// What kept it from being reached is another matter now: it does not wait
    /// for its next try. One that a person disconnected stays so.
    func triesAnew() {
        guard !online, !userStopped, !background, state == .dialing || state == .suspended else { return }
        connect()
    }

    /// A way to it was taken back, or there is another one.
    func waysChanged() {
        guard let crossing, !profile.ways.contains(where: { $0.over == crossing.over }) else { return wake() }
        bridge?.close(BridgeFailure.disconnected)
    }

    /// The one that it is reached through was let go of: it goes with it, and
    /// comes back with it, or by another way.
    func leaves(with hop: UUID) { if crossing?.over == hop { bridge?.close(BridgeFailure.disconnected) } }

    /// What answers in its place is not known to be this computer.
    private var another: String {
        String(
            localized:
                "Another computer answers at \(place), or it was set up anew. If you set it up anew, remove it here and add it again."
        )
    }

    /// Where it is looked for: its address, or by its name behind another one.
    private var place: String { profile.byItself ? profile.endpoint.host : profile.name }

    /// Where another computer answers, not this one. Trying again does not mend
    /// that: its address does, or its person, who takes it off this phone.
    var otherAt: String? { state == .stopped(another) ? place : nil }

    /// Why a connection ended, as its page says it.
    private static func reason(_ error: any Error) -> String? {
        switch error {
        case is NoWay, is TurnedAway: nil
        case let refused as WayRefused: refused.why.isEmpty ? nil : ChatWords.shared.sentences(refused.why)
        default: error.localizedDescription
        }
    }

    /// By itself: the road or Moonship Direct where it has one, else the login.
    private func ownWay(_ credential: Credential?, routes: [Endpoint], token: UUID) async throws -> Found {
        let automatic = pendingStorage == nil
        if automatic, let access = profile.activeDirect, access.ticket.road != nil {
            return try await byRoad(access, credential, routes: routes, token: token)
        }
        if automatic, let access = profile.activeDirect {
            // A computer that stops at this very moment closes the way as one
            // does that turns the phone away: that is asked twice.
            for turn in 0..<2 {
                let (direct, refused) = try await DirectConnection.reach(
                    using: access, destinations: access.routes(routes),
                    keeper: profile.keeper, selected: showing && !background ? selected : nil,
                    budget: DirectConnection.handshakeBudget(
                        for: access.mode, rtt: roundTrips.percentile(90),
                        hasLogin: credential != nil, ready: false))
                if let direct { return .direct(direct) }
                guard refused, credential == nil else { break }
                if turn > 0 { throw TurnedAway() }
                try await Task.sleep(for: .milliseconds(600))
            }
        }
        if let kept = await keptLogin(for: routes, token: token) { return kept }
        guard !Task.isCancelled, token == generation else { throw CancellationError() }
        if ssh != nil { teardown(keepingMosh: profile.usesMosh) }
        if automatic, let access = profile.directAccess, access.mode == .direct {
            guard access.ticket.valid else { throw TurnedAway() }
            throw BridgeFailure.disconnected
        }
        return try await signIn(credential, routes: routes)
    }

    /// The listener can be down while the pinned SSH login still works. Open a
    /// new channel on that login. The ordinary greeting checks still precede
    /// any input.
    private func keptLogin(for routes: [Endpoint], token: UUID) async -> Found? {
        guard pendingStorage == nil, !Task.isCancelled, token == generation, profile.activeDirect?.mode == .automatic,
            let tools = ssh, tools.active, let endpoint = toolsEndpoint, routes.contains(endpoint),
            tools.account.matches(endpoint), await tools.responds(withinMilliseconds: toolsProbeLimit)
        else { return nil }
        return .login(tools, endpoint)
    }

    private func signIn(_ credential: Credential?, routes: [Endpoint]) async throws -> Found {
        guard let credential else { throw BridgeFailure.disconnected }
        let path = try await connectionRoute()
        let (session, route) = try await SSHSession.connect(routes: routes, using: credential, via: path)
        return .login(session, route)
    }

    /// The road finds it wherever it is (ADR-0087). Where that takes longer
    /// than it does as a rule a sign-in begins beside it: its Moonship may be
    /// an older one again, or nothing but SSH gets through. Which of the two
    /// is there first is taken, and the work goes over to the road later.
    private func byRoad(
        _ access: DirectAccess, _ credential: Credential?, routes: [Endpoint], token: UUID
    ) async throws -> Found {
        // That another Moonship answers there is for a person to decide, and
        // nothing that a sign-in would mend.
        typealias Answer = Result<Found, any Error>
        let signs = credential != nil && access.mode == .automatic
        let road: Race<Answer>.Way = { [self] in
            for turn in 0..<2 {
                do {
                    let (direct, refused) = try await DirectConnection.reach(
                        using: access, destinations: access.routes(routes), keeper: profile.keeper,
                        selected: showing && !background ? selected : nil, budget: .seconds(3))
                    if let direct {
                        roadSilent = false
                        return .success(.direct(direct))
                    }
                    // A computer that stops at this very moment closes the way
                    // as one does that turns the phone away: that is asked twice.
                    guard refused, !signs else { break }
                    if turn > 0 { throw TurnedAway() }
                    try await Task.sleep(for: .milliseconds(600))
                } catch let error as BridgeFailure where error == .changedDevice || error == .changedKeeper {
                    return .failure(error)
                }
            }
            roadSilent = true
            throw BridgeFailure.disconnected
        }
        guard signs else { return try await road().get() }
        if let kept = await keptLogin(for: routes, token: token) { return kept }
        guard !Task.isCancelled, token == generation else { throw CancellationError() }
        if ssh != nil { teardown(keepingMosh: profile.usesMosh) }
        let login: Race<Answer>.Way = { [self] in .success(try await signIn(credential, routes: routes)) }
        return try await Race<Answer>(
            headStart: .milliseconds(roadSilent ? 300 : 1200), discard: { if case .success(let found) = $0 { found.close() } }
        ).run([road, login], telling: 1).get()
    }

    /// How long a way to it may take that is tried beside the one it has.
    private func budget(for access: DirectAccess, hasLogin: Bool, ready: Bool, switchingAddress: Bool) -> Duration {
        guard access.ticket.road == nil else { return .seconds(3) }
        return DirectConnection.handshakeBudget(
            for: access.mode, rtt: roundTrips.percentile(90), hasLogin: hasLogin, ready: ready,
            switchingAddress: switchingAddress)
    }

    private func run(_ credential: Credential?, token: UUID) async {
        var retry = ConnectionRetry()
        var prepared: PreparedBridge?
        var nextDirect: DirectConnection?
        var nextToolsCheck: ToolsCheck?
        var upgrade: (DirectConnection, Bridge)?
        while !Task.isCancelled && token == generation && !userStopped {
            // A retry delay can end after the user has switched apps.
            // Leave the next login for active(_:) on foreground return.
            if background {
                prepared?.session.close()
                nextDirect?.pipe.close()
                upgrade?.1.close()
                if ssh != nil { teardown(keepingMosh: profile.usesMosh) }
                state = .suspended
                link = nil
                return
            }
            let recovered = prepared
            prepared = nil
            let returning = upgrade
            upgrade = nil
            var direct = returning?.0 ?? nextDirect
            nextDirect = nil
            let previousCheck = nextToolsCheck
            nextToolsCheck = nil
            started = recovered?.started ?? direct?.started ?? .now
            authenticatedMs = nil
            firstScreenMs = nil
            firstGridMs = nil
            waitingForGrid = nil
            let routes = connectionAddresses
            seenSidebar = false
            var across: Crossing?
            do {
                let session: SSHSession?
                let route: Endpoint
                if let recovered {
                    (session, route) = (recovered.session, recovered.endpoint)
                } else if let direct {
                    (session, route) = (nil, direct.route)
                } else {
                    let found = try await begin(credential, routes: routes, token: token)
                    guard !Task.isCancelled, token == generation else {
                        found?.close()
                        return
                    }
                    switch found {
                    case .direct(let value)?:
                        direct = value
                        (session, route) = (nil, value.route)
                    case .login(let value, let endpoint)?: (session, route) = (value, endpoint)
                    case .across(let value)?:
                        across = value
                        (session, route) = (nil, profile.endpoint)
                    case nil:
                        state = .login
                        return
                    }
                }
                guard !Task.isCancelled, token == generation else {
                    session?.close()
                    direct?.pipe.close()
                    return
                }
                // A mistyped login, interrupted handshake or unexpected host key
                // must never overwrite a working credential.
                if let remember = pendingStorage, let credential, let session {
                    do {
                        if remember {
                            try Vault.save(credential, profile.key)
                        } else {
                            // Whoever does not keep it is asked for it again.
                            try Vault.delete(profile.key)
                            profile.link = nil
                        }
                        pendingStorage = nil
                        // Saving a login and connecting on launch are independent preferences.
                        changed?()
                    } catch {
                        session.close()
                        state = .stopped(error.localizedDescription)
                        return
                    }
                }
                authenticatedMs = recovered?.authenticatedMs ?? Self.elapsed(since: started)
                if direct == nil {
                    // Its own login for files gave no way back to it.
                    if ssh !== session { ssh?.close() }
                    ssh = session
                    toolsEndpoint = nil
                }
                directDestination = direct?.destination
                crossing = across
                address = route.host
                lastRoute = profile.routes.firstIndex(of: route) ?? 0
                if profile.mode == .moonship {
                    let pipe: any BridgePipe
                    if let direct {
                        pipe = direct.pipe
                    } else if let across {
                        pipe = across.pipe
                    } else if let recovered {
                        pipe = recovered.pipe
                    } else if let session {
                        pipe = try await session.open(.execute(Bridge.command))
                    } else {
                        throw BridgeFailure.disconnected
                    }
                    guard token == generation, !Task.isCancelled else {
                        pipe.close()
                        return
                    }
                    let client = returning?.1 ?? recovered?.bridge ?? Bridge(pipe)
                    if returning != nil, let ssh, let toolsEndpoint {
                        retainTools(ssh, endpoint: toolsEndpoint)
                    }
                    bridge = client
                    client.interactive = watched
                    client.conserving = constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled
                    if background { client.pauseHeartbeat() }
                    // Only a direct, already pinned Moonship workspace may try
                    // a second path. Keep the original link live until the
                    // replacement has authenticated and answered a fresh ping.
                    // While validating a return from the background, the
                    // original transport may be silent. Keep input disabled
                    // until either that probe or a replacement succeeds.
                    if direct != nil, let access = profile.activeDirect {
                        client.hasStandby = { true }
                        client.onQuiet = { [weak self, weak client] in
                            guard let self, let client, let proof = client.greeting else { return }
                            let routes = connectionAddresses
                            let selection = selected
                            @MainActor func stillQuiet() -> Bool {
                                !Task.isCancelled && token == generation && bridge === client && client.ready
                                    && !client.hasPendingKeys && showing && online && !background
                                    && !userStopped && connectionAddresses == routes && selected == selection
                                    && profile.activeDirect == access && profile.installation == proof.device
                                    && profile.keeper == proof.keeper
                            }
                            guard stillQuiet() else { return }
                            let tools = ssh
                            let endpoint = toolsEndpoint
                            // A TCP socket can look open after an interface change.
                            // Check it in parallel without making Direct wait.
                            let timeout = toolsProbeLimit
                            let check = tools.map { ToolsCheck($0, timeout: timeout) }
                            async let responsive = tools?.responds(withinMilliseconds: timeout)
                            let candidate: DirectConnection?
                            do {
                                candidate = try await DirectConnection.open(
                                    using: access, destinations: access.routes(routes), keeper: proof.keeper,
                                    selected: selected,
                                    budget: budget(
                                        for: access, hasLogin: credential != nil, ready: tools?.active == true,
                                        switchingAddress: access.routes(routes).count > 1),
                                    replacingSilentPath: true)
                            } catch {
                                // Do not switch paths on an explicit identity error.
                                return
                            }
                            guard stillQuiet() else {
                                candidate?.pipe.close()
                                return
                            }
                            if let candidate {
                                nextToolsCheck = check
                                nextDirect = candidate
                            } else {
                                guard access.mode == .automatic, let tools, let endpoint,
                                    profile.routes.contains(endpoint), tools.account.matches(endpoint)
                                else { return }
                                let borrow = (await responsive == true || check?.progressed == true) && tools.active
                                guard stillQuiet(), ssh === tools, toolsEndpoint == endpoint else { return }
                                let fresh: PreparedBridge
                                do {
                                    if borrow {
                                        fresh = try await PreparedBridge.borrowing(tools, on: endpoint, greeting: proof)
                                    } else if let credential {
                                        fresh = try await PreparedBridge.open(
                                            routes: routes, credential: credential,
                                            matching: tools.account, greeting: proof)
                                    } else {
                                        return
                                    }
                                } catch {
                                    guard stillQuiet(), ssh === tools else { return }
                                    // A rejected credential or identity change must
                                    // not cause another speculative sign-in.
                                    switch error as? BridgeFailure {
                                    case .changedKeeper, .changedDevice, .authentication, .hostKey:
                                        client.close(error)
                                    default: break
                                    }
                                    return
                                }
                                guard stillQuiet(), ssh === tools, toolsEndpoint == endpoint, fresh.session.active,
                                    profile.routes.contains(fresh.endpoint)
                                else {
                                    if borrow { fresh.pipe.close() } else { fresh.session.close() }
                                    return
                                }
                                prepared = fresh
                            }
                            client.close(BridgeFailure.timeout)
                        }
                    } else if let session, let credential, profile.route == nil, !profile.endpoint.fingerprints.isEmpty
                    {
                        client.hasStandby = { [weak self] in self?.standby.status == .ready }
                        client.onQuiet = { [weak self, weak client, weak session] in
                            guard let self, let client, let session, let proof = client.greeting,
                                token == generation, bridge === client, ssh === session, session.hasSingleChannel,
                                showing, online, !background, !userStopped, profile.route == nil,
                                profile.installation == proof.device, profile.keeper == proof.keeper
                            else { return }
                            let candidate: PreparedBridge
                            if let idle = standby.take() {
                                guard let active = try? await idle.refreshed(matching: session.account, greeting: proof)
                                else { return }
                                candidate = active
                            } else {
                                guard
                                    let fresh = try? await PreparedBridge.open(
                                        routes: connectionAddresses, credential: credential, matching: session.account,
                                        greeting: proof)
                                else { return }
                                candidate = fresh
                            }
                            guard !Task.isCancelled, token == generation, bridge === client, ssh === session,
                                session.hasSingleChannel,
                                client.ready, !client.hasPendingKeys, showing, online, !background,
                                !userStopped,
                                profile.route == nil, profile.routes.contains(candidate.endpoint),
                                !candidate.reusedLogin || profile.usesStandby,
                                profile.installation == proof.device, profile.keeper == proof.keeper
                            else {
                                candidate.session.close()
                                return
                            }
                            prepared = candidate
                            client.close(BridgeFailure.timeout)
                        }
                    }
                    client.onSizeFailure = { [weak self] id, error in
                        // One that went while the phone was away is no news: the
                        // list that says so is on its way.
                        guard let self, token == generation, canInteract, visible.contains(id) else { return }
                        notice = error.localizedDescription
                    }
                    client.onLatency = { [weak self, weak client] ms in
                        guard let self, let client, bridge === client, token == generation else { return }
                        if session != nil || across != nil, let access = profile.activeDirect,
                            access.mode == .automatic || session == nil
                        {
                            tryDirectAgain(from: client, session: session, access: access, routes: connectionAddresses)
                            {
                                value, ready in
                                upgrade = (value, ready)
                                if session != nil { self.toolsEndpoint = route }
                                client.close()
                            }
                        }
                        if checking {
                            record(.verified, duration: Self.elapsed(since: checkingSince))
                            checkingSince = nil
                            checking = false
                            healthCheck?.cancel()
                            healthCheck = nil
                            focusChanged()
                            if !background {
                                reconcile()
                                projects.refresh(on: self)
                            }
                        }
                        if directDestination?.byRoad == true {
                            // All goes by the road. The sign-in that was there
                            // before stays until nothing uses it any more.
                            if let ssh, !ssh.hasChannels { ssh.close() }
                        } else if directDestination != nil, let credential, showing, !background, online {
                            if ssh == nil, toolsRetry.due() {
                                startTools(using: credential, routes: connectionAddresses)
                            } else if let ssh, let proof = client.greeting, activeProbe == nil,
                                toolsRetry.due() || (toolsRetry.earliest == nil && ssh.hasStalledForward)
                            {
                                checkTools(using: credential, proof: proof)
                            }
                        }
                        client.conserving = constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled
                        if wantsStandby { standby.primaryAnswered() }
                        roundTrips.add(ms)
                        if latency == nil || abs((latency ?? 0) - ms) >= 0.5 { latency = ms }
                    }
                    client.onReceiptTimeout = { [weak self, weak client] hadKeys in
                        guard let self, let client, bridge === client, token == generation else { return }
                        if hadKeys { health.stalledInput += 1 } else { health.stalledScroll += 1 }
                        record(hadKeys ? .inputTimeout : .scrollTimeout)
                    }
                    client.onWriteFailure = { [weak self] affected, _ in
                        guard let self, token == generation else { return }
                        for id in affected { terminals[id]?.inputIssue = .unconfirmed }
                    }
                    let knownKeeper = profile.installation != nil && profile.keeper != nil
                    try await client.run(pipe, device: profile.installation, keeper: profile.keeper) {
                        [weak self] hello in
                        guard let self, token == generation else { throw CancellationError() }
                        profile.installation = hello.device
                        profile.keeper = hello.keeper
                        if let direct, direct.pipe.offersFileAccess {
                            directFiles = try? DirectFileSession(
                                host: direct.destination.host, user: profile.endpoint.user,
                                ticket: direct.destination.ticket, installation: hello.device)
                        }
                        crossingFiles = across?.way.files()
                        if let session, direct == nil {
                            enrollIfRequested(session, proof: hello, token: token)
                        }
                        let secondary = Standby.routes(profile: profile, active: route)
                        if let credential, let session, !secondary.isEmpty {
                            standby.configure(credential: credential, account: session.account, greeting: hello) {
                                [weak self] in
                                guard let self, generation == token else { return [] }
                                return Standby.routes(profile: profile, active: route)
                            }
                        }
                        if recovered?.reusedLogin == true { standby.switched() }
                        if let directDestination, !directDestination.byRoad, let credential,
                            profile.activeDirect?.mode == .automatic
                        {
                            if ssh != nil && returning == nil {
                                checkTools(using: credential, proof: hello, previous: previousCheck)
                            } else {
                                startTools(using: credential, routes: connectionAddresses)
                            }
                        }
                        changed?()
                        seenSidebar = false
                        try client.watchSidebar(onRetry: { [weak self, weak client] in
                            guard let self, let client, bridge === client, token == generation else { return }
                            health.listRetries += 1
                            record(.listRetry)
                        }) { [weak self, weak client] result in
                            guard let self, let client, client === bridge, token == generation else { return }
                            switch result {
                            case .success(.sidebar(let update)): accept(update)
                            case .success(.facts(let update)): updateFacts(update)
                            case .failure(let error): if client.ready { client.close(error) }
                            default: break
                            }
                        }
                        // Only after the host and Keeper have both matched.
                        // Avoid a second round trip on a high-latency network.
                        // No focusing or input until the new Sidebar confirms
                        // the terminal is present in this workspace. Its size
                        // goes ahead, or the first screen would come in another
                        // viewer's.
                        if knownKeeper, showing, !background, let selected {
                            let terminal = terminals[selected] ?? Terminal(id: selected, host: self)
                            earlyScreen = terminal
                            place(terminal)
                            if fitOnShow { terminal.comes() }
                            terminal.attach()
                        }
                        try client.subscribe(.programs, single: true) { [weak self] event in
                            guard let self, token == generation, case .success(.text(let text)) = event else { return }
                            providers = text.split(separator: "\n").compactMap {
                                let pair = $0.split(separator: "\t")
                                return pair.count == 2 && pair[1] == "available" ? String(pair[0]) : nil
                            }
                        }
                    }
                } else if let session {
                    try await openShell(on: session, token: token)
                }
                throw BridgeFailure.ended
            } catch {
                guard !Task.isCancelled, token == generation else { return }
                if upgrade != nil, !background, ssh?.active == true || across != nil {
                    // The SSH child has ended. Keep the login, live previews,
                    // layout, drafts, keyboard and screen while handing the
                    // subscriptions to a verified, already buffered bridge.
                    upgrading = nil
                    earlyScreen = nil
                    (focusedTerminal, toldSeen) = (nil, [])
                    for id in visible { terminals[id]?.switchStream() }
                    projects.disconnect()
                    conversations.disconnect()
                    neighbours.stop()
                    crossingFiles?.close()
                    (crossingFiles, crossing) = (nil, nil)
                    bridge = nil
                    continue
                }
                upgrade?.1.close()
                upgrade = nil
                let wasLive = online
                let liveFor = liveSince?.duration(to: .now)
                if wasLive {
                    health.lostLink(error, silenceMs: bridge?.lastResponseGapMs)
                    record(
                        error as? BridgeFailure == .timeout ? .linkTimeout : .linkClosed,
                        duration: bridge?.lastResponseGapMs)
                    // Bridge.close invalidates the stream before run returns.
                    // Measure only a previously visible, completed screen.
                    if showing && !background, let terminal = selectedTerminal, terminal.live != nil,
                        visible.contains(terminal.id), terminal.roaming == nil, lostAt == nil
                    {
                        lostAt = (terminal.id, prepared?.started ?? nextDirect?.started ?? .now)
                    }
                }
                let previousAccount = ssh?.account
                let proof = bridge?.greeting
                let standbyRoute = wasLive && showing && !background && prepared == nil ? standby.take() : nil
                var adopted = false
                defer { if !adopted { standbyRoute?.session.close() } }
                // A lost QUIC listener can end the stream before the quiet
                // timer prepares a replacement. Give the independent SSH
                // login one dial to survive a transport interruption. A
                // failed handshake or a changed identity drops it as usual.
                let interrupted =
                    wasLive && !userStopped && profile.activeDirect?.mode == .automatic
                    && proof != nil && proof?.device == profile.installation && proof?.keeper == profile.keeper
                    && toolsEndpoint.map { profile.routes.contains($0) && ssh?.account.matches($0) == true } == true
                    && DirectConnection.interrupted(error)
                let keepTools =
                    !background && directDestination != nil && ssh?.active == true
                    && (prepared.map { $0.session === ssh } ?? (nextDirect != nil || interrupted))
                teardown(keepingMosh: profile.usesMosh, keepingTools: keepTools)
                if let loss = error as? KeeperUnavailable {
                    keeperLoss = (keeperLoss?.since ?? Date(), loss.mac)
                } else {
                    keeperLoss = nil
                }
                detail = Self.reason(error)
                if error is TurnedAway { turnedAway = true }
                // Only transient path failures may keep a roaming Terminal alive.
                defer {
                    if token == generation && state != .suspended {
                        for t in terminals.values where t.roaming != nil { t.detach() }
                    }
                }
                if error is NoWay {
                    // Whoever it is reached through says when that is there.
                    state = .suspended
                    link = nil
                    return
                }
                switch error as? BridgeFailure {
                case .hostKey(let key, let kind):
                    offeredKind = kind
                    state = profile.endpoint.fingerprints.isEmpty ? .verify(key) : .stopped(another)
                    return
                case .authentication:
                    state = .login
                    requestDirect = false
                    temporaryCredential = nil
                    pendingStorage = nil
                    return
                case .changedKeeper:
                    state = .replaced
                    return
                case .changedDevice:
                    state = .stopped(another)
                    return
                // While it is updated it may not answer rightly for a moment.
                case .incompatible where !renews, .malformed where !renews, .remote where !renews:
                    state = .stopped(error.localizedDescription)
                    return
                case .ended where !wasLive && retry.failures >= 3 && across == nil && !renews:
                    state = .stopped(error.localizedDescription)
                    return
                default: break
                }
                if profile.mode == .shell && !shells.targets.isEmpty && shells.resumable == nil
                    && !terminals.values.contains(where: { $0.roaming != nil })
                {
                    state = .stopped(String(localized: "The shell ended. Open a new one to continue."))
                    return
                }
                if let direct, nextDirect == nil, let liveFor {
                    directRetry.lost(
                        on: direct.route.host, after: liveFor,
                        conserving: constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled)
                }
                errorCount += 1
                if !wasLive { misses += 1 }
                state = .suspended
                if background {
                    link = nil
                    return
                }
                if prepared != nil || nextDirect != nil { continue }
                if let standbyRoute, let previousAccount, let proof,
                    profile.usesStandby, profile.routes.contains(standbyRoute.endpoint),
                    profile.installation == proof.device, profile.keeper == proof.keeper
                {
                    let ready = try? await standbyRoute.refreshed(
                        matching: previousAccount, greeting: proof, afterLossOf: selected)
                    guard token == generation, !Task.isCancelled, !userStopped else { return }
                    if background {
                        link = nil
                        return
                    }
                    if let ready, showing, profile.usesStandby,
                        profile.routes.contains(ready.endpoint), profile.installation == proof.device,
                        profile.keeper == proof.keeper
                    {
                        prepared = ready
                        adopted = true
                        continue
                    }
                }
                let earlyFailure = authenticatedMs == nil && error as? BridgeFailure != .ended
                let outage = earlyFailure && showing ? lostAt?.time.duration(to: .now) : nil
                let conserving =
                    constrainedPath || profile.route != nil || ProcessInfo.processInfo.isLowPowerModeEnabled
                var delay = retry.delay(liveFor: liveFor, outage: outage, conserving: conserving)
                // The computer in between says so when it reaches it again; one
                // that does not know this phone waits for a person.
                if !profile.byItself, error is WayRefused { delay = max(delay, .seconds(30)) }
                if turnedAway { delay = max(delay, .seconds(30)) }
                if delay > .zero { try? await Task.sleep(for: delay) }
            }
        }
    }

    /// An explicitly reviewed first SSH login may bootstrap Direct.
    /// Never block first paint, re-authorize a removed grant, or interrupt
    /// the live Bridge. Its next quiet heartbeat can promote the new path.
    private func enrollIfRequested(_ session: SSHSession, proof: Greeting, token: UUID) {
        guard enrollment == nil, requestDirect, profile.supportsDirect, profile.direct == nil,
            token == generation, ssh === session
        else { return }
        requestDirect = false
        let endpoint = profile.endpoint
        enrollment = Task { [weak self] in
            defer { if self?.generation == token { self?.enrollment = nil } }
            guard
                let access = try? await DirectAccess.enroll(
                    session: session, user: endpoint.user, installation: proof.device, automatic: true)
            else { return }
            guard let self, !Task.isCancelled, self.generation == token, self.ssh === session,
                self.profile.installation == proof.device, self.profile.keeper == proof.keeper,
                self.profile.endpoint == endpoint, self.profile.direct == nil, self.profile.supportsDirect
            else {
                try? await access.revoke(on: session)
                return
            }
            self.profile.direct = access
            self.standby.reset(clearCount: false)
            self.changed?()
            self.bridge?.probe(fresh: true)
        }
    }

    private func cancelUpgrade() {
        upgrading?.cancel()
        upgrading = nil
    }

    /// Direct answered a check of this very moment: a way over to it that
    /// waits for its next try is tried now.
    func directAnswered() {
        guard directDestination == nil else { return }
        directRetry.pathChanged()
        bridge?.probe(fresh: true)
    }

    /// Automatic can land on SSH while UDP is still finding a route.
    /// Try the paired endpoints in parallel with the live fallback.
    /// Only an idle, unchanged workspace may adopt a complete new grid.
    /// Where a page is read instead, no terminal is in sight to wait for.
    private func tryDirectAgain(
        from current: Bridge, session: SSHSession?, access: DirectAccess, routes: [Endpoint],
        commit: @escaping @MainActor (DirectConnection, Bridge) -> Void
    ) {
        guard upgrading == nil, let proof = current.greeting else { return }
        let front = showing ? selected : nil
        let terminal = showing ? selectedTerminal : nil
        let revision = terminal?.inputGeneration
        let savedLayout = layout
        func settled() -> Bool {
            guard let front, let terminal else { return !showing && measured }
            return showing && selected == front && selectedTerminal === terminal && layout == savedLayout
                && terminal.inputGeneration == revision && terminal.canType
                && visible.contains(front) && visible.allSatisfy { terminals[$0]?.canSwitchStream == true }
        }
        func eligible() -> Bool {
            !Task.isCancelled && bridge === current && current.allowsUpgrade && canInteract && !userStopped
                && directDestination == nil && ssh === session && session?.active ?? (crossing != nil)
                && profile.activeDirect == access && profile.installation == proof.device
                && profile.keeper == proof.keeper && connectionAddresses == routes && settled()
        }
        guard eligible() else { return }
        let destinations = directRetry.begin(
            access.routes(routes), conserving: constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled)
        guard !destinations.isEmpty else { return }
        upgrading = Task { [weak self] in
            guard let self else { return }
            defer { if !Task.isCancelled { upgrading = nil } }
            do {
                guard
                    let candidate = try await DirectConnection.open(
                        using: access, destinations: destinations, keeper: proof.keeper, selected: front,
                        budget: .seconds(2))
                else { return }
                guard eligible() else {
                    candidate.pipe.close()
                    return
                }
                let ready = try await Bridge.prepareUpgrade(candidate.pipe, matching: proof, terminal: front)
                guard eligible() else {
                    ready.close()
                    return
                }
                commit(candidate, ready)
            } catch let error as BridgeFailure where error == .changedDevice || error == .changedKeeper {
                if !Task.isCancelled { directRetry.deferRetry(until: .now + .seconds(120)) }
            } catch {
                // An optional check never interrupts the primary.
            }
        }
    }

    private func openShell(on session: SSHSession, token: UUID) async throws {
        guard token == generation, session === ssh else { throw CancellationError() }
        for terminal in terminals.values {
            if let roaming = terminal.roaming, !roaming.matches(session) { throw BridgeFailure.changedDevice }
        }
        pendingShells = true
        established()
        startPendingShells()
        await session.waitUntilClosed()
        throw BridgeFailure.disconnected
    }

    // A login may finish while iOS is suspending the scene. Do not start
    // programs until the foreground has confirmed this exact SSH transport.
    private func startPendingShells() {
        guard pendingShells, canInteract else { return }
        pendingShells = false
        if shells.targets.isEmpty { shells = profile.remote ?? ShellLayout() }
        let fresh = shells.targets.isEmpty
        if fresh { _ = shells.add(.init(program: profile.mode.multiplexer, session: profile.defaultSession)) }
        // A raw shell cannot be resumed. Opening a replacement requires
        // an explicit action, so that drafts cannot land at a new prompt.
        syncShells()
        if showing && !background && selectedTerminal?.roaming == nil { waitingForGrid = selected }
        for id in shells.sidebar.ordered {
            if let pipe = terminals[id]?.roaming {
                pipe.setBackground(background)
                continue
            }
            if fresh || shells.targets[id]?.program != nil {
                startShell(id, create: fresh)
            } else {
                terminals[id]?.shellIssue = String(localized: "This shell ended.")
            }
        }
        reconcile()
    }

    private var toolsProbeLimit: Int {
        let measured = roundTrips.percentile(90) ?? 100
        let floor = ssh?.hasEstablishedChannels == true ? 1_800 : 700
        return max(floor, Int(min(2_500, measured * 4)))
    }

    /// Direct can move while the file and preview login silently stays
    /// on the old interface. Keep the channels until a new login proves
    /// the same account and workspace.
    private func checkTools(using credential: Credential, proof: Greeting, previous: ToolsCheck? = nil) {
        guard activeProbe == nil, let original = ssh, original.active, let endpoint = toolsEndpoint,
            let access = profile.activeDirect, access.mode == .automatic, directDestination != nil,
            !background, !userStopped, profile.routes.contains(endpoint), original.account.matches(endpoint)
        else { return }
        let current = connectionID
        let routes = connectionAddresses
        let limit = toolsProbeLimit
        let ongoing = previous?.session === original ? previous : nil
        let check = ongoing ?? ToolsCheck(original, timeout: limit)
        activeProbe = Task { [weak self] in
            defer { if !Task.isCancelled { self?.activeProbe = nil } }
            let answered: Bool
            if let ongoing {
                if !ongoing.progressed && original.active {
                    try? await Task.sleep(until: ongoing.deadline, clock: .continuous)
                }
                answered = ongoing.progressed
            } else {
                answered = await original.responds(withinMilliseconds: limit)
            }
            guard !Task.isCancelled, let self else { return }
            @MainActor func eligible() -> Bool {
                !Task.isCancelled && self.connectionID == current && !self.background && !self.userStopped
                    && self.ssh === original
                    && self.toolsEndpoint == endpoint && self.directDestination != nil
                    && self.connectionAddresses == routes
                    && self.profile.activeDirect == access && self.profile.installation == proof.device
                    && self.profile.keeper == proof.keeper
            }
            guard eligible() else { return }
            if answered || check.progressed {
                toolsRetry = StandbyRetry()
                return
            }
            do {
                let replacement = try await PreparedBridge.open(
                    routes: routes, credential: credential, matching: original.account, greeting: proof)
                replacement.pipe.close()
                guard eligible(), replacement.session.active, !check.progressed else {
                    replacement.session.close()
                    return
                }
                original.close()
                retainTools(replacement.session, endpoint: replacement.endpoint)
            } catch {
                guard eligible(), !check.progressed else { return }
                toolsRetry.failed(error)
                if toolsRetry.earliest == nil {
                    ssh = nil
                    toolsEndpoint = nil
                    original.close()
                }
            }
        }
    }

    // SFTP and TCP previews can open after the first QUIC grid. A
    // separate SSH failure must not end a healthy terminal or screen.
    private func startTools(using credential: Credential, routes: [Endpoint]) {
        guard profile.activeDirect?.mode == .automatic, directDestination != nil, ssh?.active != true,
            auxiliary == nil, !userStopped
        else { return }
        guard !background else {
            toolsRetry.failed(BridgeFailure.disconnected)
            return
        }
        let current = connectionID
        auxiliary = Task { [weak self] in
            do {
                let (session, endpoint) = try await SSHSession.connect(routes: routes, using: credential)
                guard let self, !Task.isCancelled, current == connectionID, directDestination != nil,
                    profile.activeDirect?.mode == .automatic, profile.routes.contains(endpoint), !userStopped
                else {
                    session.close()
                    return
                }
                auxiliary = nil
                retainTools(session, endpoint: endpoint)
            } catch {
                guard let self, !Task.isCancelled, connectionID == current else { return }
                auxiliary = nil
                toolsRetry.failed(error)
            }
        }
    }

    private func retainTools(_ session: SSHSession, endpoint: Endpoint) {
        toolsRetry = StandbyRetry()
        toolsEndpoint = endpoint
        ssh = session
        session.onClose { [weak self, weak session] in
            Task { @MainActor in
                guard let self, let session, self.ssh === session, self.directDestination != nil else { return }
                self.ssh = nil
                self.toolsEndpoint = nil
                self.toolsRetry.failed(BridgeFailure.disconnected)
            }
        }
    }

    private func established() {
        state = .online
        turnedAway = false
        misses = 0
        keeperLoss = nil
        detail = nil
        liveSince = .now
        firstScreenMs = Self.elapsed(since: started)
        if passage != nil { arrived?() }
        for browser in browsers { browser.back() }
    }

    private static func elapsed(since instant: ContinuousClock.Instant?) -> Int? {
        guard let instant else { return nil }
        let elapsed = instant.duration(to: .now).components
        return Int(elapsed.seconds * 1000 + elapsed.attoseconds / 1_000_000_000_000_000)
    }

    func receivedGrid(_ id: TerminalID) {
        guard waitingForGrid == id, showing, id == selected, !background, online else { return }
        waitingForGrid = nil
        firstGridMs = Self.elapsed(since: started)
        if let lostAt, lostAt.id == id {
            lastRecoveryMs = Self.elapsed(since: lostAt.time)
            record(.gridReady, duration: lastRecoveryMs)
        }
        lostAt = nil
    }

    func accept(_ update: Sidebar) {
        var update = update
        #if DEBUG
            // A stand-in for a computer of 0.19: its chats are followed conversations.
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestTalks") {
                update.talks.merge(update.chats) { talk, _ in talk }
                update.chats = [:]
                update.follows = true
            }
        #endif
        let newLink = !seenSidebar
        if update.follows { followsConversations = true }
        if newLink {
            established()
            seenSidebar = true
        }
        let changedRows = layout.rows != update.rows || layout.parents != update.parents
        let refreshProjects =
            newLink || layout.projectsRevision != update.projectsRevision
            || (changedRows && update.projectsRevision == 0)
        // What was in view: a tab that comes into view takes its form then.
        let inView = Set(group?.ids ?? [])
        let before = layout
        if layout != update { layout = update }
        if newLink { clockAhead.begin() }
        let offset = clockAhead.take(update.clock, at: .now)
        if offset != clockOffset { clockOffset = offset }
        // Its plans are known now: what waited is alerted, in their words.
        heldAlerts.release()
        let order = update.ordered
        let ids = Set(order)
        if let earlyScreen {
            if showing && !background, earlyScreen.id == selected, ids.contains(earlyScreen.id) {
                terminals[earlyScreen.id] = earlyScreen
            } else {
                earlyScreen.detach()
            }
            self.earlyScreen = nil
        }
        let front = selected
        var gone = [Terminal]()
        for (key, value) in terminals where !ids.contains(key) {
            value.browser.reset()
            value.detach()
            value.openChat?.end()
            terminals[key] = nil
            facts[key] = nil
            gone.append(value)
        }
        for id in order where terminals[id] == nil { terminals[id] = Terminal(id: id, host: self) }
        if newLink {
            for terminal in unanswered where terminals[terminal.id] === terminal {
                onUnclosed?(terminal.called)
            }
            unanswered = []
        }
        chatsGoOn()
        if selected == nil || !ids.contains(selected ?? 0) {
            // The projects' rows are still those of before: they know what stood beside it.
            selected =
                front.flatMap { comes(after: $0, before: before, there: ids) }
                ?? update.focus.flatMap { ids.contains($0) ? $0 : nil } ?? order.first
            saveSelection()
        }
        if !gone.isEmpty { onLeave?(gone, front) }
        // The panes the app opens on come into view with what the computer first says of them.
        enterTalks(beside: inView)
        if newLink && showing && !background { waitingForGrid = selected }
        reconcile()
        if refreshProjects {
            projects.refresh(on: self)
        } else if changedRows {
            projects.arrange(on: self)
        }
        // A link that is pressed next opens in the profile of its project.
        if newLink { Task { await readPageProfiles() } }
        if newLink, let terminal = selectedTerminal, terminal.ready { receivedGrid(terminal.id) }
    }

    private func updateFacts(_ update: Facts) {
        guard terminals[update.id] != nil, facts[update.id] != update else { return }
        let old = facts.updateValue(update, forKey: update.id)
        sleeping.heard()
        if old?.conversation != update.conversation, selected == update.id,
            update.conversation || old?.conversation == true
        {
            reconcile()
        }
        if let item = terminals[update.id], item.firstFolder.isEmpty, update.folder.hasPrefix("/") {
            item.firstFolder = update.folder
            projects.receivedFolder(on: self)
        }
        if old?.name != update.name || old?.program != update.program {
            let caption = update.name.isEmpty ? (update.program as NSString).lastPathComponent : update.name
            if terminals[update.id]?.menuName != caption { terminals[update.id]?.menuName = caption }
        }
        if let old, update.needsAttention,
            update.marks > old.marks
                || (old.attentionStatus != update.attentionStatus && update.attentionStatus != "idle")
                || (update.attentionStatus == "blocked" && update.attentionKind != old.attentionKind)
        {
            heldAlerts.status(update)
        } else if heldAlerts.holds(update.id), update.attentionStatus != "error" {
            // It went on: what waited is said no more.
            heldAlerts.drop(update.id)
        }
    }

    private func saveSelection() {
        guard profile.selected != selected else { return }
        profile.selected = selected
        changed?()
    }

    func select(_ id: TerminalID) {
        select(id, document: nil)
    }

    /// The field of its chat got the caret, or lost it.
    func writes(in id: TerminalID, _ writes: Bool) {
        if writes { writtenIn = id } else if writtenIn == id { writtenIn = nil }
    }

    /// Whether the keys of a keyboard are for this chat. Of several beside each other only one has them: the one
    /// that is written in, else the selected one. A key in the others would allow what nobody looks at.
    func hasKeys(_ id: TerminalID) -> Bool { (writtenIn ?? selected) == id }

    /// Shows a file as a tab. A file is one tab, beside the Terminal it was
    /// opened from last.
    func showDocument(_ draft: ProjectDraft, in terminal: Terminal) {
        guard terminals[terminal.id] === terminal else { return }
        if !terminal.projectDrafts.contains(where: { $0 === draft }) {
            for other in terminals.values { other.projectDrafts.removeAll { $0 === draft } }
            terminal.projectDrafts.insert(draft, at: 0)
        }
        terminal.opens(draft)
        terminal.endKeyPresses()
        terminal.keyboard = false
        if terminal.isFinding { terminal.endFind() }
        fullScreen = false
        select(terminal.id, document: draft.id)
    }

    /// Closes a file's tab. What is written in it stays a draft on this
    /// device: opening the file again, or the draft in Files, goes on with it.
    func closeDocument(_ draft: ProjectDraft, in terminal: Terminal) {
        guard terminals[terminal.id] === terminal else { return }
        terminal.projectDrafts.removeAll { $0 === draft }
        if documentID == draft.id { select(terminal.id) }
    }

    /// What came into view `beside` what was in it takes its form. So does the
    /// tab that the app opens on: it is in front before the computer has said
    /// anything of it.
    private func enterTalks(beside inView: Set<TerminalID>) {
        for id in group?.ids ?? [] where !inView.contains(id) || terminals[id]?.talkEntered == false { enterTalk(id) }
    }

    private func select(_ id: TerminalID, document: UUID?) {
        guard let terminal = terminals[id] else { return }
        markUnread(id, false)
        // Tapping the active tab is also an explicit choice. The pending
        // terminal can finish opening in the background.
        selectedTerminal?.pendingOpen = nil
        documentID = document
        projects.remember(id, on: self)
        let previousSize = showing && group?.ids.count == 1 ? selectedTerminal?.grid : nil
        // A tab in view already, the one in front or a pane beside it, keeps
        // its view; the panes that come into view with it take their form.
        let inView = Set(group?.ids ?? [])
        if selected != id {
            waitingForGrid = nil
            lostAt = nil
            if let old = selectedTerminal {
                if old.keyboard && Preferences.shared.keyBar.keepKeyboard { terminals[id]?.keyboard = true }
                old.endKeyPresses()
                old.keyboard = false
                old.modifiers = 0
                old.locked = 0
            }
            selected = id
            if let previousSize, group?.ids.count == 1, !terminal.raw {
                // A single pane occupies the same slot after a swipe.
                // Tell the host before UIKit lays it out again.
                terminal.grid = previousSize
            }
            saveSelection()
        }
        enterTalks(beside: inView)
        // The sidebar may reveal a hidden workspace synchronously in
        // onSelect. Let the first visible reconciliation claim it once.
        fitOnShow = true
        reconcile()
        onSelect?()
        guard canInteract, showing, profile.mode == .moonship, let bridge else { return }
        selectionCheck?.cancel()
        selectionCheck = Task { [weak self, weak bridge] in
            guard let bridge, !Task.isCancelled else { return }
            do {
                let reply = try await bridge.request(.focus(id))
                guard reply == .done, !Task.isCancelled, bridge.usesLegacySizing else { return }
                try await Task.sleep(for: .milliseconds(120))
                guard let self, self.bridge === bridge, selected == id, canInteract, showing else { return }
                for pane in group?.ids ?? [] { terminals[pane]?.settleSelection() }
            } catch {
                guard let self, !Task.isCancelled, self.bridge === bridge, online else { return }
                notice = error.localizedDescription
            }
        }
    }

    // Opening a workspace or selecting a pane targets this display. The stream
    // can still be connecting. Consume it once, after the first visible
    // attachments, never on passive layout refreshes or network changes.
    @ObservationIgnored private var fitOnShow = false

    var showing = false {
        didSet {
            if showing != oldValue { fitOnShow = showing }
            bridge?.interactive = watched
            if !showing {
                selectionCheck?.cancel()
                if !measured { cancelUpgrade() }
                waitingForGrid = nil
                lostAt = nil
            }
        }
    }
    /// How many pages in front say how this computer is connected. With no
    /// Terminal in sight its second connection rests and the way over to
    /// Direct waits, and such a page could only ever say so.
    @ObservationIgnored var measuring = 0 {
        didSet {
            guard (measuring > 0) != (oldValue > 0) else { return }
            bridge?.interactive = watched
            if !watched { cancelUpgrade() }
            standby.setVisible(wantsStandby)
        }
    }
    private var measured: Bool { measuring > 0 }
    /// Its work is in sight, or a page about its connection.
    private var watched: Bool { showing || measured }
    /// A second connection is worth its login beside a Terminal in sight, and
    /// while its page is read.
    var wantsStandby: Bool {
        profile.usesStandby && !background && online && (measured || showing && !visible.isEmpty)
    }
    func reconcile() {
        let next = (showing && online) ? group?.ids ?? [] : []
        for id in visible where !next.contains(id) {
            if profile.mode == .moonship { terminals[id]?.detach() } else { terminals[id]?.setPreviewOnly(false) }
        }
        visible = next
        for id in next { if let terminal = terminals[id] { place(terminal) } }
        claimOnShow()
        for id in next {
            guard let terminal = terminals[id] else { continue }
            if profile.mode == .moonship { terminal.attach() } else { terminal.restoreSize() }
        }
        guard profile.mode == .moonship else { return }
        standby.setVisible(wantsStandby)
        recent.removeAll { next.contains($0) || terminals[$0] == nil }
        recent.append(contentsOf: next)
        trimCache()
        focusChanged()
        readInFront()
    }

    /// An editor or transcript in a terminal's place can keep the current
    /// snapshot, but has no input responder or cell grid to claim the desktop
    /// size. Nor has a chat.
    func place(_ terminal: Terminal) {
        terminal.setPreviewOnly(activeDocument != nil || terminal.showingChat)
        terminal.cover(terminal.showsChatView && !terminal.isFinding)
    }

    /// Whoever comes to the work has what they see of it in the size of this
    /// screen: at once, or with the first word on the next line.
    private func claimOnShow() {
        guard fitOnShow, profile.mode == .moonship, let selected, visible.contains(selected),
            terminals[selected] != nil
        else { return }
        fitOnShow = false
        for id in group?.ids ?? [] { terminals[id]?.comes() }
    }

    /// The app's window has another size: the phone was folded or turned, or
    /// stands beside another app.
    func reshaped() { for terminal in terminals.values { terminal.reshaped() } }

    /// The panel beside the work comes or goes, and the work with it.
    func slides() { for id in visible { terminals[id]?.slides() } }

    /// The person turns to the work again, and it was there all the time: a
    /// sheet lay over it, or the app switcher.
    func attended() { for id in visible { terminals[id]?.attended() } }

    /// What comes in the session in front while the person looks at it is
    /// read, and waits for them no longer: its computer is told so, once each
    /// time. Not by choosing that session once more: a window there goes along
    /// with that, from under who types in it. A computer that does not know
    /// the word has it wait until the session is opened again.
    func readInFront() {
        toldSeen.formIntersection(layout.unseen)
        guard showing, canInteract, activeDocument == nil, layout.list != nil, let selected,
            layout.unseen.contains(selected), inSight?() != false, let bridge, bridge.ready,
            toldSeen.insert(selected).inserted
        else { return }
        _ = try? bridge.subscribe(.list(["seen", String(selected)]), single: true) { _ in }
    }

    func trimCache(aggressive: Bool = false) {
        let limit = aggressive ? visible.count : max(visible.count, 6)
        while recent.count > limit {
            let old = recent.removeFirst()
            if !visible.contains(old) { terminals[old]?.purgeScreen() }
        }
    }

    private func focusChanged() {
        guard let bridge, bridge.ready else {
            focusedTerminal = nil
            return
        }
        let now = showing && canInteract && activeDocument == nil ? selected : nil
        guard now != focusedTerminal else { return }
        if let old = focusedTerminal, terminals[old] != nil {
            _ = try? bridge.subscribe(.focused(old, false), single: true) { _ in }
        }
        if let now {
            _ = try? bridge.subscribe(.focused(now, true), single: true) { _ in }
        }
        focusedTerminal = now
    }

    func request(_ command: Request) async throws -> Reply {
        guard canInteract, let bridge else { throw BridgeFailure.disconnected }
        let result = try await bridge.request(command)
        guard self.bridge === bridge else { throw BridgeFailure.disconnected }
        return result
    }

    /// `opened`: called with what was opened, once it is in front.
    func perform(_ command: Request, opening: TerminalOpening? = nil, opened: ((Terminal) -> Void)? = nil) {
        if profile.mode != .moonship {
            changeShell(command)
            return
        }
        let token = generation
        Task {
            defer { opening?.finish() }
            do {
                guard token == generation, opening?.current != false else { return }
                let reply = try await request(command)
                switch command {
                case .open(let words, _), .openIn(_, let words, _): await awaitOpened(reply, of: words)
                default: break
                }
                if token == generation, opening?.shouldSelect == true, case .opened(let id) = reply {
                    selectOpened(id)
                    if let terminal = terminals[id] { opened?(terminal) }
                }
            } catch { if token == generation && online { notice = error.localizedDescription } }
        }
    }

    func open(_ command: Request, opened: ((Terminal) -> Void)? = nil) {
        guard profile.mode == .moonship else { return changeShell(command) }
        guard let opening = TerminalOpening(on: self, from: selectedTerminal) else { return }
        perform(command, opening: opening, opened: opened)
    }

    // The reply and the Sidebar are different streams. Either can win: what
    // was opened in a Terminal comes in front as that Terminal, also where its
    // conversation is named by then. Come back to, it is shown as any other.
    func selectOpened(_ id: TerminalID) {
        let terminal = terminals[id] ?? Terminal(id: id, host: self)
        terminals[id] = terminal
        zoomed = false
        fullScreen = false
        let form = terminal.talkForm
        terminal.talkForm = form ?? .terminal
        select(id)
        terminal.talkForm = form
    }

    func resumeNewKeeper() {
        for browser in browsers { browser.reset() }
        profile.forgetSession()
        clearWorkspace()
        changed?()
        connect()
    }

    /// Its window is told nothing of it any more.
    func release() {
        (changed, onSelect, inSight, onStatus, onUnclosed) = (nil, nil, nil, nil, nil)
        (onLeave, onListed) = (nil, nil)
        (arrived, left, neighbours.heard) = (nil, nil, nil)
    }

    func disconnect(permanent: Bool = true) {
        generation = UUID()
        userStopped = permanent
        misses = 0
        link?.cancel()
        link = nil
        teardown(keepingMosh: !permanent && profile.usesMosh && state == .suspended)
        if permanent {
            requestDirect = false
            turnedAway = false
            keeperLoss = nil
            detail = nil
            directRetry = DirectRetry()
            lostAt = nil
            roundTrips = TimingSamples()
            waitingForGrid = nil
            lastRecoveryMs = nil
            errorCount = 0
            health = ConnectionHealth()
            modelLists = [:]
            temporaryCredential = nil
            pendingStorage = nil
            for terminal in terminals.values { terminal.keyboard = false }
            for browser in browsers { browser.reset() }
        }
        state = .idle
        if permanent { left?() }
    }

    private func teardown(keepingMosh: Bool = false, keepingTools: Bool = false) {
        selectionCheck?.cancel()
        selectionCheck = nil
        enrollment?.cancel()
        enrollment = nil
        cancelUpgrade()
        standby.reset(clearCount: userStopped)
        projects.disconnect()
        conversations.disconnect()
        neighbours.stop()
        connectionID = UUID()
        earlyScreen?.detach(lost: true)
        earlyScreen = nil
        checkingSince = nil
        checking = false
        healthCheck?.cancel()
        healthCheck = nil
        activeProbe?.cancel()
        activeProbe = nil
        (focusedTerminal, toldSeen) = (nil, [])
        for terminal in terminals.values where !keepingMosh || terminal.roaming == nil { terminal.detach(lost: true) }
        visible = []
        let old = bridge
        bridge = nil
        old?.close()
        auxiliary?.cancel()
        auxiliary = nil
        directFiles?.close()
        directFiles = nil
        directDestination = nil
        crossingFiles?.close()
        (crossingFiles, crossing) = (nil, nil)
        if !keepingTools {
            ssh?.close()
            ssh = nil
            toolsEndpoint = nil
            toolsRetry = StandbyRetry()
        }
        latency = nil
        liveSince = nil
        pendingShells = false
    }

    func active(_ active: Bool) {
        let returning = background
        background = !active
        if !active || returning { fitOnShow = active && showing }
        for terminal in terminals.values { terminal.roaming?.setBackground(!active) }
        if !active {
            selectionCheck?.cancel()
            cancelUpgrade()
            waitingForGrid = nil
            lostAt = nil
            healthCheck?.cancel()
            healthCheck = nil
            activeProbe?.cancel()
            activeProbe = nil
            checkingSince = nil
            checking = false
            bridge?.pauseHeartbeat()
            focusChanged()
            standby.setVisible(false)
            for id in visible {
                terminals[id]?.endKeyPresses()
                terminals[id]?.goesBehind()
            }
            earlyScreen?.goesBehind()
        } else if online && returning {
            verifyPath()
            claimOnShow()
        } else if state == .suspended && !userStopped {
            connect()
        } else if returning && state == .dialing {
            // The app may have left the foreground between SSH login
            // and the first verified sidebar, before "online" was set.
            bridge?.probe(fresh: true)
        }
    }

    // Keep the last complete screen while checking the existing link.
    // A pong queued before suspension cannot authorize new input.
    private func verifyPath() {
        guard !background, online, !checking, bridge?.ready == true || ssh != nil else { return }
        let current = connectionID
        checkingSince = .now
        record(.verifying)
        checking = true
        if let bridge, bridge.ready {
            bridge.probe(fresh: true)
        } else if let ssh {
            activeProbe = Task { [weak self] in
                do {
                    let before = ContinuousClock.now
                    try await ssh.probe()
                    guard !Task.isCancelled, let self, self.ssh === ssh, checking else { return }
                    activeProbe = nil
                    let elapsed = before.duration(to: .now).components
                    let ms = Double(elapsed.seconds) * 1000 + Double(elapsed.attoseconds) / 1e15
                    latency = ms
                    roundTrips.add(ms)
                    healthCheck?.cancel()
                    healthCheck = nil
                    record(.verified, duration: Self.elapsed(since: checkingSince))
                    checkingSince = nil
                    checking = false
                    startPendingShells()
                    reconcile()
                } catch { if !Task.isCancelled, self?.ssh === ssh { ssh.close() } }
            }
        }
        let pendingInput = bridge?.hasPendingKeys == true
        let grace = pendingInput ? 5_000 : min(2500, max(700, Int((latency ?? 80) * 6)))
        healthCheck = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(grace))
            guard !Task.isCancelled, let self, current == connectionID, checking else { return }
            record(.verificationFailed, duration: Self.elapsed(since: checkingSince))
            if let bridge { bridge.close(BridgeFailure.timeout) } else { ssh?.close() }
        }
    }

    func retryIfWaiting() {
        if !userStopped && !background {
            roadSilent = false
            if state == .suspended {
                connect()
            } else if online, !checking {
                if directDestination == nil { directRetry.pathChanged() }
                // A satisfied path notification can just be an update
                // from a VPN. Keep the authenticated stream usable and
                // don't restart its outstanding ping or its deadline.
                if let bridge {
                    bridge.probe()
                } else if let ssh, activeProbe == nil {
                    activeProbe = Task { [weak self] in
                        defer { if !Task.isCancelled { self?.activeProbe = nil } }
                        do { try await ssh.probe() } catch { if !Task.isCancelled, self?.ssh === ssh { ssh.close() } }
                    }
                }
            }
        }
    }
}

/// The third column of a wide screen (0.31): Changes, the pull request,
/// what a chat is (About), and the project's files.
enum InspectorTool: String, Codable { case changes, pull, about, files }

/// The alerts of a computer's Terminals whose status a reader of before
/// shows as an error: each waits for the next Sidebar answer, or three
/// seconds, whichever comes first, for the plans it tells. A plan's stop
/// sent its status first is then alerted in its own words, never as an
/// error. Any other alert goes at once.
@MainActor final class HeldAlerts {
    var tell: (Facts) -> Void = { _ in }
    let wait: Duration
    private var held = [TerminalID: Facts]()
    private var timers = [TerminalID: Task<Void, Never>]()

    init(wait: Duration = .seconds(3)) { self.wait = wait }

    /// A status to alert: one of an error waits, any other goes now, and so
    /// does that an agent did not wake.
    func status(_ facts: Facts) {
        guard facts.attentionStatus == "error", facts.sleep != .notWoken else {
            drop(facts.id)
            return tell(facts)
        }
        held[facts.id] = facts
        guard timers[facts.id] == nil else { return }
        timers[facts.id] = Task { [weak self, wait] in
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled else { return }
            self?.release(facts.id)
        }
    }

    func holds(_ id: TerminalID) -> Bool { held[id] != nil }

    /// What waits is said no more: its Terminal went on.
    func drop(_ id: TerminalID) {
        timers.removeValue(forKey: id)?.cancel()
        held[id] = nil
    }

    /// A Sidebar answer was read: everything that waited goes, in order.
    func release() {
        for id in held.keys.sorted() { release(id) }
    }

    private func release(_ id: TerminalID) {
        timers.removeValue(forKey: id)?.cancel()
        if let facts = held.removeValue(forKey: id) { tell(facts) }
    }
}
