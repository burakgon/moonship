import Foundation
import LocalAuthentication
import MoonshipBridge
import MoonshipLink
import Network
import SwiftUI
import UserNotifications

enum Panel: Identifiable {
    case settings
    /// Adding a computer, from its first step to its last: see ``Adding``. Or
    /// the address `of` one that is reached through another so far.
    case add(AddWay, of: UUID? = nil)
    /// The name and address of a computer that is there.
    case computer(UUID)
    case login(UUID)
    /// A new tab, asked first who works in it and with what.
    case options(UUID)
    /// The branches new work can start from.
    case branches
    /// What new work can be begun in, or the folder it goes to.
    case startFrom(StartOpens)
    case delete(UUID, ProjectWorkspace)
    /// The conversations of a computer's agents, to go on with one.
    case resume(UUID)
    case browser(UUID)
    case live(UUID)
    case send(UUID, TerminalID)
    /// A name for a tab, a workspace or a project, or for a session.
    case name(NameAsked)
    /// A tab, and those that close as one with it.
    case close(UUID, TerminalID, with: [TerminalID] = [])
    /// The computers, over a window that has no places yet.
    case connections
    /// One computer's page, where it needs its person before it connects.
    case connection(UUID)
    case sessions(UUID)
    case copyMode(UUID, TerminalID)
    /// An agent asks to change what a phone reaches.
    case asked(AskedChange)
    /// Who hears a person who talks instead of typing, and in which language.
    case talk

    /// A sheet, a cover, or one of the system's questions, which
    /// `NameQuestion` and `CloseQuestion` ask.
    enum Presentation { case sheet, fullScreen, question }

    var presentation: Presentation {
        switch self {
        case .browser, .live: .fullScreen
        case .name, .close: .question
        default: .sheet
        }
    }

    /// It comes back once the app is unlocked. What goes for good is asked
    /// anew, and a password is written anew.
    var returns: Bool {
        switch self {
        case .login, .delete, .close: false
        default: true
        }
    }

    var ownsNavigation: Bool {
        switch self {
        // A page of More, or the first step of adding, brings the pages under it.
        case .live, .connections, .connection, .settings, .add, .startFrom: true
        default: false
        }
    }

    /// A list or page that is often short: the sheet is as tall as it is,
    /// a card in the middle of a wide screen.
    var fits: Bool {
        switch self {
        case .connections, .sessions, .computer, .asked, .talk: true
        default: false
        }
    }

    /// The computer it is about, where it is about one.
    var computer: UUID? {
        switch self {
        case .computer(let id), .login(let id), .options(let id), .resume(let id), .browser(let id), .live(let id),
            .connection(let id), .sessions(let id):
            id
        case .delete(let id, _): id
        case .send(let id, _), .close(let id, _, _), .copyMode(let id, _): id
        case .name(let asked): asked.computer
        case .asked(let asked): asked.host
        case .add(_, let id): id
        case .settings, .branches, .connections, .startFrom, .talk: nil
        }
    }

    /// A short form over the list, drawn as the mock-up's card.
    var isCard: Bool { if case .delete = self { true } else { false } }

    var id: String { String(describing: self) }
}

/// Handoff state and all Terminal objects live above the split view. A new
/// safe area or size class must never create a different SSH destination.
@MainActor @Observable
final class Fleet {
    var computers = [Computer]()
    var searchRequested = 0
    var focused: UUID?
    var current: Computer? { computers.first { $0.id == focused } }
    var currentTerminal: Terminal? { current?.selectedTerminal }

    /// What became of the computers on this phone, or why it did not, said for
    /// a moment over whatever is in front: see ``NetworkNews``.
    var news: Said?
    /// Computers that are being put on this phone.
    var arrival: Arrival?
    /// The questions of agents that came up here: none does so by itself a
    /// second time.
    var seen = Set<AskedChange>()

    func needsAccount(_ host: Computer) -> Bool {
        computers.contains {
            $0 !== host && $0.profile.name.localizedCaseInsensitiveCompare(host.profile.name) == .orderedSame
        }
    }

