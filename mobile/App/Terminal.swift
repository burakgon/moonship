import Foundation
import MoonshipBridge
import UIKit

extension MSBytes {
    var bytes: Data { count > 0 && data != nil ? Data(bytes: data, count: count) : Data() }
    var string: String { String(decoding: bytes, as: UTF8.self) }
}

extension Data {
    fileprivate func borrowed<R>(_ use: (MSBytes) -> R) -> R {
        withUnsafeBytes { use(MSBytes(data: $0.baseAddress?.assumingMemoryBound(to: UInt8.self), count: $0.count)) }
    }
}

@MainActor
final class Screen {
    private let handle: OpaquePointer
    private(set) var columns, rows: UInt16

    init(_ columns: UInt16, _ rows: UInt16) {
        self.columns = columns
        self.rows = rows
        // Allocation failure aborts in Rust. A successful allocation is non-null.
        handle = ms_new(columns, rows)!
    }

    isolated deinit { ms_free(handle) }

    /// How often it was given output: whether it can be another by now.
    private(set) var fed: UInt64 = 0
    func feed(_ data: Data) {
        fed &+= 1
        data.borrowed { ms_feed(handle, $0) }
    }
    /// Whether this is the `earlier` one, sent anew. Images have other numbers in each.
    func repeats(_ earlier: Screen) -> Bool {
        columns == earlier.columns && rows == earlier.rows && alternate == earlier.alternate
            && tracksMouse == earlier.tracksMouse && frame.imageCount == 0 && earlier.frame.imageCount == 0
    }
    func number(_ first: UInt64) { ms_number(handle, first) }
    var first: UInt64 { ms_first(handle) }
    var start: UInt64 { ms_start(handle) }
    var synchronized: Bool { ms_sync(handle) != 0 }
    var alternate: Bool { ms_alt(handle) != 0 }
    var tracksMouse: Bool { ms_tracks_mouse(handle) != 0 }
    func viewport(_ top: UInt64) -> Data { ms_viewport(handle, top).bytes }
    func prompt(from row: UInt64, forward: Bool) -> UInt64? {
        let found = ms_prompt(handle, row, forward ? 1 : 0)
        return found == .max ? nil : found
    }
    func restorePrompts(from previous: Screen) {
        guard self !== previous else { return }
        ms_restore_prompts(handle, previous.handle)
    }
    func clearPrompts() { ms_clear_prompts(handle) }
    func keepHistory() { ms_keep_history(handle) }
    func keepRecentHistory() { ms_recent_history(handle) }
    func clearHistory() { ms_clear_history(handle) }

    func localHistory(_ command: Request) async throws -> Reply {
        switch command {
        case .find(_, let query, let from, let backwards):
            return try await search(query, from, backwards, copying: false)
        case .copyFind(_, let from, let query, let backwards):
            return try await search(query, from, backwards, copying: true)
        case .copy(_, let a, let b, let shape):
            return .text(ms_copy_text(handle, a.row, a.col, b.row, b.col, shape).string)
        case .motion(_, let position, let tag, let count, let text):
            let move = Data(text.utf8).borrowed { ms_motion(handle, position.row, position.col, tag, count, $0) }
            return .moved(Position(move.row, move.col), move.start)
        case .scroll(_, let top):
            let row = min(first, max(start, top))
            return .scroll(top: row, start: start, end: first, bytes: viewport(row))
        default: throw BridgeFailure.malformed
        }
    }

    private func search(_ query: String, _ from: Position, _ backwards: Bool, copying: Bool) async throws -> Reply {
        guard query.utf8.count <= 65536,
            let finder = Data(query.utf8).borrowed({
                ms_find_start(handle, $0, from.row, from.col, backwards ? 1 : 0, copying ? 1 : 0)
            })
        else { throw BridgeFailure.overflow }
        defer { ms_find_free(finder) }
        while true {
            try Task.checkCancellation()
            let hit = ms_find_step(handle, finder)
            if hit.done != 0 {
                guard hit.found != 0 else { return .match(nil) }
                return .match(
                    Match(
                        first: Position(hit.firstRow, hit.firstColumn), last: Position(hit.lastRow, hit.lastColumn),
                        index: hit.index, total: hit.total))
            }
            await Task.yield()
        }
    }
    func resize(_ cols: UInt16, _ lines: UInt16) {
        columns = cols
        rows = lines
        ms_resize(handle, cols, lines)
    }
    var replies: Data { ms_replies(handle).bytes }
    var clipboard: String { ms_clipboard(handle).string }
    var text: String { ms_screen_text(handle).string }
    var transcript: String { ms_transcript(handle).string }
    var frame: MSFrame { ms_frame(handle) }
    func link(_ p: CellPoint, older: Screen? = nil, newer: Screen? = nil) -> String {
        withExtendedLifetime((older, newer)) {
            ms_link(handle, p.row, p.col, older === self ? nil : older?.handle, newer === self ? nil : newer?.handle)
                .string
        }
    }
    func copy(_ start: CellPoint, _ end: CellPoint) -> String {
        ms_copy(handle, start.row, start.col, end.row, end.col).string
    }
    func key(_ code: UInt16, _ modifiers: UInt8, _ text: String, _ action: UInt8) -> Data {
        Data(text.utf8).borrowed { ms_key(handle, code, modifiers, action, $0).bytes }
    }
    func paste(_ text: String) -> Data { Data(text.utf8).borrowed { ms_paste(handle, $0).bytes } }
    func mouse(_ event: UInt8, _ p: CellPoint, _ x: UInt32, _ y: UInt32) -> Data {
        ms_mouse(handle, event, p.col, p.row, x, y, 0).bytes
    }
}

struct CellPoint: Equatable, Comparable {
    let row, col: UInt16
    static func < (a: Self, b: Self) -> Bool { (a.row, a.col) < (b.row, b.col) }
}

typealias GridSize = WindowSize