    func computerName(_ host: Computer) -> String {
        needsAccount(host) ? host.profile.name + " · " + account(of: host) : host.profile.name
    }

    /// What is being written for new work, kept while its page is closed.
    let startDraft = StartDraft()
    /// The conversation without a project that is, or was last, on its way to one.
    var turning: Turning?
    /// Those that are being taken back from there.
    var turningBack = Set<WorkRoute>()
    /// Files or photos being picked for the words of a field.
    let picker = FilePicker()
    /// What is done once it was chosen who hears (`Panel.talk`).
    @ObservationIgnored var talkBegins: (() -> Void)?
    /// The page of new work stands where the session does: a conversation
    /// that has not begun. Any session that comes in front takes its place.
    var newWork = false {
        didSet { if oldValue != newWork { updateVisibility() } }
    }
    /// A scheduled task's form as it is being written (0.30), and each
    /// computer's tasks as last read.
    let taskDraft = TaskDraft()
    /// What the Tasks place has open.
    let tasksPlace = TasksPlace()
    let morePlace = MorePlace()
    /// How this window's list stands: its order, and what a hand did there.
    let list = ListKeeper()
    /// The person's hand on this window.
    let hand: ListHand
    /// What is being written in the window's sheets and questions.
    let forms = FormWords()
    /// A computer that is being added, as far as that has come.
    let adding = Adding()
    /// The place in front: the selection of the window's tab view (0.32).
    /// Only the agents' list and the inbox show the work beside them.
    var homeTab = HomeTab.agents {
        didSet {
            guard oldValue != homeTab else { return }
            if oldValue.holdsWork { left[oldValue] = compactColumn }
            updateVisibility()
            // What was left is as it was once they are left again.
            inboxStands = homeTab == .inbox
            if inboxStands || oldValue == .inbox { settleList() }
        }
    }
    /// The column that each place which holds the work was left with.
    @ObservationIgnored private var left = [HomeTab: NavigationSplitViewColumn]()
    var taskBooks = [UUID: TaskBook]()
    /// The tab that closes, and one that did not as its connection was lost.
    var pendingClose: DeferredClose?
    var unclosed: Unclosed?
    var panel: Panel? {
        didSet {
            if panel != nil, oldValue == nil { currentTerminal?.endKeyPresses() }
            if panel != nil { finishClose() }
            // It stands in the place of the question about a link, or about
            // what an agent would lose.
            if panel != nil { (link, losing) = (nil, nil) }
            if locked {
                behindLock = nil
            } else if panel?.id != oldValue?.id {
                // One that is opened begins at its first page, with nothing chosen.
                if panel != nil { forms.pages.path = [] }
                if case .options = panel { forms.tab = TabChoice() }
                // Adding ends with the sheet it stood in, or over.
                adding.over = false
                if case .add(let way, let host) = panel { adding.begin(way, for: host) }
            }
        }
    }
    /// What stood over the work as the app was locked: its place is empty
    /// until it is unlocked. Whatever closes a sheet meanwhile closes it too.
    @ObservationIgnored private var behindLock: Panel?

    /// This sheet is open, or was as the app was locked.
    func stands(_ sheet: Panel) -> Bool { panel?.id == sheet.id || behindLock?.id == sheet.id }

    /// What this sheet was opened for is done.
    func close(_ done: Panel) { if stands(done) { panel = nil } }

    /// The pages open over a session, such as its changes: the path of the
    /// stack the work stands in. It is the window's, so that they stay open
    /// while the device folds, opens or turns. Read it as `openPages`.
    var pages = [WorkRoute]() {
        didSet {
            guard !pages.isEmpty else { return }
            if oldValue.isEmpty {
                currentTerminal?.endKeyPresses()
                currentTerminal?.keyboard = false
            }
            finishClose()
        }
    }
    /// The column of a wide screen shows Changes and the pull request beside
    /// the work: they open there rather than over it.
    var pagesInColumn = false

    /// A sheet, a cover or a picker stands over the session. The keyboard is
    /// only lent to it: the session has it again once that is gone.
    var covered: Bool {
        guard let panel else { return picker.source != nil }
        return panel.presentation != .question
    }