@Observable @MainActor
final class Terminal: Identifiable {
    let id: TerminalID
    weak var host: Computer?
    var ready = false
    var isClosing = false
    // OSC titles may change on every progress update. Menu destinations
    // use the assigned name or program and a stable terminal number.
    var menuName = ""
    // Older computers don't report the launch workspace. Remember the
    // first folder for the lifetime of this terminal, including reconnects.
    var firstFolder = ""
    private(set) var historyPosition: ScrollbackPosition? {
        didSet { if let historyPosition, let live { placed = (historyPosition, live.columns) } }
    }
    /// The place that was read back here last, and how wide its rows were.
    @ObservationIgnored private var placed: (position: ScrollbackPosition, columns: UInt16)?
    /// That place waits for the screen in this phone's size, which is on its way.
    @ObservationIgnored private var placeWaits = false
    var historyTop: UInt64? { historyPosition?.top }
    @ObservationIgnored private(set) var scrollGeneration: UInt64 = 0
    @ObservationIgnored private(set) var inputGeneration: UInt64 = 0
    var match: Match?
    var clipboard: String?
    @ObservationIgnored let recovery: DraftWriter
    /// The words of the field over the keys, kept while the tab exists.
    var draft = "" {
        didSet {
            if draft.isEmpty { handed = [] }
            // At once: a key pressed before the next frame would write over
            // what came from elsewhere.
            field?.take(draft)
            scheduleDraft(.command)
        }
    }
    @ObservationIgnored weak var field: ComposeView?
    /// The field over the keys is open: what is typed goes into `draft` until
    /// it is put in the line or sent. The Terminal holds this and not a view,
    /// so a fold, another tab or a lost connection takes neither the field
    /// nor its words.
    private(set) var composing = false {
        didSet {
            readPasteMode(soon: false)
            if composing != oldValue, !draft.isEmpty { scheduleDraft(.command) }
        }
    }
    /// The program takes a paste of several lines as one, so none of them is
    /// a Return. Followed while the field is open.
    private(set) var takesLines = false
    @ObservationIgnored private var modeReading: Task<Void, Never>?
    /// The program takes the mouse: a tap on its screen is its own and opens
    /// no keyboard.
    private(set) var takesTaps = false
    /// Who gave the draft's words, told once they are with the program.
    @ObservationIgnored private var handed = [() -> Void]()
    /// Words sent to the program that its computer has not said it has: a
    /// connection that breaks before that gives them back to the field.
    private struct Going {
        let id = UUID()
        let words: String
        let handed: [() -> Void]
    }
    @ObservationIgnored private var going = [Going]()
    /// What is not with the computer yet, in the order it was written: this
    /// device keeps all of it.
    var unsent: String { going.reversed().reduce(draft) { $1.words.followed(by: $0) } }
    /// Some of it was sent, and may have arrived.
    var maybeSent: Bool { !going.isEmpty || inputIssue == .unconfirmed }
    /// Files open in tabs of its own.
    var projectDrafts = [ProjectDraft]()
    var recentFiles = RecentProjectFiles()
    /// Its computer's files, as Files shows them over it.
    @ObservationIgnored private(set) lazy var files = FilesModel(self)
    var rawPipe: (any TerminalPipe)?
    var roaming: MoshPipe? { rawPipe as? MoshPipe }
    var shellIssue: String?
    @ObservationIgnored var shellReader: Task<Void, Never>?
    let agent = AgentDraft()
    /// What was said in it where one agent asks another.
    let talk = AskedTalk()
    /// The chat this Terminal holds, kept while the tab exists.
    @ObservationIgnored private var chat: ChatFeed?
    /// Its program's conversation, followed, is shown as a chat: held while
    /// the tab is in view, whatever the computer names meanwhile.
    var talkShown = false
    /// The form its followed conversation was last shown in, kept while it lives.
    @ObservationIgnored var talkForm: ConversationForm?
    /// It came into view since the app began, and took its form then.
    @ObservationIgnored var talkEntered = false
    /// The chat feed, where one was opened here.
    var openChat: ChatFeed? { chat }
    func chatFeed() -> ChatFeed {
        if let chat { return chat }
        let feed = newFeed()
        feed.goOn(with: conversation)
        chat = feed
        return feed
    }
    /// Until its chat says in which form it goes on, it is taken for a chat, and the Terminal has no size here. What
    /// is in sight changes by itself with that word, and so whether it has one.
    private func newFeed() -> ChatFeed {
        let feed = ChatFeed(terminal: id, home: host?.id)
        feed.onForm = { [weak self] in
            guard let self, let host, host.visible.contains(id) else { return }
            host.reconcile()
        }
        return feed
    }
    /// A followed conversation that ended leaves its feed: one begun anew in
    /// the Terminal is read from its start. What was being written stays.
    func forgetEndedChat() {
        guard let ended = chat, ended.gone || ended.state?.phase == "ended" else { return }
        ended.end()
        let feed = newFeed()
        feed.writing = ended.writing
        feed.fieldNote = ended.fieldNote
        feed.goOn(with: conversation)
        chat = feed
    }
    // Interactive programs always keep their real terminal. Chat is an
    // alternate view of a consultation owned by this terminal's Keeper.
    private var prefersTerminal = false
    var supportsChat: Bool {
        guard !raw, let host else { return false }
        return facts.conversation && host.layout.inboxRevision != 0
    }
    var showingChat: Bool {
        supportsChat && !prefersTerminal && !isFinding && !isClosing && host?.selected == id
            && host?.fullScreen == false && host?.activeDocument == nil && host?.group?.ids.count == 1
    }

    func showChat(_ chat: Bool) {
        guard let host, host.terminals[id] === self, supportsChat else { return }
        endKeyPresses()
        keyboard = false
        if chat && isFinding { endFind() }
        prefersTerminal = !chat
        if chat {
            host.fullScreen = false
            host.presentPane(id, split: false)
        } else {
            host.select(id)
        }
    }
    let browser: Browser
    var keyboard = false
    /// The view of its chat whose field the keyboard writes in, or will again
    /// once what stands over the session is gone.
    @ObservationIgnored var chatKeyboard: UUID?
    // The old viewer stays mounted while the new terminal is opening.
    // Cancel held keys synchronously, before UIKit updates the responder.
    var pendingOpen: UUID? {
        didSet { if pendingOpen != nil { endKeyPresses() } }
    }
    // A posture or keyboard change may replace the toolbar view.
    var showsArrowKeys = false
    /// SwiftUI repeats can outlive a viewer, even when its replacement
    /// finishes before SwiftUI draws the intermediate disabled state.
    private(set) var keyBarSession: UInt64 = 0

    func endKeyPresses() {
        keyBarSession &+= 1
        modifiers = locked
    }

    func acceptsKeyBar(in fleet: Fleet, session: UInt64) -> Bool {
        keyBarSession == session && canType && fleet.currentTerminal === self && fleet.showsDetail
            && !fleet.suspended && !fleet.locked && fleet.panel == nil
            && host?.showing == true
    }

    @ObservationIgnored weak var inputOwner: TerminalInput?
    /// The input of the canvas in front, whether or not it has the keyboard.
    @ObservationIgnored weak var input: TerminalInput?
    /// The keyboard writes into the program, not into Find or the field over the keys.
    var takesKeys: Bool { keyboard && keepsControls && !isFinding && !composing }

    /// The keyboard's own key, on the strip and in the column of a Duo's cover.
    func toggleKeyboard() {
        if !keyboard { reclaimSize() }
        keyboard.toggle()
    }

    enum InputIssue { case unsent, unconfirmed }
    var inputIssue: InputIssue? {
        didSet {
            guard inputIssue != oldValue else { return }
            switch inputIssue {
            case .unsent: host?.record(.unsent)
            case .unconfirmed: host?.record(.uncertain)
            case nil: host?.record(.resumed)
            }
            if !draft.isEmpty { scheduleDraft(.command) }
        }
    }
    var inputRejected: Bool { inputIssue != nil }

    /// A dropped transport must not dismiss the keyboard or resize a live
    /// session twice. Only canType authorizes sending to the computer.
    var keepsControls: Bool {
        guard !isClosing else { return false }
        if interactive { return true }
        if needsScreenRefresh && !raw && facts.exitStatus == nil { return true }
        guard let host, visible != nil || (keyboard && host.online && !raw),
            facts.exitStatus == nil, shellIssue == nil,
            host.state == .suspended || host.state == .dialing || host.online
        else { return false }
        return !raw || roaming != nil || host.shells.targets[id]?.program != nil
    }

    /// The keys keep their place at the foot for as long as the program may go
    /// on, whatever its connection does, so the screen over them does not move.
    var holdsKeys: Bool {
        if keepsControls { return true }
        guard !isClosing, facts.exitStatus == nil, shellIssue == nil, let host else { return false }
        return !raw || roaming != nil || !host.online || host.shells.targets[id]?.program != nil
    }