    func cancelCloseConfirmation() {
        guard case .close = panel else { return }
        panel = nil
    }
    var notice: String?
    /// What is told over the window until it is put away: a notice of its
    /// own, else that of the computer in front. What a computer said of it
    /// stands there in this device's language.
    func told(_ words: ChatWords = .shared) -> String? { (notice ?? current?.notice).map(words.sentences) }
    var formQuestion: FormQuestion?
    /// The link that was tapped, while it is asked where it opens.
    var link: PressedLink?
    /// The agent that would lose something by its sleep, while that is asked.
    var losing: Losing?
    /// What a session says of itself for a moment.
    var said: SessionNotice?
    /// What a compact window shows of a place that holds the work: its list
    /// or the work. The split views' preferred compact column (0.32).
    var compactColumn: NavigationSplitViewColumn = .sidebar {
        didSet {
            guard oldValue != compactColumn else { return }
            updateVisibility()
            newWorkLeft()
        }
    }
    /// Whether the session is in sight: in a place that holds it, beside the
    /// list or over it, and not under the page of new work.
    var showsDetail: Bool { homeTab.holdsWork && (expanded || compactColumn == .detail) && !newWork }
    /// The work beside the list is this computer's, and has the way to it
    /// where it is not reached: a list of that one computer needs none.
    func workConnects(_ host: Computer?) -> Bool {
        guard expanded, homeTab.holdsWork, let host else { return false }
        return (newWork ? StartNow(self).computer : current) === host
    }

    /// What a compact window shows of a place that holds the work. Out of
    /// sight it stays as it was left: the system tells of a change made there
    /// only as the place comes back, and that would be taken for the person's
    /// own way to the list, with the session on the screen.
    func column(of place: HomeTab) -> NavigationSplitViewColumn {
        homeTab == place ? compactColumn : left[place] ?? .sidebar
    }

    /// Goes to a place by its button: it is there as it was left. On a wide
    /// screen the session stands beside either list, and stays in front as
    /// the device is folded.
    func go(to place: HomeTab) {
        guard place != homeTab else { return }
        let (old, column) = (homeTab, compactColumn)
        // Before the place itself, so that no session is in sight between.
        if place.holdsWork, !expanded { compactColumn = left[place] ?? .sidebar }
        homeTab = place
        if old.holdsWork { left[old] = column }
    }

    private func updateVisibility() {
        guard let host = current, host.showing != showsDetail else { return }
        host.showing = showsDetail
        if !showsDetail { host.selectedTerminal?.keyboard = false }
        host.reconcile()
    }
    /// What the split views with the work show of their list. The system says
    /// it too: as a finger draws the list in or out, and as a window folds.
    var visibility: NavigationSplitViewVisibility = .all
    /// The list was put away from beside the session. It stays so over a fold
    /// and a turn, and the next window, or the app as it starts again, begins
    /// as this one was left.
    private(set) var listAway = UserDefaults.standard.bool(forKey: "list-away")
    /// The notifications' list is there, whatever was left, until somebody puts it
    /// away: it is what a person goes there for.
    private var inboxStands = false
    /// It is away now: with no session there the list is, whatever was left.
    var workAlone: Bool { listAway && !inboxStands && current?.selectedTerminal != nil }

    /// Puts the list away from beside the session, or brings it back. Where it is
    /// so already it is nobody's wish: the system says that too.
    func putList(away: Bool) {
        if away != workAlone {
            inboxStands = false
            if listAway != away {
                listAway = away
                UserDefaults.standard.set(away, forKey: "list-away")
            }
        }
        settleList()
    }

    /// When the window came to the width it has.
    @ObservationIgnored var resized = ContinuousClock.now