    /// The foot of the work is this Terminal's now: its keys, what stands in
    /// their place, or the line that says its computer is away. In full screen
    /// only while something is typed or in the way.
    var hasFoot: Bool {
        guard let host, host.selectedTerminal === self, !isFinding, !talkInView,
            chatForm == "terminal" || !showingChat && chatID == nil
        else { return false }
        if composing || !host.online && !keepsControls { return true }
        return holdsKeys && (!host.fullScreen || keyboard || inputRejected || needsScreenRefresh)
    }

    func rejectInput() {
        if keyboard, !inputReady, inputIssue == nil, !asleep { inputIssue = .unsent }
    }

    /// Its agent has no program: what is typed goes nowhere, but Return, which
    /// wakes it.
    var asleep: Bool { facts.sleep.off && facts.exitStatus == nil }
    /// Counts what was typed while it slept, or pasted, and not taken: the line
    /// that says so lights up for each.
    private(set) var stirred = 0

    /// Takes what was typed there: Return wakes the agent, unless it is on its
    /// way already.
    private func stir(_ data: Data) -> Bool {
        let key = SleepersKey(data)
        if key == .return, facts.sleep != .waking {
            host?.sleeping.wake([id])
            return true
        }
        if key != .letGo { stirred += 1 }
        return false
    }

    func resumeTyping() {
        guard inputReady else { return }
        inputIssue = nil
        keyboard = true
    }
    var modifiers: UInt8 = 0
    @ObservationIgnored private var heldWith: UInt8 = 0
    var locked: UInt8 = 0
    var grid: GridSize?
    @ObservationIgnored var paneFrame: CGRect?
    @ObservationIgnored private var fitting = FittingScreen<Screen>()
    @ObservationIgnored private var patience: Task<Void, Never>?
    @ObservationIgnored private var selectedUntil: ContinuousClock.Instant?
    /// What fitted here before is in sight, and not what goes on.
    var holds: Bool { fitting.holds }
    /// What a person sees of it: nothing for the moment in which its first
    /// screen comes in another viewer's size and this phone's is on its way.
    var shown: Screen? { holds ? fitting.kept : visible }