    /// The system tells what it shows of the list. While the window is as wide
    /// as it was, that is a person, with the system's sign for it or a finger.
    /// As it folds or turns, it is nobody's wish: the list is as it was left.
    /// The moment that it was told in counts. The pause is for a fold that comes
    /// only then, and on a busy phone it lasts longer than it is asked to.
    @discardableResult func hear(
        of visibility: NavigationSplitViewVisibility,
        pause: @escaping @MainActor () async -> Void = { try? await Task.sleep(for: .milliseconds(500)) }
    ) -> Task<Void, Never> {
        self.visibility = visibility
        let since = resized
        let still = since.duration(to: .now) > .milliseconds(500)
        return Task {
            await pause()
            guard expanded, self.visibility == visibility, let host = current, !host.fullScreen,
                host.selectedTerminal != nil
            else { return }
            if still, since == resized { putList(away: visibility == .detailOnly) } else { settleList() }
        }
    }

    /// Shows the list as it is to be.
    func settleList() {
        let next = workAlone ? NavigationSplitViewVisibility.detailOnly : .all
        if visibility != next { withAnimation { visibility = next } }
    }
    var locked = Preferences.shared.lock
    var expanded = false
    /// The window is as wide as a tablet's (about 1000 points): the work
    /// stands in it as a card. On a folding phone's inner screen it fills all
    /// that the list leaves (0.32).
    var wide = false
    /// The window is short: one thin line at the top of the work.
    var short = false
    /// The bars' buttons stand in a column at the side, as on a Duo's
    /// cover: the ones a thumb uses most go to its foot.
    var sideBar = false

    var roomForPanes = false {
        didSet {
            guard oldValue != roomForPanes else { return }
            current?.roomForPanes = roomForPanes
            current?.reconcile()
        }
    }
    var started = false
    var loadFailure: String?
    var suspended = false
    private var activeScene = false
    var acceptsNavigation: Bool { activeScene && started && !finished && !locked && !suspended }
    private(set) var finished = false
    @ObservationIgnored private var authentication: LAContext?
    @ObservationIgnored let target: WorkspaceTarget?
    @ObservationIgnored let windows: ProfileWindows
    @ObservationIgnored private var registered = false
    @ObservationIgnored private let monitor = NWPathMonitor()
    @ObservationIgnored private var persistence: Task<Void, Never>?
    @ObservationIgnored var panelDismissed: (() -> Void)?

    init(target: WorkspaceTarget? = nil, windows: ProfileWindows = .shared) {
        self.target = target
        self.windows = windows
        hand = ListHand(list)
        startDraft.acted = { [weak self] in
            for host in self?.computers ?? [] { host.opensBehind = true }
        }
    }

    func shutdown() {
        guard !finished else { return }
        finished = true
        startDraft.close()
        adding.stop()
        cancelClose()
        authentication?.invalidate()
        authentication = nil
        monitor.cancel()
        if registered && persistence != nil { try? save() }
        persistence?.cancel()
        persistence = nil
        windows.detach(self)
        registered = false
        for host in computers {
            host.flushDrafts()
            host.release()
            host.lookup = nil
            host.disconnect()
        }
    }

    func start() {
        guard !locked, !started, !finished else { return }
        loadFailure = nil
        StartForm.settle()
        do {
            #if DEBUG && targetEnvironment(simulator)
                if try openFixtureIfRequested() { return }
            #endif
            let other = windows.active
            other?.keepLists()
            list.returned()
            let profiles = try other?.computers.map(\.profile) ?? Vault.read([Profile].self, "profiles") ?? []
            for p in profiles {
                let host = add(p)
                host.stands(with: KeptLists.of(host.id)?.tabs ?? [])
                if !p.automatic, p.ways.isEmpty, p.activeDirect == nil, !p.lapsed,
                    try Vault.read(Credential.self, p.key) == nil
                {
                    host.state = .login
                }
            }
            windows.attach(self)
            registered = true
            started = true
            // Before a computer is tried: some are reached that way alone.
            PhoneTailnet.shared.begin()
            // Made once, before a computer asks who this is.
            _ = try? ThisPhone.shared.known()
            settleDeparted()
            forgetIssues()
            restoreNewWork()
            let last = UserDefaults.standard.string(forKey: "last-computer")
            let requested = computers.first { target?.resolves($0.profile) == true }
            requested?.selected = target?.terminal
            if let requested, let tab = requested.selected { requested.enterTalk(tab) }
            focused = requested?.id ?? computers.first { $0.id.uuidString == last }?.id ?? computers.first?.id
            for host in computers {
                host.showing = host.id == focused && showsDetail
                // Do not start extra raw shells in a second window.
                let wanted = requested != nil ? requested === host : (other == nil || host.profile.mode == .moonship)
                if wanted && host.profile.automatic && !host.letGo && host.state != .login { host.connect() }
            }
            if requested?.selected != nil {
                compactColumn = .detail
            }
            monitor.pathUpdateHandler = { [weak self] path in
                let available = path.status == .satisfied
                let constrained = !available || path.isConstrained
                Task { @MainActor in
                    guard let self, !self.finished else { return }
                    PhoneTailnet.shared.woken()
                    for host in self.computers {
                        host.constrainedPath = constrained
                        if available && !self.locked { host.retryIfWaiting() }
                    }
                }
            }
            monitor.start(queue: DispatchQueue(label: "com.bgnresearch.moonship.paths", qos: .utility))
            lookForDelivered(starting: true)
        } catch {
            computers.removeAll()
            loadFailure = error.localizedDescription
        }
    }

    /// The QR authenticates the Mac's leaf, not an SSH daemon. Never add
    /// a fingerprint, share a password or replace a saved route on scan.
    func invitationTarget(_ offer: LinkInvitation) throws -> Computer? {
        try offer.validate()
        switch invitationMatch(offer) {
        case .new: return nil
        case .saved(let host): return host
        case .differentIdentity:
            throw BridgeFailure.changedDevice
        }
    }

    /// Which saved computer an invitation is of, by the certificate it names
    /// or by its account and address. One that is known by another identity,
    /// or two that it could be, are never taken for it.
    func invitationMatch(_ offer: LinkInvitation) -> PairingMatch {
        let names = [offer.host, offer.alternate].compactMap { $0 }
        var match: Computer?
        for host in computers
        where host.profile.mode == .moonship && host.profile.route == nil
            && host.profile.endpoint.user == offer.user
        {
            let saved = host.profile
            let address = saved.routes.contains { endpoint in
                names.contains { $0.caseInsensitiveCompare(endpoint.host) == .orderedSame }
            }
            let known = saved.directAccess?.ticket.server == offer.server
            guard address || known else { continue }
            guard known || saved.unmet || (saved.direct == nil && saved.installation != nil), match == nil else {
                return .differentIdentity(host)
            }
            match = host
        }
        return match.map(PairingMatch.saved) ?? .new
    }

    /// The computer that a pairing was made with: only after both sides
    /// showed the same digits, and only if it is the one that was reviewed.
    func acceptDirect(_ offer: LinkInvitation, ticket: LinkTicket, installation: Data, expected: UUID?) throws
        -> Computer
    {
        let saved = try invitationTarget(offer)
        guard !finished, !locked, ticket.valid, ticket.server == offer.server, installation.count == 16,
            saved?.id == expected, saved?.profile.installation.map({ $0 == installation }) ?? true
        else { throw BridgeFailure.changedDevice }
        let original = saved?.profile
        // One that is reached through another so far stays the one it is.
        let through = saved == nil ? on(installation).flatMap { $0.profile.byItself ? nil : $0 } : nil
        let new = Profile(
            name: offer.name, endpoint: Endpoint(host: offer.host, user: offer.user), alternate: offer.alternate ?? "")
        var profile = original ?? through?.profile.gaining(new) ?? new
        profile.installation = installation
        var access = DirectAccess(ticket: ticket, user: offer.user, device: installation)
        if let previous = original, !previous.routes.contains(where: { $0.host == offer.host }) {
            access.preferred = offer.host
        }
        profile.direct = access
        guard profile.canSave, profile.activeDirect == access else { throw BridgeFailure.malformed }
        // Commit to this device before moving the active view to a new transport.
        var profiles = computers.map(\.profile)
        if let index = profiles.firstIndex(where: { $0.id == profile.id }) {
            profiles[index] = profile
        } else {
            profiles.append(profile)
        }
        if registered { try Vault.save(profiles, "profiles") }
        let target = saved ?? through ?? add(profile)
        target.requestDirect = false
        target.profile = profile
        if registered { windows.publish(self) }
        settleDelivered(with: target)
        return target
    }