    /// Somebody looks at it. What fitted before stays for a moment at the
    /// most, once there is something that goes on.
    private func looks() {
        guard holds || placeWaits, ready, patience == nil, !unseen, host?.canInteract == true else { return }
        patience = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled, let self else { return }
            patience = nil
            turn.gaveUp()
            fitting.show()
            if placeWaits { readsOn() }
            redraw()
        }
    }

    /// The place that was read back here is asked for again, in the screen that stands now.
    private func readsOn() {
        placeWaits = false
        guard !previewOnly, let top = historyTop ?? evictedTop else { return pages.warm(self) }
        scroll(to: row(of: top))
    }

    /// Where the place whose first row was `top` is now. In the width that it was read in it is that row; in another its
    /// lines were laid anew, and it is as far down among them as it was.
    private func row(of top: UInt64) -> UInt64 {
        guard let live, let placed, placed.position.top == top, placed.columns != live.columns,
            let all = ScrollbackPosition(
                start: min(placed.position.start, live.first), top: live.first, end: live.first)
        else { return top }
        return all.row(at: placed.position.fraction)
    }

    private func looksAway() {
        patience?.cancel()
        patience = nil
        let held = holds
        fitting.leave(fits: live.map { turn.owns($0.columns, $0.rows) } ?? true)
        if holds != held { redraw() }
    }

    /// While it is searched, a chat shows its Terminal.
    var isFinding = false {
        didSet { if isFinding != oldValue, showsChatView || supportsChat { host?.reconcile() } }
    }
    var query = ""
    /// What of its text is marked.
    var selection: TerminalMark? {
        didSet {
            guard selection != oldValue else { return }
            if selection == nil { (markedRows, markedCells) = ([:], nil) }
            redraw()
        }
    }
    /// What the marked rows of a program's own text said as they were marked: it
    /// tells of no rows but those that it shows.
    @ObservationIgnored var markedRows = [Int: [String?]]()
    /// The cells of the program's screen that the ends of it are in, while both are there.
    @ObservationIgnored var markedCells: (CellPoint, CellPoint)?
    // During a hinge transition SwiftUI can mount the new canvas before
    // dismantling the old one. Each canvas releases only its own callback.
    @ObservationIgnored private var observers = [ObjectIdentifier: () -> Void]()
    func observe(_ owner: AnyObject, _ update: (() -> Void)?) {
        observers[ObjectIdentifier(owner)] = update
    }
    private func redraw() { for update in observers.values { update() } }
    @ObservationIgnored var live: Screen?
    @ObservationIgnored private var next: Screen?
    private var resizingLiveStream = false
    @ObservationIgnored private var history: Screen?
    @ObservationIgnored private var evictedTop: UInt64?
    @ObservationIgnored let pages = HistoryPages()
    @ObservationIgnored private var remaining: UInt64 = 0
    @ObservationIgnored private var stream: UInt32?
    @ObservationIgnored private var resizing: Task<Void, Never>?
    @ObservationIgnored private var lookup: Task<Void, Never>?
    @ObservationIgnored private var scrolling: Task<Void, Never>?
    @ObservationIgnored private var turn = SizeTurn()
    /// The size that is told once the view has come to rest in it.
    @ObservationIgnored private var resting: GridSize?
    @ObservationIgnored private var deferredFit = false
    @ObservationIgnored private var wantedTop: UInt64?
    @ObservationIgnored private var inFlightTop: UInt64?
    @ObservationIgnored private var firstKnown: UInt64 = 0
    @ObservationIgnored private var renderTimer: Task<Void, Never>?

    init(id: TerminalID, host: Computer, recovery: DraftWriter = DraftWriter()) {
        self.id = id
        self.host = host
        self.recovery = recovery
        browser = Browser { [weak host] in host?.pageHome } profile: { [weak host] in host?.pageProfile(beside: id) }
        agent.owner = self
    }

    var visible: Screen? { history ?? live }
    var facts: Facts { host?.facts[id] ?? Facts(id: id) }
    private var roamingReady: Bool {
        guard let host, host.allowsRoamingInput, let roaming else { return false }
        return roaming.active
    }
    // A new grid for the same open stream can span multiple packets,
    // especially while the keyboard is animating. Its old grid remains
    // authoritative for keys until the new one is complete.
    var interactive: Bool {
        !isClosing && (ready || resizingLiveStream) && (host?.online == true || roamingReady) && facts.exitStatus == nil
    }
    var inputReady: Bool {
        pendingOpen == nil && !previewOnly && interactive && (roaming == nil ? host?.canInteract == true : roamingReady)
    }
    /// What did not get through before is no question where the agent sleeps.
    var canType: Bool { inputReady && (!inputRejected || asleep) }
    var showingHistory: Bool { historyTop != nil }
    /// How far over the lower edge of its pane the text of a program ends, where that says that
    /// there is more of it below.
    var textGoesOn: CGFloat?
    var raw: Bool { host?.profile.mode != .moonship }

    // A read-only viewer borrows the host's grid. Releasing its former
    // size before switching panes avoids shrinking a desktop terminal.
    private(set) var previewOnly = false
    func setPreviewOnly(_ enabled: Bool) {
        guard previewOnly != enabled else { return }
        previewOnly = enabled
        if enabled {
            leave()
            keyboard = false
            modifiers = 0
            locked = 0
            return
        }
        turn.come()
        if !raw, ready, stream != nil, let top = historyTop ?? evictedTop { scroll(to: top) }
    }

    /// A chat stands in its place, and it has no size here then. Its history
    /// and its keys stay as they are: Find shows it again.
    private(set) var covered = false
    func cover(_ covered: Bool) {
        guard self.covered != covered else { return }
        self.covered = covered
        if covered { leave() } else { turn.come() }
    }

    /// Nobody can see it here.
    private var unseen: Bool { previewOnly || covered || host?.inFront != true }

    var canSwitchStream: Bool {
        ready && !isClosing && !isFinding && !readingHistory && selection == nil
            && !inputRejected && inputOwner?.markedTextRange == nil
    }

    /// One view subscription can end while pings and the other panes still
    /// work. Recover just this screen. Never resubmit the writer, take
    /// focus, or change the user's destination.
    @ObservationIgnored private weak var viewer: Bridge?
    @ObservationIgnored private var retry: Task<Void, Never>?
    @ObservationIgnored private var retryCount = 0
    @ObservationIgnored private var lastOpened: ContinuousClock.Instant?
    @ObservationIgnored private var finishedScreen = false
    @ObservationIgnored private var repairingView = false
    @ObservationIgnored private var repairStart: ContinuousClock.Instant?
    private(set) var needsScreenRefresh = false

    private func stopRetry() {
        retry?.cancel()
        retry = nil
        retryCount = 0
        repairingView = false
        repairStart = nil
        lastOpened = nil
        needsScreenRefresh = false
    }

    private func releaseViewer() {
        endKeyPresses()
        if let stream { viewer?.discard(stream) }
        stream = nil
        viewer = nil
        resizingLiveStream = false
        ready = false
        next = nil
        remaining = 0
        stopResting()
        stopMomentum()
    }

    private func stillVisible(on bridge: Bridge) -> Bool {
        guard let host, host.bridge === bridge, bridge.ready, host.online,
            host.showing, !host.inBackground, !raw, !isClosing, !finishedScreen,
            host.visible.contains(id), host.terminals[id] === self,
            host.layout.ordered.contains(id), facts.exitStatus == nil
        else { return false }
        return true
    }

    private func viewerEnded(on bridge: Bridge, error: Error) {
        releaseViewer()
        guard stillVisible(on: bridge) else { return }
        host?.health.lostView(error)
        switch error as? BridgeFailure {
        case .timeout: host?.record(.viewerStalled)
        case .ended, .disconnected: host?.record(.viewerClosed)
        default: host?.record(.viewerError)
        }
        if repairStart == nil { repairStart = .now }
        repairingView = true
        if let lastOpened, .now - lastOpened > .seconds(5) { retryCount = 0 }
        lastOpened = nil
        switch error as? BridgeFailure {
        case .ended, .timeout, .overflow, .disconnected:
            break
        default:
            needsScreenRefresh = true
            return
        }
        let delays = [80, 250, 700, 1_500, 3_000]
        guard retryCount < delays.count else {
            needsScreenRefresh = true
            return
        }
        let delay = delays[retryCount]
        retryCount += 1
        retry = Task { [weak self, weak bridge] in
            do { try await Task.sleep(for: .milliseconds(delay)) } catch { return }
            guard !Task.isCancelled, let self else { return }
            retry = nil
            guard let bridge, stillVisible(on: bridge), stream == nil else { return }
            attach()
        }
    }

    func refreshScreen() {
        guard let bridge = host?.bridge, stillVisible(on: bridge), !ready else { return }
        stopRetry()
        host?.health.manualRefreshes += 1
        host?.record(.manualRefresh)
        repairStart = .now
        repairingView = true
        releaseViewer()
        attach()
    }

    func switchStream() {
        stopRetry()
        releaseViewer()
        turn.lost()
        selectedUntil = nil
    }

    func attach() {
        guard let bridge = host?.bridge, bridge.ready else { return }
        if stream != nil {
            if viewer === bridge {
                // A reconnect can publish its grid before the sidebar
                // confirms this terminal and allows a history request.
                if ready, !previewOnly, scrolling == nil, let top = wantedTop { scroll(to: top) }
                restoreSize()
                return
            }
            stopRetry()
            releaseViewer()
            turn.lost()
        }
        guard retry == nil, !needsScreenRefresh, !finishedScreen else { return }
        resizingLiveStream = false
        ready = false
        viewer = bridge
        // Its size goes ahead: the first screen that comes has it already.
        tellSize(attaching: true)
        do {
            stream = try bridge.subscribe(.attach(id)) { [weak self, weak bridge] result in
                guard let self, let bridge, host?.bridge === bridge, viewer === bridge else { return }
                switch result {
                case .success(let reply):
                    ingest(reply)
                    switch reply {
                    case .exited, .done:
                        finishedScreen = true
                        stopRetry()
                        releaseViewer()
                    default: break
                    }
                case .failure(let error):
                    viewerEnded(on: bridge, error: error)
                }
            }
        } catch { viewerEnded(on: bridge, error: error) }
    }

    /// It is not looked at here any more, or its line is `lost`.
    func detach(lost: Bool = false) {
        pendingOpen = nil
        endKeyPresses()
        stopRetry()
        finishedScreen = false
        looksAway()
        stopMomentum()
        pages.reset()
        previewOnly = false
        covered = false
        shellReader?.cancel()
        shellReader = nil
        rawPipe?.close()
        rawPipe = nil
        giveBack(lost ? turn.lost() : turn.left())
        if let stream { viewer?.discard(stream) }
        viewer = nil
        stream = nil
        resizingLiveStream = false
        ready = false
        next = nil
        deferredFit = false
        lookup?.cancel()
        scrolling?.cancel()
        scrolling = nil
        renderTimer?.cancel()
        renderTimer = nil
        wantedTop = nil
        inFlightTop = nil
        modifiers = 0
        locked = 0
        clipboard = nil
    }

    func purgeScreen() {
        guard stream == nil && !raw else { return }
        // Keep a row number on this terminal only. The next attachment
        // asks the same Keeper for a page within its current history.
        let top = live?.alternate == true ? nil : historyTop ?? evictedTop
        pages.reset()
        bottom()
        evictedTop = top
        firstKnown = 0
        live = nil
        fitting.clear()
        next = nil
        match = nil
    }

    /// Nobody looks at it here any more: who does at the computer has it in
    /// their own size again.
    private func leave() {
        deferredFit = false
        giveBack(turn.left())
        looksAway()
    }

    /// The app goes behind another one. The rows that somebody reads back here
    /// stay as they are: in another width they would not be found again.
    func goesBehind() { if !readingHistory { leave() } }

    private func giveBack(_ had: Bool) {
        selectedUntil = nil
        stopResting()
        if had { try? host?.bridge?.present(id, size: nil) }
    }

    func restoreSize() { tellSize() }

    func ingest(_ reply: Reply) {
        switch reply {
        case .attached(let cols, let rows, let length):
            // The Core sends another snapshot on a height change, such
            // as showing the keyboard. A new subscription starts unready.
            resizingLiveStream = ready || resizingLiveStream
            ready = false
            next = Screen(cols, rows)
            remaining = length
            if remaining == 0 { publish() }
        case .numbered(let first): (next ?? live)?.number(first)
        case .output(let bytes):
            if let next {
                guard bytes.count <= remaining else {
                    host?.bridge?.close(BridgeFailure.malformed)
                    return
                }
                next.feed(bytes)
                remaining -= UInt64(bytes.count)
                if remaining == 0 { publish() }
            } else if let live {
                take(bytes, into: live)
                if evictedTop != nil, live.alternate { bottom() }
                let copied = live.clipboard
                if !previewOnly && !copied.isEmpty { clipboard = copied }
                if raw {
                    let replies = live.replies
                    if !replies.isEmpty { try? rawPipe?.writeInput(replies) }
                }
                if composing && modeReading == nil { readPasteMode(soon: true) }
                if takesTaps != live.tracksMouse { takesTaps = live.tracksMouse }
                if previewOnly || history == nil { drawWhenReady(live) }
            }
        case .exited, .done:
            resizingLiveStream = false
            next = nil
            ready = false
        default: break
        }
    }

    /// Told of each frame that a program finishes (mode 2026) while a finger
    /// scrolls it: one piece of output can hold several, and by the last alone it
    /// would seem to leap.
    @ObservationIgnored var onFrame: (() -> Void)?
    /// Told as the computer sent the same screen anew, which has taken the place of the
    /// one before: this phone had come behind what the program draws. A finger that has
    /// its text goes on.
    @ObservationIgnored var onAnew: ((_ before: Screen, _ next: Screen) -> Void)?
    private static let frameEnd = Data("\u{1b}[?2026l".utf8)

    private func take(_ bytes: Data, into live: Screen) {
        guard let onFrame else { return live.feed(bytes) }
        var rest = bytes[...]
        while let end = rest.range(of: Self.frameEnd) {
            live.feed(Data(rest[..<end.upperBound]))
            rest = rest[end.upperBound...]
            onFrame()
        }
        if !rest.isEmpty { live.feed(Data(rest)) }
    }

    private func publish() {
        let before = resizingLiveStream ? live : nil
        if resizingLiveStream, let live, let next, live.columns == next.columns {
            next.restorePrompts(from: live)
        } else {
            firstKnown = 0
        }
        resizingLiveStream = false
        pages.reset()
        if !raw && !previewOnly { next?.keepRecentHistory() }
        // Keep the last frame that fit this pane while its own size is on its
        // way. During a handoff an older viewer can also publish an intervening
        // desktop-sized grid. Input always uses the actual live modes.
        let fitted = live.map { turn.owns($0.columns, $0.rows) } == true
        let fits = raw || next.map { turn.came($0.columns, $0.rows) } == true
        let waits = turn.asked || unseen && live != nil || selectedUntil.map { $0 > .now } == true
        // A page that is read back stays in sight by itself; of one that went with its screen there is nothing yet.
        fitting.came(after: live, fitted: fitted, fits: fits, waits: waits && (!readingHistory || history == nil))
        placeWaits = !fits && turn.asked && !previewOnly && (historyTop ?? evictedTop) != nil
        // Of a program's own text its view knows (`GridView`).
        if let mark = selection, mark.text == .printed, live.flatMap({ next?.keeps(mark, of: $0) }) != true {
            selection = nil
        }
        live = next
        if let before, let live, live.repeats(before) { onAnew?(before, live) }
        readPasteMode(soon: false)
        let mouse = live?.tracksMouse == true
        if takesTaps != mouse { takesTaps = mouse }
        next = nil
        ready = true
        if holds || placeWaits {
            looks()
        } else {
            patience?.cancel()
            patience = nil
        }
        if lastOpened == nil { lastOpened = .now }
        if repairingView {
            repairingView = false
            host?.health.repairedViews += 1
            let elapsed = repairStart.map { ($0.duration(to: .now)).components }
            host?.record(
                .viewerRepaired,
                duration: elapsed.map {
                    Int($0.seconds * 1000 + $0.attoseconds / 1_000_000_000_000_000)
                })
            repairStart = nil
        }
        host?.receivedGrid(id)
        if evictedTop != nil, live?.alternate == true { bottom() }
        if !placeWaits { readsOn() }
        redraw()
    }

    private func drawWhenReady(_ screen: Screen) {
        // UIKit coalesces redraws until the next display frame. Mode 2026
        // may span multiple packets but must not freeze a broken program.
        if screen.synchronized {
            if renderTimer == nil {
                renderTimer = Task { [weak self] in
                    try? await Task.sleep(for: .milliseconds(150))
                    guard !Task.isCancelled else { return }
                    self?.redraw()
                    self?.renderTimer = nil
                }
            }
        } else {
            renderTimer?.cancel()
            renderTimer = nil
            redraw()
        }
    }

    private var readingHistory: Bool {
        pages.active || showingHistory || evictedTop != nil || wantedTop != nil || inFlightTop != nil
    }

    /// How many rows of the history the computer has for a taller screen.
    var olderRows: UInt64 {
        guard let live, !live.alternate else { return 0 }
        return live.first - min(live.first, raw ? live.start : firstKnown)
    }

    /// The rows that are read back here are those of this phone's size. Where another viewer has it, or got it back as
    /// this one was left, they were laid anew already: whoever comes to it has it in the size of their screen at once.
    private var rowsStand: Bool {
        raw || turn.given != nil && live.map { turn.owns($0.columns, $0.rows) } != false
    }

    // Reflow at a new width would invalidate absolute history and prompt
    // rows. After the keyboard closes, a taller grid at the same width
    // can keep the first visible row and fill the newly available space.
    private func deferResize(_ size: GridSize) -> Bool {
        guard readingHistory, rowsStand else { return false }
        guard let live, !live.alternate, !pages.active, showingHistory, wantedTop == nil, inFlightTop == nil
        else { return true }
        return size.columns != live.columns || size.rows <= live.rows
    }

    private func applyDeferredFit() {
        guard deferredFit, let grid, !deferResize(grid) else { return }
        deferredFit = false
        fit(grid)
    }

    /// The work glides to another width beside a panel that comes or goes, slowly at its end
    /// and a little over that and back. Until then a size is told once it has stood for longer
    /// than that takes: the one at the end, and none on the way there.
    private var glides: ContinuousClock.Instant?
    func slides() { glides = .now + .seconds(1) }

    /// Its view has this size now. Only a view in sight says so: one that nobody was told of yet is.
    func fit(_ value: GridSize) {
        if previewOnly || covered { host?.place(self) }
        guard !previewOnly, !covered else { return }
        if grid != value { grid = value }
        tellSize()
    }

    private func stopResting() {
        resizing?.cancel()
        resting = nil
    }

    /// Tells the computer how large it is here, where there is something to
    /// tell. It is attached, or about to be.
    private func tellSize(attaching: Bool = false) {
        looks()
        guard let size = grid, takesSize(attaching: attaching) else { return }
        if deferResize(size) {
            deferredFit = true
            return
        }
        let due = turn.due(size)
        guard due != .nothing else { return stopResting() }
        if due == .now, !raw {
            stopResting()
            return tell(size)
        }
        guard resting != size else { return }
        resizing?.cancel()
        resting = size
        let glides = glides.map { .now < $0 } ?? false
        resizing = Task { [weak self] in
            try? await Task.sleep(for: due == .now ? .zero : .milliseconds(glides ? 300 : 65))
            guard !Task.isCancelled, let self else { return }
            resting = nil
            // A deferred fold or reopened keyboard changes the grid without starting a new timer.
            guard grid == size, takesSize(), turn.due(size) != .nothing else { return }
            if deferResize(size) {
                deferredFit = true
            } else {
                tell(size)
            }
        }
    }

    /// The line may have yet to prove that it still goes: who comes back has
    /// it in this phone's size one way sooner.
    private func takesSize(attaching: Bool = false) -> Bool {
        guard !previewOnly, !covered, let host else { return false }
        return raw ? host.canInteract : host.takesSizes && (attaching || stream != nil)
    }

    private func tell(_ size: GridSize) {
        guard !raw else {
            turn.told(size)
            resizeLocalScreen(size.columns, size.rows)
            rawPipe?.resize(
                columns: Int(size.columns), rows: Int(size.rows),
                width: Int(size.columns) * Int(size.cellWidth), height: Int(size.rows) * Int(size.cellHeight))
            redraw()
            return
        }
        guard let bridge = host?.bridge else { return }
        do {
            if turn.owed {
                try bridge.claim(id, size: size, visibleColumns: live?.columns ?? 0, visibleRows: live?.rows ?? 0)
                selectedUntil = .now + .milliseconds(400)
            } else {
                try bridge.present(id, size: size)
            }
            turn.told(size)
        } catch { host?.notice = error.localizedDescription }
    }

    func resizeLocalScreen(_ columns: UInt16, _ rows: UInt16) {
        guard raw, let live, live.columns != columns || live.rows != rows else { return }
        let previousTop = historyTop
        lookup?.cancel()
        pages.reset()
        live.resize(columns, rows)
        selection = nil
        match = nil
        if let previousTop, previousTop < live.first, !live.alternate {
            showLocalHistory(live, top: max(live.start, previousTop))
        } else {
            bottom()
        }
        if isFinding && !query.isEmpty { find(fresh: true) }
    }

    /// A person comes to it: it is asked for in the size of this screen, and
    /// taken from whoever has it. Selecting a pane is that even when UIKit
    /// reuses the canvas, or when the first keyboard event is still seconds
    /// away. A brand new pane is claimed by its first measurement.
    func comes(rest: Bool = false) {
        guard !previewOnly, !covered, !raw else { return }
        turn.come(rest: rest)
        tellSize()
    }

    /// The window has another size, as where the phone was folded or turned.
    /// It is claimed in the one that its view takes with that; without a view,
    /// nothing that was measured in the last window holds.
    func reshaped() {
        guard !raw else { return }
        if observers.isEmpty { grid = nil } else { comes(rest: true) }
    }

    /// The person turns to it again, and it was here all the time. Another
    /// viewer may have taken it meanwhile.
    func attended() {
        if let live, !turn.owns(live.columns, live.rows) { reclaimSize() }
    }

    /// Older desktops follow the shared focus by mounting a fresh
    /// canvas. Its initial Resize can race our own. Reconcile a mismatched
    /// snapshot once, after focus is acknowledged, never on every frame.
    func settleSelection() {
        guard !previewOnly, !raw, let host, host.canInteract, host.showing, stream != nil,
            !readingHistory, let grid, let live, live.columns != grid.columns || live.rows != grid.rows,
            host.bridge?.usesLegacySizing == true
        else { return }
        reclaimSize()
    }

    /// A finger or a key is on it: whoever had it, it is this phone's now. Once
    /// for each screen that comes.
    func reclaimSize() {
        guard !previewOnly, !covered, !raw, !(readingHistory && rowsStand), !turn.claimed, live != nil,
            host?.canInteract == true
        else { return }
        comes()
    }

    /// `receipt` is told once whether the computer has it. A shell of its own
    /// never says, and is taken to have what it was given.
    @discardableResult
    func send(_ data: Data, wheel: Bool = false, receipt: ((Bool) -> Void)? = nil) -> Bool {
        guard let host, canType else {
            if !wheel { rejectInput() }
            return false
        }
        if data.isEmpty {
            receipt?(true)
            return true
        }
        if asleep {
            guard !wheel, stir(data) else { return false }
            receipt?(true)
            return true
        }
        inputGeneration &+= 1
        if readingHistory || scrolling != nil { bottom() }
        if !wheel, selection != nil { selection = nil }
        reclaimSize()
        do {
            if raw {
                guard let pipe = rawPipe, pipe.active else { throw BridgeFailure.disconnected }
                try pipe.writeInput(data)
                receipt?(true)
            } else {
                guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                try bridge.write(to: id, data, wheel: wheel, receipt: receipt)
            }
            return true
        } catch {
            // A missed scroll event ends the gesture. If a keystroke
            // failed, do not let a following Return run a partial line.
            if !wheel {
                if keyboard {
                    if inputIssue == nil { inputIssue = .unsent }
                } else {
                    host.notice = error.localizedDescription
                }
            }
            return false
        }
    }

    /// Send one ordered write per movement, including under Reduce Motion.
    @discardableResult
    func sendWheel(_ steps: Int, on screen: Screen, at point: GridProjection.Hit) -> Bool {
        guard steps != 0, screen === live, screen.tracksMouse else { return false }
        let single = screen.mouse(steps > 0 ? 3 : 4, point.cell, point.x, point.y)
        guard !single.isEmpty else { return false }
        var packet = single
        for _ in 1..<min(16, steps.magnitude) { packet.append(single) }
        return send(packet, wheel: true)
    }

    /// The screen that its program would have if it were so many rows tall, at the place where it
    /// stands: Claude Code alone, and not from an older computer.
    func above(rows: UInt16) async -> Screen? {
        guard !raw, !previewOnly, canType, roaming == nil, let bridge = host?.bridge,
            let (columns, rows, bytes) = await bridge.above(id, rows: rows), bytes.count <= 4 << 20
        else { return nil }
        let screen = Screen(columns, rows)
        screen.feed(bytes)
        return screen
    }

    func key(_ code: UInt16, text: String = "", extra: UInt8 = 0, action: UInt8 = 0) {
        guard let live else { return }
        // A key that is held goes on with the modifier it went down with.
        if action == 0 { heldWith = modifiers }
        let mods = heldWith | extra
        let chars = mods & 1 != 0 && text.count == 1 ? text.uppercased() : text
        if send(live.key(code, mods, chars, action)), action == 0 { modifiers = locked }
    }

    /// The program shows the end of its text: Claude Code goes there for Control and End, from
    /// wherever it is, and whatever stands in its field.
    func toEndOfText() {
        if let live { _ = send(live.key(14, 4, "", 0)) }
    }

    func type(_ text: String) {
        switch text {
        case "\n", "\r", "\r\n": key(2)
        // Several letters come as a paste, which would open the field.
        case _ where asleep: stirred += 1
        case "\t": key(3)
        case "\u{7f}", "\u{8}": key(4)
        default:
            if text.count == 1 { key(0, text: text) } else { paste(text) }
        }
    }

    enum PasteSource { case terminal, clipboard }

    /// Take pasted words; false when nothing can take them now. One line goes
    /// in as it is, and several do where the program takes them as one paste.
    /// Several from the clipboard, or where each line break would be a
    /// Return, wait in the field over the keys: nothing runs until they are
    /// sent. So does one from the clipboard with characters in it that do not
    /// show: the field says how many. `written` is called once the computer
    /// has the words: until then they are kept, as those of the field are.
    /// An agent that sleeps takes none: what a person pastes there only stirs
    /// its line, and what the app hands it waits in the field.
    @discardableResult
    func paste(_ text: String, source: PasteSource = .terminal, written: (() -> Void)? = nil) -> Bool {
        guard let live, canType, !text.isEmpty else { return false }
        if asleep {
            guard composing || source != .clipboard else {
                stirred += 1
                return false
            }
            compose(adding: text, written: written)
            return true
        }
        let whole = live.frame.bracketedPaste != 0
        let asks = text.hasSeveralLines || source == .clipboard && HiddenCharacters.count(in: text) > 0
        if asks && (source == .clipboard || !whole) {
            compose(adding: text, written: written)
            return true
        }
        // A copied line often brings its line break. Where that would be a
        // Return it stays the person's to press.
        let line = whole ? text : text.withoutLastBreak
        guard let written else { return write(line, enter: false) }
        guard give(text, as: line, enter: false, handed: [written]) else { return false }
        scheduleDraft(.command)
        return true
    }

    private func write(_ text: String, enter: Bool, receipt: ((Bool) -> Void)? = nil) -> Bool {
        guard let live, enter || !text.isEmpty else { return false }
        var data = text.isEmpty ? Data() : live.paste(text)
        if enter { data.append(live.key(2, 0, "", 0)) }
        return send(data, receipt: receipt)
    }

    /// Writes `words` as the program takes them, and keeps them until the
    /// computer says that it has them.
    private func give(_ words: String, as line: String, enter: Bool, handed: [() -> Void]) -> Bool {
        let one = Going(words: words, handed: handed)
        going.append(one)
        guard write(line, enter: enter, receipt: { [weak self] in self?.settle(one.id, taken: $0) }) else {
            going.removeAll { $0.id == one.id }
            return false
        }
        return true
    }

    /// The computer has the words, or the connection ended before it said so.
    /// Then they stand in the field again, before what was written since:
    /// they may have arrived, so only a person sends them once more.
    private func settle(_ id: UUID, taken: Bool) {
        guard let at = going.firstIndex(where: { $0.id == id }) else { return }
        guard taken else {
            // What else is on its way ended with the same connection.
            let words = unsent
            handed = going.flatMap(\.handed) + handed
            going = []
            draft = words
            composing = true
            inputIssue = .unconfirmed
            return
        }
        let one = going.remove(at: at)
        scheduleDraft(.command)
        for tell in one.handed { tell() }
    }

    /// The field over the keys, to write in: with the keyboard.
    func openCompose() {
        inputIssue = nil
        composing = true
        keyboard = true
    }

    /// Words that wait in the field to be read, after what is written there.
    /// The keyboard stays as it is.
    func compose(adding text: String, written: (() -> Void)? = nil) {
        if let written { handed.append(written) }
        draft = draft.followed(by: text.withoutLastBreak)
        composing = true
    }

    /// The keys come back and the words stay. The program's own input takes
    /// the keyboard before the field leaves with it.
    func closeCompose() {
        composing = false
        if keyboard, input?.becomeFirstResponder() != true { keyboard = false }
    }

    /// Insert leaves the words in the line and runs nothing, so it needs a
    /// program that takes several lines as one, or a single line.
    var canInsertDraft: Bool { canType && !draft.isEmpty && (takesLines || !draft.hasSeveralLines) }

    /// Put the field's words in the line, or send them with Return at the end.
    /// They leave the field, and are kept until the computer has them.
    @discardableResult
    func sendDraft(enter: Bool) -> Bool {
        readPasteMode(soon: false)
        guard canType, !draft.isEmpty, enter || canInsertDraft else { return false }
        // The line break at the end is the Return itself.
        let line = enter || !takesLines ? draft.withoutLastBreak : draft
        guard give(draft, as: line, enter: enter, handed: handed) else { return false }
        draft = ""
        closeCompose()
        return true
    }

    /// Programs turn it on and off as their prompt comes and goes. Reading it
    /// goes through the whole screen, so output is followed a moment behind.
    private func readPasteMode(soon: Bool) {
        modeReading?.cancel()
        modeReading = nil
        guard composing else { return }
        guard soon else {
            let now = live.map { $0.frame.bracketedPaste != 0 } ?? false
            if takesLines != now { takesLines = now }
            return
        }
        modeReading = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            self?.readPasteMode(soon: false)
        }
    }

    /// History commands must never become keyboard input to a program
    /// using the alternate screen. A new destination cancels any fling.
    func stopMomentum() {
        scrollGeneration &+= 1
        if pages.presenting {
            pages.finish()
            redraw()
        }
    }

    /// A pan draws a strip of already rendered pages. Only its final
    /// resting row is published to SwiftUI, search, copy mode and VoiceOver.
    func beginPan() -> Bool {
        guard ready, !previewOnly, pages.begin(self, start: firstKnown) else { return false }
        scrollGeneration &+= 1
        scrolling?.cancel()
        scrolling = nil
        evictedTop = nil
        wantedTop = nil
        inFlightTop = nil
        return true
    }

    func finishPan() {
        guard pages.active, let live else { return }
        defer { applyDeferredFit() }
        let top = pages.top
        firstKnown = max(firstKnown, pages.start)
        if top >= pages.end || top >= live.first {
            bottom()
        } else if let page = pages.settled {
            history = page
            historyPosition = ScrollbackPosition(start: min(top, pages.start), top: top, end: live.first)
            pages.finish(preservePosition: true)
            redraw()
        } else if top >= live.start && !live.alternate {
            pages.finish(preservePosition: true)
            showLocalHistory(live, top: top)
        } else if !raw, host?.online == true {
            // Hold the last painted position while the Core assembles
            // the exact viewport, including links split over a page seam.
            scroll(to: top)
        } else {
            pages.finish()
            redraw()
        }
    }

    func earliestOutput() {
        stopMomentum()
        guard let live else { return }
        if raw {
            guard !live.alternate, live.start < live.first else { return }
            showLocalHistory(live, top: live.start)
        } else {
            scroll(to: 0)
        }
    }

    func previousPrompt(before row: UInt64) -> UInt64? {
        guard let live, !live.alternate,
            let earlier = live.prompt(from: row, forward: false),
            earlier >= (raw ? live.start : firstKnown)
        else { return nil }
        return earlier
    }

    // Do not synthesize arrow keys or infer commands from the user's input.
    // Repeated jumps can get ahead of a Bridge reply, like repeated page turns.
    func jumpPrompt(forward: Bool) {
        guard let live, !live.alternate else { return }
        let from = wantedTop ?? inFlightTop ?? historyTop ?? live.first
        let target: UInt64
        if forward {
            guard from < live.first else { return }
            target = live.prompt(from: from, forward: true) ?? live.first
        } else if let previous = previousPrompt(before: from) {
            target = previous
        } else {
            if !showingHistory {
                host?.notice = String(
                    localized:
                        "No earlier prompt in scrollback. The shell must send OSC 133 prompt marks while this Terminal is connected."
                )
            }
            return
        }
        stopMomentum()
        if target >= live.first {
            bottom()
        } else if raw {
            showLocalHistory(live, top: target)
        } else {
            scroll(to: target)
        }
    }

    func historyPage(forward: Bool) {
        stopMomentum()
        guard let live, !raw || !live.alternate else { return }
        let step = max(1, Int(live.rows) - 2)
        scroll(lines: forward ? step : -step)
    }

    func seek(_ fraction: Double, within range: ScrollbackPosition) {
        stopMomentum()
        guard fraction.isFinite, let live, historyTop != nil else { return }
        if fraction >= 1 {
            bottom()
            return
        }
        let top = range.row(at: fraction)
        if raw {
            guard !live.alternate else { return }
            showLocalHistory(live, top: top)
        } else {
            scroll(to: top)
        }
    }

    func selectVisibleText() {
        guard let screen = visible, screen.rows > 0, screen.columns > 0 else { return }
        stopMomentum()
        let top = Int(clamping: screen.first)
        selection = TerminalMark(
            first: .init(row: top, col: 0), last: .init(row: top + Int(screen.rows) - 1, col: Int(screen.columns) - 1))
    }

    func bottom() {
        stopMomentum()
        scrolling?.cancel()
        scrolling = nil
        history = nil
        historyPosition = nil
        evictedTop = nil
        wantedTop = nil
        inFlightTop = nil
        applyDeferredFit()
        redraw()
    }

    func scroll(lines: Int) {
        guard let live, lines != 0 else { return }
        if pages.parked { stopMomentum() }
        guard !raw else {
            if live.alternate { key(lines < 0 ? 9 : 10) } else { scrollRaw(lines) }
            return
        }
        let position = wantedTop ?? inFlightTop ?? historyTop ?? live.first
        let top = max(firstKnown, ScrollbackPosition.shifted(position, by: lines))
        if top >= live.first && !live.alternate {
            bottom()
            return
        }
        scroll(to: top)
    }

    // At most one history request travels at a time, however fast the flick.
    private func scroll(to top: UInt64) {
        wantedTop = top
        guard scrolling == nil, let host, host.canInteract, !raw else { return }
        scrolling = Task { [weak self, weak host] in
            guard let self, let host else { return }
            defer {
                if !Task.isCancelled {
                    scrolling = nil
                    inFlightTop = nil
                    evictedTop = nil
                    if pages.active {
                        pages.finish()
                        redraw()
                    }
                    applyDeferredFit()
                }
            }
            while let target = wantedTop, let live, !Task.isCancelled {
                wantedTop = nil
                inFlightTop = target
                do {
                    let reply = try await host.request(.scroll(id, target))
                    guard !Task.isCancelled, case .scroll(let first, let start, let end, let data) = reply else {
                        return
                    }
                    if self.live !== live {
                        wantedTop = wantedTop ?? target
                        continue
                    }
                    guard let position = ScrollbackPosition(start: start, top: first, end: end) else {
                        throw BridgeFailure.malformed
                    }
                    firstKnown = start
                    if pages.active { pages.finish(preservePosition: first == pages.top && first < end) }
                    if first >= end && !live.alternate {
                        history = nil
                        historyPosition = nil
                    } else {
                        let screen = Screen(live.columns, live.rows)
                        screen.number(first)
                        screen.feed(data)
                        history = screen
                        historyPosition = position
                        if wantedTop == nil { pages.warmEdges(self, at: screen, start: start) }
                    }
                    redraw()
                } catch {
                    if !Task.isCancelled && host.online { host.notice = error.localizedDescription }
                    return
                }
            }
        }
    }

    func readHistory(_ command: Request) async throws -> Reply {
        guard let host else { throw BridgeFailure.disconnected }
        if !raw { return try await host.request(command) }
        guard let screen = live else { throw BridgeFailure.disconnected }
        let reply = try await screen.localHistory(command)
        guard screen === live else { throw CancellationError() }
        return reply
    }

    func clearHistory() {
        pages.reset()
        endFind()
        selection = nil
        if raw {
            live?.clearHistory()
            redraw()
        } else {
            live?.clearHistory()
            live?.clearPrompts()
            firstKnown = live?.first ?? 0
            redraw()
            host?.perform(.clear(id))
        }
    }

    func searchResult(backwards: Bool, after previous: Match?) async throws -> Match? {
        // Backwards is exclusive, forwards inclusive. Advance by a single
        // cell from the first column so overlapping occurrences are found.
        let edge = Position(backwards ? .max : 0, 0)
        var from = previous?.first ?? edge
        if previous != nil, !backwards { from.col = from.col == .max ? .max : from.col + 1 }
        let text = query
        for start in from == edge ? [edge] : [from, edge] {
            try Task.checkCancellation()
            let result = try await readHistory(.find(id, text, start, backwards))
            guard case .match(let hit) = result else { throw BridgeFailure.malformed }
            if let hit { return hit }
        }
        return nil
    }

    func find(backwards: Bool = true, fresh: Bool = false) {
        lookup?.cancel()
        if fresh { match = nil }
        guard !query.isEmpty, let host else {
            match = nil
            if isFinding { bottom() }
            return
        }
        let previous = match
        lookup = Task { [weak self] in
            if fresh { try? await Task.sleep(for: .milliseconds(160)) }
            guard let self, !Task.isCancelled else { return }
            do {
                let result = try await searchResult(backwards: backwards, after: previous)
                try Task.checkCancellation()
                match = result
                if let result, let live {
                    if result.first.row >= live.first && !live.alternate {
                        bottom()
                    } else {
                        let half = UInt64(live.rows) / 2
                        let top = result.first.row > half ? result.first.row - half : 0
                        if raw { showLocalHistory(live, top: top) } else { scroll(to: top) }
                    }
                }
                redraw()
            } catch { if !Task.isCancelled { host.notice = error.localizedDescription } }
        }
    }

    /// Puts Find away. A person who does it goes on reading where it was
    /// found; what is written then goes to the last row, as from anywhere in
    /// the history.
    func endFind(staying: Bool = false) {
        lookup?.cancel()
        isFinding = false
        query = ""
        match = nil
        if staying && showingHistory { redraw() } else { bottom() }
    }

    private func scrollRaw(_ lines: Int) {
        guard let live else { return }
        let offset = ScrollbackPosition.shifted(historyTop ?? live.first, by: lines)
        if offset >= live.first {
            bottom()
            return
        }
        showLocalHistory(live, top: offset)
    }

    private func showLocalHistory(_ live: Screen, top requested: UInt64) {
        let top = min(live.first, max(live.start, requested))
        let screen = Screen(live.columns, live.rows)
        screen.number(top)
        screen.feed(live.viewport(top))
        history = screen
        historyPosition = ScrollbackPosition(start: raw ? live.start : min(firstKnown, top), top: top, end: live.first)
        redraw()
    }
}

extension String {
    /// Without the line break at its end, where it has one.
    var withoutLastBreak: String {
        guard let last, last == "\n" || last == "\r" || last == "\r\n" else { return self }
        return String(dropLast())
    }
    /// With `next` after it, on a line of its own.
    func followed(by next: String) -> String {
        isEmpty || next.isEmpty || withoutLastBreak != self ? self + next : self + "\n" + next
    }
    /// A line break with something after it.
    var hasSeveralLines: Bool { withoutLastBreak.utf8.contains { $0 == 10 || $0 == 13 } }
}