    enum PairingMatch {
        case new
        case saved(Computer)
        case differentIdentity(Computer)
    }

    struct PairingRoute: Equatable {
        let computer: UUID
        let address: String
    }

    /// Check both addresses. A card may put a known computer second.
    /// A conflicting identity on either address must never be hidden by
    /// a match on the other address.
    func pairingMatch(_ card: Pairing) -> PairingMatch {
        var saved: Computer?
        let account = card.endpoint
        let keys = Set(account.fingerprints)
        for host in computers where host.profile.mode == .moonship && host.profile.route == nil {
            let current = host.profile.endpoint
            guard current.user == account.user, current.port == account.port else { continue }
            let primary = host.profile.routes.contains { $0.host.caseInsensitiveCompare(account.host) == .orderedSame }
            let secondary = host.profile.routes.contains {
                $0.host.caseInsensitiveCompare(card.alternate ?? "") == .orderedSame
            }
            guard primary || secondary else { continue }
            // One that was never reached, or by Moonship Direct alone, has no
            // SSH key yet that this one could differ from.
            guard current.fingerprints.isEmpty || !keys.isDisjoint(with: current.fingerprints) else {
                return .differentIdentity(host)
            }
            if saved == nil || primary { saved = host }
        }
        return saved.map(PairingMatch.saved) ?? .new
    }

    /// Offer an additional route only when the two addresses belong to
    /// a single saved profile, and only where the card's keys are its own or
    /// become so. A scan cannot replace a manually set route.
    func pairingRoute(_ card: Pairing) -> PairingRoute? {
        guard let alternate = card.alternate, !alternate.isEmpty,
            case .saved(let host) = pairingMatch(card), host.profile.alternate.isEmpty,
            host.profile.unmet || !host.profile.endpoint.fingerprints.isEmpty
        else { return nil }
        let primary = card.endpoint.host
        let other = host.profile.endpoint.host.caseInsensitiveCompare(primary) == .orderedSame ? alternate : primary
        guard primary.caseInsensitiveCompare(alternate) != .orderedSame,
            !computers.contains(where: { peer in
                peer !== host && peer.profile.mode == .moonship && peer.profile.route == nil
                    && peer.profile.endpoint.user == card.endpoint.user
                    && peer.profile.endpoint.port == card.endpoint.port
                    && peer.profile.routes.contains { $0.host.caseInsensitiveCompare(other) == .orderedSame }
            })
        else { return nil }
        return PairingRoute(computer: host.id, address: other)
    }

    /// The computer of a card, added where it is new. Only called after the
    /// person has reviewed the account and address.
    @discardableResult
    func acceptPairing(_ card: Pairing, adding alternate: PairingRoute? = nil) throws -> Computer {
        let validated = try Pairing.decode(JSONEncoder().encode(card))
        if let alternate, pairingRoute(validated) != alternate {
            throw BridgeFailure.remote(String(localized: "Saved addresses changed. Review the computer again."))
        }
        let target: Computer
        switch pairingMatch(validated) {
        case .differentIdentity:
            throw BridgeFailure.changedDevice
        case .saved(let host):
            target = host
            if host.profile.unmet {
                // Only its address was known: now it is known by these keys.
                host.disconnect()
                host.profile.endpoint.fingerprints = validated.endpoint.fingerprints
                scheduleSave()
            }
            if let alternate {
                // Keep existing pins, account, sign-in and running channels.
                host.profile.alternate = alternate.address
                scheduleSave()
            }
        case .new:
            let profile = Profile(
                name: validated.name, endpoint: validated.endpoint, alternate: validated.alternate ?? "")
            guard profile.canSave else { throw BridgeFailure.malformed }
            target = add(profile)
            target.state = .login
        }
        join(target)
        scheduleSave()
        bring(target)
        settleDelivered(with: target)
        return target
    }

    @discardableResult
    func add(_ profile: Profile) -> Computer {
        let host = Computer(profile)
        host.constrainedPath = monitor.currentPath.isConstrained
        host.expanded = expanded
        host.roomForPanes = roomForPanes
        host.changed = { [weak self] in self?.scheduleSave() }
        host.lookup = { [weak self] id in self?.computers.first { $0.id == id } }
        host.onSelect = { [weak self, weak host] in
            guard let self, let host else { return }
            show(host)
            opensDrawer(of: host)
        }
        host.inSight = { [weak self] in self?.sessionInSight != false }
        host.onLeave = { [weak self, weak host] terminals, front in
            if let host { self?.left(terminals, front: front, on: host) }
        }
        host.onListed = { [weak self, weak host] before in
            if let host { self?.listed(host.projects.catalog?.coming ?? [], after: before, on: host) }
        }
        host.onUnclosed = { [weak self, weak host] name in
            if let host { self?.unclosed = Unclosed(host: host, name: name) }
        }
        host.onStatus = { [weak self, weak host] facts in
            guard let self, let host else { return }
            alert(for: facts, on: host)
        }
        host.arrived = { [weak self, weak host] in
            guard let self, let host else { return }
            for other in computers where other.profile.ways.contains(where: { $0.over == host.id }) { other.wake() }
            // Once what it is connected by has come to rest.
            Task { self.unite(host) }
        }
        host.left = { [weak self, weak host] in
            guard let self, let host else { return }
            for other in computers { other.leaves(with: host.id) }
        }
        host.neighbours.heard = { [weak self, weak host] answer, question in
            if let host { self?.take(answer, to: question, from: host) }
        }
        computers.append(host)
        // The drafts of its files are known from the start: also to what
        // would take their folder away.
        Task { await FileShelf.of(host).open(for: profile) }
        return host
    }

    func show(_ host: Computer) {
        guard !finished, computers.contains(where: { $0 === host }) else { return }
        if current !== host {
            current?.selectedTerminal?.keyboard = false
            current?.showing = false
            current?.reconcile()
            focused = host.id
            if registered { UserDefaults.standard.set(host.id.uuidString, forKey: "last-computer") }
        }
        leaveNewWork()
        host.showing = true
        host.expanded = expanded
        host.roomForPanes = roomForPanes
        host.reconcile()
        compactColumn = .detail
        // The work stands in a place that holds it: from any other, the agents'.
        if !homeTab.holdsWork { homeTab = .agents }
    }

    /// Brings a computer in front where its work is in sight. A person who
    /// adds or signs in to one from another place stays there, and sees there
    /// how it goes; so does new work that waits for this one. One that only
    /// tries the address of another stays behind.
    func bring(_ host: Computer) {
        if adding.tries(host) || (newWorkInSight && StartNow(self).computer === host) { return }
        if homeTab.holdsWork || current == nil { show(host) }
    }

    // An explicit Connect from a sheet, the sidebar or an empty workspace
    // must complete the same handoff. Temporary SSH credentials are cleared
    // on Disconnect. In that case continue directly to sign-in.
    func connect(_ host: Computer) {
        guard !finished, computers.contains(where: { $0 === host }) else { return }
        show(host)
        guard !looks(at: host), let next = dial(host) else { return }
        switch next.state {
        case .login: panel = .login(next.id)
        case .verify, .replaced, .stopped: panel = .connection(next.id)
        default: panel = nil
        }
    }

    func select(_ host: Computer, _ id: TerminalID) {
        if host.terminals[id] != nil {
            host.select(id)
        } else {
            show(host)
        }
    }

    func resize(_ expanded: Bool) {
        if self.expanded != expanded { startDraft.folds() }
        self.expanded = expanded
        current?.expanded = expanded
        current?.roomForPanes = roomForPanes
        updateVisibility()
        newWorkLeft()
        current?.reconcile()
    }

    func save() throws {
        guard registered else { return }
        windows.publish(self)
        try Vault.save(computers.map(\.profile), "profiles")
    }

    func scheduleSave() {
        guard registered, !finished else { return }
        windows.publish(self)
        persistence?.cancel()
        persistence = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(120))
            guard let self, !self.finished, !Task.isCancelled else { return }
            persistence = nil
            do { try save() } catch { notice = error.localizedDescription }
        }
    }

    @ObservationIgnored private var windowSize: CGSize?

    /// The app's window has this size, whatever stands in it.
    func window(is size: CGSize) {
        if let windowSize, windowSize != size { for host in computers { host.reshaped() } }
        windowSize = size
    }

    func scene(_ phase: ScenePhase) {
        guard !finished else { return }
        activeScene = phase == .active
        adding.scene(phase)
        if phase != .active { for host in computers { host.flushDrafts() } }
        switch phase {
        case .background:
            // While its computer is there to be told.
            finishClose()
            suspended = true
            link = nil
            authentication?.invalidate()
            authentication = nil
            if started {
                try? save()
                keepLists()
            }
            for host in computers { host.active(false) }
            if Preferences.shared.lock {
                let over = locked ? behindLock : panel
                locked = true
                panel = nil
                picker.source = nil
                behindLock = over?.returns == true ? over : nil
            }
        case .active:
            suspended = false
            PhoneTailnet.shared.woken()
            if let pendingClose { run(pendingClose) }
            if locked {
                unlock()
                return
            }
            if started { lookForDelivered() } else { start() }
            for host in computers { host.active(true) }
        case .inactive:
            pendingClose?.wait()
            // The app comes back: its list is made anew before it is seen.
            if suspended { list.returned() }
        @unknown default: break
        }
    }

    func unlock() {
        guard locked, !finished, !suspended, authentication == nil else { return }
        let context = LAContext()
        authentication = context
        Task { [weak self] in
            defer { if self?.authentication === context { self?.authentication = nil } }
            do {
                guard
                    try await context.evaluatePolicy(
                        .deviceOwnerAuthentication,
                        localizedReason: String(localized: "Unlock Moonship")),
                    let self, self.authentication === context, !finished, !suspended
                else { return }
                unlocked()
            } catch {
                // Keep the lock screen visible when authentication is cancelled.
            }
        }
    }

    /// The window goes on where it was locked, with the sheet that was open.
    func unlocked() {
        if panel == nil { panel = behindLock }
        locked = false
        list.returned()
        if started { lookForDelivered() } else { start() }
        for host in computers { host.active(true) }
    }

    /// What an alert of a Terminal's status says. Of a plan's stop, its
    /// computer's Sidebar named in `plan`: what the bell says, never an error.
    nonisolated static func alerted(_ facts: Facts, plan: PlanStop?, now: UInt64) -> String {
        switch facts.attentionStatus {
        case "blocked": return String(localized: "An agent is waiting for you.")
        case "error":
            // One that did not wake failed, whatever its plan has left.
            guard let plan, facts.sleep != .notWoken else { return String(localized: "An agent reported an error.") }
            let agent = AgentName.maker(facts)?.title ?? String(localized: "An agent")
            return "\(PlanStopWords.title(plan.limit, agent: agent)). \(PlanStopWords.line(plan, now: now))."
        default: return String(localized: "An agent finished a task.")
        }
    }

    private func alert(for facts: Facts, on host: Computer) {
        guard !finished, Preferences.shared.alerts, facts.needsAttention, !windows.isViewing(host.id, facts.id),
            suspended || !showsDetail || current !== host || host.selected != facts.id
        else { return }
        let message = UNMutableNotificationContent()
        // Which one it is, as the list calls it: several may be at work.
        message.title = ReviewSource.visible(host.terminals[facts.id]?.called ?? facts.displayName).nilIfEmpty ?? "Moonship"
        message.body = Self.alerted(
            facts, plan: host.layout.list?.plans[facts.id], now: host.clock() ?? UInt64(Date.now.timeIntervalSince1970))
        message.sound = .default
        if let token = Destination.token(profile: host.profile, id: facts.id) {
            message.userInfo = ["target": token]
        }
        let id = host.id.uuidString + "-" + String(facts.id)
        UNUserNotificationCenter.current().add(.init(identifier: id, content: message, trigger: nil))
    }
}
