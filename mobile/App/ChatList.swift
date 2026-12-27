import MoonshipBridge
import SwiftUI
import UIKit

/// The chat's feed as a UICollectionView. A finished row is a cell whose
/// height, once measured for this width and text size, is given to the
/// layout as it is: rows that come in above, a page of older items, are
/// measured before they go in, and what is in view keeps its place on the
/// screen, the first row in sight held by its id. The turn that runs is one
/// cell that only grows. At the end, the end is followed.
struct ChatList: UIViewRepresentable {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let control: ChatListControl
    /// A tap in the feed: the keyboard goes.
    let tapped: () -> Void
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet

    func makeUIView(context: Context) -> ChatListView {
        ChatListView(
            host: host, terminal: terminal, feed: feed, control: control, theme: theme, fleet: fleet, tapped: tapped)
    }

    func updateUIView(_ view: ChatListView, context: Context) { view.theme = theme }

    static func dismantleUIView(_ view: ChatListView, coordinator: ()) { view.stop() }
}

extension EnvironmentValues {
    /// The feed's width: a message takes at most a share of it.
    @Entry var chatWidth: CGFloat = 0
}

/// What the chat view and its list say to each other.
@MainActor @Observable final class ChatListControl {
    /// The end is in sight.
    var atEnd = true
    /// Something was said there since it was not.
    var unseen = false
    @ObservationIgnored var toEnd: ((_ animated: Bool) -> Void)?
}

/// Where a conversation stands: at its newest words, which it follows, or where
/// somebody reads further up. It is kept with the conversation, by what names a
/// row, for others come under it while nobody looks. Who comes back within five
/// minutes is where they read; one that is opened, or come back to later, stands
/// at its end.
@MainActor final class ChatStand {
    /// No farther from the end than this is at it.
    static let slack: CGFloat = 48
    static let kept: Duration = .seconds(300)
    /// A row at the top where somebody reads, and how far down the screen it
    /// began and ended.
    struct Place: Equatable {
        var row: String
        var y: CGFloat
        var ends: CGFloat
    }
    /// The end is followed until somebody goes up, and again once it is reached.
    /// Rows that come never end that, nor a finger that rests, trembles, or goes a
    /// little and comes back.
    private(set) var follows = true {
        didSet { if follows { (place, seen, unseen) = (nil, newest, false) } }
    }
    /// Where somebody reads: a row of the list, and where that is all of the
    /// running turn, the one of its rows. That turn's end takes the first away.
    var place: (row: Place, within: Place?)?
    /// How far somebody went up from the end, whatever came there meanwhile.
    private var up: CGFloat = 0
    private var left: ContinuousClock.Instant?
    /// The list that shows it.
    private weak var list: AnyObject?
    /// The last words of the conversation, by their place and how long they are, and those
    /// there were as the end was left.
    private var newest = (at: 0.0, long: 0), seen = (at: 0.0, long: 0)
    /// Something was said since the end was left: a step alone is no words.
    private(set) var unseen = false

    /// The conversation has these items; `renewed`: another count of them began.
    func heard(_ items: [ChatItem], renewed: Bool = false) {
        let last = items.last(where: \.says)
        newest = (last?.at ?? 0, last?.text.utf8.count ?? 0)
        // Taken back, what comes next is new again.
        if follows || renewed || newest.at < seen.at { seen = newest }
        unseen = !follows && !renewed && (unseen || newest > seen)
    }

    /// Something in a row was pressed that opens or folds under its line: that stays where
    /// it is.
    func presses() { (list as? ChatListView)?.opens() }

    /// Somebody moved the list by so much toward older rows, and it is so far from
    /// its end now.
    func moved(_ rows: CGFloat, end: CGFloat) {
        if end <= Self.slack, follows || rows < 0 || end <= 1 {
            (up, follows) = (max(0, end), true)
        } else {
            up = max(0, up + rows)
            if up > Self.slack { follows = false }
        }
    }

    /// The list was brought to where it is so far from its end.
    func stands(_ end: CGFloat) { (up, follows) = (max(0, end), end <= Self.slack) }

    /// Nobody looks at it in this list any more. Where another took its place
    /// that has come before this one goes, that is looked at: then this is false.
    @discardableResult func leaves(_ list: AnyObject? = nil, at now: ContinuousClock.Instant = .now) -> Bool {
        guard self.list === list else { return false }
        (self.list, left) = (nil, now)
        return true
    }

    /// Somebody comes to it.
    func comes(_ list: AnyObject? = nil, at now: ContinuousClock.Instant = .now) {
        self.list = list
        if place == nil || left.map({ now - $0 >= Self.kept }) == true { stands(0) }
        left = nil
    }
}

/// The rows the cells show, by id; the running turn's apart, so that its
/// growth reaches only its own cell.
@MainActor @Observable final class ChatRowStore {
    static let running = "running-"
    static let more = "more"
    /// What waits to be sent, at the conversation's end.
    static let queue = "queue"
    /// The row of a cell: that is told of a change to this one, and of no other.
    @MainActor @Observable final class Shown {
        fileprivate(set) var row: ChatFeed.Row?
        fileprivate init(_ row: ChatFeed.Row?) { self.row = row }
    }
    @ObservationIgnored var rows: [String: ChatFeed.Row] = [:] {
        didSet {
            for (id, held) in shown {
                guard let one = held.one else {
                    shown[id] = nil
                    continue
                }
                if one.row != rows[id] { one.row = rows[id] }
            }
        }
    }
    /// For as long as a cell has it.
    private struct Held { weak var one: Shown? }
    @ObservationIgnored private var shown = [String: Held]()
    var live: [ChatFeed.Row] = []
    /// Where each of those lies in their cell.
    @ObservationIgnored var places: [String: CGRect] = [:]
    /// What opens the menus of the messages that wait.
    let menus = QueueMenus()

    func shown(_ id: String) -> Shown {
        if let one = shown[id]?.one { return one }
        let one = Shown(rows[id])
        shown[id] = Held(one: one)
        return one
    }
}

/// The place of older items: they are on their way, or come as somebody goes up to it.
struct ChatOlder: View {
    let comes: Bool
    var body: some View {
        ZStack { if comes { ProgressView() } }.frame(maxWidth: .infinity).frame(height: 28)
    }
}

/// A row in the reading column: its leading edge where the stack had it.
struct ChatListColumn<Content: View>: View {
    let content: Content
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    init(@ViewBuilder content: () -> Content) { self.content = content() }

    var body: some View {
        // Every row at its own height: a stack in a cell shares the cell's out
        // evenly, and a row higher than its share was drawn over the next one.
        content.fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Measure.edge).frame(maxWidth: measure).frame(maxWidth: .infinity)
    }
}

/// A cell's content: its row from the store, or all of the running turn.
struct ChatListRow: View {
    let store: ChatRowStore
    let id: String
    let shown: ChatRowStore.Shown
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    var body: some View {
        ChatListColumn {
            if id == ChatRowStore.more {
                ChatOlder(comes: feed.paging)
            } else if id.hasPrefix(ChatRowStore.running) {
                let cell = id
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(store.live) { row in
                        ChatRowView(host: host, terminal: terminal, feed: feed, row: row, works: true)
                            .onGeometryChange(for: CGRect.self) {
                                $0.frame(in: .named(cell))
                            } action: {
                                store.places[row.id] = $0
                            }
                    }
                }
                .coordinateSpace(.named(cell))
            } else if id == ChatRowStore.queue {
                ChatQueue(host: host, feed: feed, menus: store.menus).padding(.top, ChatType.between)
            } else if let row = shown.row {
                ChatRowView(host: host, terminal: terminal, feed: feed, row: row)
            }
        }
    }
}

final class ChatListCell: UICollectionViewCell {
    override func preferredLayoutAttributesFitting(
        _ attributes: UICollectionViewLayoutAttributes
    ) -> UICollectionViewLayoutAttributes {
        let fitted = attributes.copy() as? UICollectionViewLayoutAttributes ?? attributes
        fitted.size.height = height(width: attributes.size.width)
        return fitted
    }

    /// The height its content takes at this width, to the pixel: the one
    /// measure for cells on screen and rows measured before they go in.
    func height(width: CGFloat) -> CGFloat {
        let size = contentView.systemLayoutSizeFitting(
            CGSize(width: width, height: UIView.layoutFittingCompressedSize.height),
            withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel)
        let scale = max(1, traitCollection.displayScale)
        return (size.height * scale).rounded(.up) / scale
    }
}

final class ChatCollectionView: UICollectionView {
    var laidOut: (() -> Void)?
    private let layout: ChatListLayout
    /// It takes another size, or lays its rows out: what moves them then is nobody's
    /// wish.
    private(set) var settles = false
    /// A message that is held at an end of it takes it along, as a finger does.
    var carried = false
    /// Some of what it says is marked: it does not go to its end by itself.
    var isMarked = false
    /// Until then it is on its way somewhere, softly, and goes to no end meanwhile.
    var glides: ContinuousClock.Instant?

    init(_ layout: ChatListLayout) {
        self.layout = layout
        super.init(frame: .zero, collectionViewLayout: layout)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// Where it stands with its last row at its foot; by its rows, as its content is
    /// still as high as the screen of before where they are fewer.
    var end: CGFloat { max(-adjustedContentInset.top, layout.rows - bounds.height + adjustedContentInset.bottom) }

    /// As the keyboard comes or goes, or the field grows, it is as far from its end
    /// as before where that is followed, and else what is at its top stays there.
    /// UIKit would keep its middle, and move the rows by half of what it grew.
    override var frame: CGRect {
        get { super.frame }
        set {
            let (size, y) = (bounds.size, contentOffset.y)
            let under = end - y
            settling {
                super.frame = newValue
                contentOffset.y = layout.stand.follows ? end - under : min(y, end)
                // Rows that do not fill it go along with its foot, in the same move. Another
                // width gives them other heights, which the view around it sees to.
                if bounds.width == size.width, layout.rows < max(size.height, bounds.height) { layoutIfNeeded() }
            }
        }
    }

    override func layoutSubviews() {
        settling { super.layoutSubviews() }
        laidOut?()
    }

    private func settling(_ work: () -> Void) {
        let outer = settles
        settles = true
        work()
        settles = outer
    }
}

/// Rows one under another, at the heights measured: each brings its own room
/// (`ChatFeed.Row.room`), so that one of no height takes none. What is held
/// stays still: when a row above the first one in sight takes its measured
/// height, the offset moves by as much in the same pass.
final class ChatListLayout: UICollectionViewLayout {
    static let top: CGFloat = 12
    static let bottom: CGFloat = 12
    var ids: [String] = [] {
        didSet { index = Dictionary(ids.enumerated().map { ($1, $0) }, uniquingKeysWith: { a, _ in a }) }
    }
    /// Heights measured, by row, for each width and text size.
    private var cache: [String: [String: CGFloat]] = [:]
    /// The width and text size of the heights in use.
    var bucket = ""
    /// Those heights, changed in place.
    var heights: [String: CGFloat] {
        get { cache[bucket] ?? [:] }
        _modify { yield &cache[bucket, default: [:]] }
    }
    /// The height a row has now holds for no other width or text size.
    func forget(others id: String) {
        for key in cache.keys where key != bucket { cache[key]?[id] = nil }
    }
    /// Rows measured in this pass: a cell on the screen may not know yet what
    /// was drawn in it, and says its height of before.
    var fresh = Set<String>()
    var estimate: CGFloat = 60
    /// Where the conversation stands: at its end the view goes there, but under a
    /// finger.
    let stand: ChatStand
    /// It goes there now, and nothing in sight is held.
    var pins: Bool {
        guard stand.follows, let view = collectionView else { return stand.follows }
        let list = view as? ChatCollectionView
        return !view.isTracking && !view.isDecelerating && list?.carried != true && list?.isMarked != true
            && list?.glides.map({ $0 > .now }) != true
    }

    init(stand: ChatStand) {
        self.stand = stand
        super.init()
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// All the offset was moved by to hold what is in view, and how many
    /// rows on screen came out other than measured: the meter reads them.
    private(set) var held: CGFloat = 0
    private(set) var unlike = 0
    private var frames: [CGRect] = []
    private var index: [String: Int] = [:]
    private var height: CGFloat = 0
    /// How high its rows are, with nothing over them.
    private(set) var rows: CGFloat = 0

    private func build() {
        guard let view = collectionView else { return }
        let count = view.numberOfSections > 0 ? view.numberOfItems(inSection: 0) : 0
        let width = view.bounds.width
        frames.removeAll(keepingCapacity: true)
        var y = Self.top
        let heights = heights
        for i in 0..<count {
            let h = max(0, i < ids.count ? heights[ids[i]] ?? estimate : estimate)
            frames.append(CGRect(x: 0, y: y, width: width, height: h))
            y += h
        }
        var total = y + Self.bottom
        rows = total
        // Fewer rows than the screen holds sit at its foot, as a chat's do.
        let room = view.bounds.height - view.adjustedContentInset.top - view.adjustedContentInset.bottom
        if total < room {
            for i in frames.indices { frames[i].origin.y += room - total }
            total = room
        }
        height = total
    }

    override func prepare() {
        super.prepare()
        build()
    }

    override var collectionViewContentSize: CGSize { CGSize(width: collectionView?.bounds.width ?? 0, height: height) }

    /// The first row whose foot is below `y`.
    private func first(below y: CGFloat) -> Int {
        var low = 0
        var high = frames.count
        while low < high {
            let mid = (low + high) / 2
            if frames[mid].maxY <= y { low = mid + 1 } else { high = mid }
        }
        return low
    }

    override func layoutAttributesForElements(in rect: CGRect) -> [UICollectionViewLayoutAttributes]? {
        var result = [UICollectionViewLayoutAttributes]()
        var i = first(below: rect.minY)
        while i < frames.count, frames[i].minY <= rect.maxY {
            result.append(attributes(i))
            i += 1
        }
        return result
    }

    override func layoutAttributesForItem(at path: IndexPath) -> UICollectionViewLayoutAttributes? {
        path.item < frames.count ? attributes(path.item) : nil
    }

    private func attributes(_ i: Int) -> UICollectionViewLayoutAttributes {
        let attributes = UICollectionViewLayoutAttributes(forCellWith: IndexPath(item: i, section: 0))
        attributes.frame = frames[i]
        return attributes
    }

    override func shouldInvalidateLayout(forBoundsChange bounds: CGRect) -> Bool {
        bounds.size != collectionView?.bounds.size
    }

    override func shouldInvalidateLayout(
        forPreferredLayoutAttributes preferred: UICollectionViewLayoutAttributes,
        withOriginalAttributes original: UICollectionViewLayoutAttributes
    ) -> Bool {
        abs(preferred.size.height - original.size.height) > 0.01
            && !(preferred.indexPath.item < ids.count && fresh.contains(ids[preferred.indexPath.item]))
    }

    override func invalidationContext(
        forPreferredLayoutAttributes preferred: UICollectionViewLayoutAttributes,
        withOriginalAttributes original: UICollectionViewLayoutAttributes
    ) -> UICollectionViewLayoutInvalidationContext {
        let context = super.invalidationContext(
            forPreferredLayoutAttributes: preferred, withOriginalAttributes: original)
        let i = preferred.indexPath.item
        guard i < ids.count else { return context }
        let before = height
        let hold = pins ? nil : firstInSight()
        if heights[ids[i]] != nil && !ids[i].hasPrefix(ChatRowStore.running) && ids[i] != ChatRowStore.queue {
            unlike += 1
        }
        heights[ids[i]] = preferred.size.height
        build()
        // A row above the one held took its height: the offset moves with it.
        if let hold, i < hold.index {
            let shift = frames[hold.index].minY - hold.y
            context.contentOffsetAdjustment = CGPoint(x: 0, y: shift)
            held += shift
        }
        context.contentSizeAdjustment = CGSize(width: 0, height: height - before)
        return context
    }

    /// The rows in sight, and those that are no farther from it than `room`.
    func near(_ room: CGFloat) -> Range<Int> {
        guard let view = collectionView else { return 0..<0 }
        let from = first(below: view.contentOffset.y - room)
        let foot = view.contentOffset.y + view.bounds.height + room
        var to = from
        while to < min(frames.count, ids.count), frames[to].minY < foot { to += 1 }
        return from..<to
    }

    /// The first row with a height in sight, but the spinner over the top. Where the
    /// place that older items come to is in sight, the first one under it: what is over
    /// it makes room for them.
    func firstInSight(among keep: Set<String>? = nil) -> (index: Int, id: String, y: CGFloat)? {
        guard let view = collectionView else { return nil }
        let top = view.contentOffset.y + view.adjustedContentInset.top
        let bottom = view.contentOffset.y + view.bounds.height - view.adjustedContentInset.bottom
        var i = first(below: top)
        var found: (index: Int, id: String, y: CGFloat)?
        var over = found
        while i < frames.count, i < ids.count, frames[i].minY < bottom {
            let id = ids[i]
            if id == ChatFeed.Row.gap {
                (found, over) = (nil, found)
            } else if found == nil, frames[i].height > 0, id != ChatRowStore.more, keep?.contains(id) ?? true {
                found = (i, id, frames[i].minY)
            }
            i += 1
        }
        return found ?? over
    }

    func minY(of id: String) -> CGFloat? { index[id].flatMap { $0 < frames.count ? frames[$0].minY : nil } }
    func maxY(of id: String) -> CGFloat? { index[id].flatMap { $0 < frames.count ? frames[$0].maxY : nil } }

    /// The offset moved by the list to hold what is in view.
    func note(held shift: CGFloat) { held += shift }
}

/// The view under the chat: the collection, the rows' store, and a cell kept
/// apart to measure rows before they go in.
final class ChatListView: UIView, UICollectionViewDelegate, UIGestureRecognizerDelegate {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let control: ChatListControl
    var theme: Theme {
        didSet { if theme != oldValue { refit() } }
    }
    private let fleet: Fleet
    private let tapped: () -> Void
    private let layout: ChatListLayout
    let collection: ChatCollectionView
    private var source: UICollectionViewDiffableDataSource<Int, String>!
    private let store = ChatRowStore()
    private let marks = ChatMarks()
    private var marking: ChatMarkView!
    /// How high the rows were, and how far they were moved to hold what is in
    /// sight, as what is marked was drawn last.
    private var marked: (rows: CGFloat, held: CGFloat) = (0, 0)
    private let sizer = ChatListCell()
    /// The diagrams and formulas of the rows that were measured, and how far
    /// they were then.
    private var drawings: [String: (ones: [ChatDrawing], turn: Int)] = [:]
    /// Counted up after each row with any: its views measure no other, for
    /// they may not have heard yet of what changed in them.
    private var sized = 0
    /// The rows as the collection has them.
    private(set) var shown: [String] = []
    private var queued = false
    private var measuring = false
    private var stopped = false
    /// The first row in sight, and where on the screen it was: how far it is from
    /// there by now somebody moved it.
    private var mark: (row: String, y: CGFloat, size: CGSize)?
    /// The list moves by itself, which is nobody's wish to leave the end.
    private var moves = false
    /// Goes to the end once no finger lies on the list.
    private var waits = false
    /// What was pressed is being laid out, open or folded.
    private var opening: Task<Void, Never>?
    /// The rows from the one at the top of what is in sight on, as they were then.
    private var before = [Laid]()
    /// How many pages of older items came by themselves, one after the other, since
    /// somebody moved the list: a turn folded to a line fills no screen, however many of
    /// its steps came.
    private var pages = 0
    private static let pagesByItself = 4
    private var away: [NSObjectProtocol] = []
    private var settled: Settled?
    /// The turn at work, and the rows whose answers were near to what is in sight.
    private var running: String?, near = 0..<0
    #if DEBUG
        var meter: ChatListMeter?
    #endif

    init(
        host: Computer, terminal: Terminal, feed: ChatFeed, control: ChatListControl, theme: Theme, fleet: Fleet,
        tapped: @escaping () -> Void
    ) {
        self.host = host
        self.terminal = terminal
        self.feed = feed
        self.control = control
        self.theme = theme
        self.fleet = fleet
        self.tapped = tapped
        layout = ChatListLayout(stand: feed.stand)
        collection = ChatCollectionView(layout)
        super.init(frame: .zero)
        feed.stand.comes(self)
        feed.hide(.list, false)
        collection.backgroundColor = .clear
        collection.contentInsetAdjustmentBehavior = .never
        collection.keyboardDismissMode = .interactive
        collection.alwaysBounceVertical = true
        collection.delegate = self
        collection.accessibilityIdentifier = "chat-feed"
        collection.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(collection)
        sizer.isHidden = true
        addSubview(sizer)
        let registration = UICollectionView.CellRegistration<ChatListCell, String> { [unowned self] cell, _, id in
            let width = collection.bounds.width
            let row = store.shown(id)
            cell.contentConfiguration = UIHostingConfiguration {
                ChatListRow(store: store, id: id, shown: row, host: host, terminal: terminal, feed: feed)
                    .environment(\.theme, theme).environment(fleet).environment(\.chatWidth, width)
                    .environment(feed.drawings).environment(\.chatMarks, .together(marks))
            }
            .margins(.all, 0).minSize(height: 0)
        }
        source = UICollectionViewDiffableDataSource(collectionView: collection) { view, path, id in
            view.dequeueConfiguredReusableCell(using: registration, for: path, item: id)
        }
        let tap = UITapGestureRecognizer(target: self, action: #selector(tap))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        collection.addGestureRecognizer(tap)
        collection.laidOut = { [weak self] in self?.laidOut() }
        marks.row = { [store] id in store.rows[id] ?? store.live.first { $0.id == id } }
        marks.opened = { [weak self] in self?.feed.opened ?? [] }
        marking = ChatMarkView(marks, over: collection)
        marking.turned = { [weak self] in self?.marked($0) }
        marking.quotes = { [weak self] in
            guard let self, terminal.chatTakesWords else { return nil }
            return { words, row in self.feed.quote(words, own: self.marks.row(row)?.isOwn == true) }
        }
        control.toEnd = { [weak self] animated in self?.goToEnd(animated: animated) }
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in
            self.refit()
        }
        #if DEBUG
            if ChatListMeter.on { meter = ChatListMeter(list: self) }
        #endif
        observe()
        observeGrowth()
        ChatDrawings.shared.lists.add(self)
        // The time that the app was away counts as well.
        away = [
            NotificationCenter.default.addObserver(
                forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    feed.stand.leaves(self)
                    feed.hide(.app, true)
                }
            },
            NotificationCenter.default.addObserver(
                forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated { self?.comes() } },
        ]
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func stop() {
        stopped = true
        opening?.cancel()
        control.toEnd = nil
        if feed.stand.leaves(self) { feed.hide(.list, true) }
        for one in away { NotificationCenter.default.removeObserver(one) }
        away = []
    }

    private func comes() {
        feed.stand.comes(self)
        feed.hide(.app, false)
        follow()
        report()
    }

    /// While something is marked it is for that.
    @objc private func tap(_ tap: UITapGestureRecognizer) {
        if marks.stands { marking.tapped(at: tap.location(in: marking)) } else { tapped() }
    }

    /// Who marks something reads there: the end is not followed until nothing is
    /// marked any more, and then only from where it is.
    private func marked(_ stands: Bool) {
        collection.isMarked = stands
        feed.stand.stands(stands ? .infinity : end - collection.contentOffset.y)
        keepPlace()
        report()
        if !stands { follow() }
    }

    /// A tap on what opens a menu, as the words of a message that waits do, is
    /// that menu's alone: the keyboard going would close it at once.
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        return !store.menus.hears(touch)
            && !sequence(first: touch.view, next: { $0?.superview }).prefix { $0 != nil && $0 !== collection }
                .contains { $0 is UIControl }
    }

    // MARK: Following the feed

    private func observe() {
        guard !stopped else { return }
        withObservationTracking {
            _ = feed.items
            _ = feed.state
            _ = feed.opened
            _ = feed.left
            _ = feed.rests
            _ = feed.shows
            _ = feed.sought
            _ = feed.more
            _ = feed.floor
            _ = feed.ready
            _ = feed.newAfter
            // What waits at the end: a message being changed, or kept on this phone.
            _ = feed.editing
            _ = feed.outbox
        } onChange: { [weak self] in
            Task { @MainActor in
                self?.observe()
                self?.schedule()
            }
        }
    }

    /// More words come to what is said or printed now: its row alone takes them.
    private func observeGrowth() {
        guard !stopped else { return }
        withObservationTracking {
            _ = feed.grown
        } onChange: { [weak self] in
            Task { @MainActor in
                self?.observeGrowth()
                self?.grow()
            }
        }
    }

    private func grow() {
        guard !stopped, collection.bounds.width > 0 else { return }
        var (live, isOther) = (store.live, false)
        for at in live.indices {
            if let row = live[at].grown({ [feed] id in feed.items.last { $0.id == id } }) { (live[at], isOther) = (row, true) }
        }
        // Rows wait to go in, or it grows in one that is measured by itself: all are read anew.
        guard isOther, made == nil, !queued else { return schedule() }
        store.live = live
        told(shown, live)
        follow()
        report()
    }

    private func schedule() {
        made = nil
        guard !queued else { return }
        queued = true
        DispatchQueue.main.async { [weak self] in
            self?.queued = false
            self?.update()
        }
    }

    /// The rows now: what isn't measured yet is measured first, a few
    /// milliseconds a frame, and goes in with the rest once it is.
    private func update() {
        guard !stopped, collection.bounds.width > 0 else { return }
        // While rows are measured over several frames the feed is read once.
        let next = made ?? read()
        made = next
        // The running turn grows in its own cell meanwhile.
        if let run = next.ids.last(where: { $0.hasPrefix(ChatRowStore.running) }), shown.contains(run) {
            store.live = next.live
        }
        let showing = Set(shown)
        let unknown = next.ids.filter {
            layout.heights[$0] == nil && !showing.contains($0) && !$0.hasPrefix(ChatRowStore.running)
                && $0 != ChatRowStore.more && $0 != ChatRowStore.queue
        }
        if !unknown.isEmpty && !measure(unknown, next.rows) { return }
        made = nil
        apply(next)
        redraw()
        // What was said out of sight lays nothing out.
        report()
        nears(anew: true)
    }

    /// The files that the answers in sight name, and those a screen from it, are asked
    /// for: as others come near, and where the rows are others (`anew`).
    private func nears(anew: Bool = false) {
        let now = layout.near(collection.bounds.height)
        guard anew || now != near else { return }
        near = now
        var answers = [ChatItem]()
        for id in shown[now.clamped(to: shown.indices)] {
            let rows = id.hasPrefix(ChatRowStore.running) ? store.live : store.rows[id].map { [$0] } ?? []
            for case .text(let item, _) in rows { answers.append(item) }
        }
        feed.linked.near(answers, running: running)
    }

    /// Rows take their new heights where a diagram or a formula was drawn
    /// since they were measured, and what is read stays where it is: those
    /// in sight now, before their cells are laid out anew, each other once
    /// all of its own are drawn.
    func redraw() {
        guard !drawings.isEmpty, !stopped, collection.bounds.width > 0 else { return }
        let seen = Set(collection.indexPathsForVisibleItems.compactMap { $0.item < shown.count ? shown[$0.item] : nil })
        let changed = shown.filter { id in
            guard store.rows[id] != nil, let had = drawings[id], had.turn != had.ones.reduce(0, { $0 + $1.turn })
            else { return false }
            layout.forget(others: id)
            // Rows that are measured to go in do so first: this follows them.
            return seen.contains(id) || made == nil && had.ones.allSatisfy(\.settled)
        }
        guard !changed.isEmpty else { return }
        let hold = layout.pins ? nil : layout.firstInSight()
        let over = shown.prefix(hold?.index ?? 0)
        let height = { [layout] in over.reduce(0) { $0 + (layout.heights[$1] ?? layout.estimate) } }
        let before = height()
        var shift: CGFloat = 0
        for id in changed where seen.contains(id) {
            measure(id, store.rows[id])
            if let hold, id == hold.id { shift = moved(in: hold.index, from: hold.y) }
        }
        _ = measure(changed.filter { !seen.contains($0) }, store.rows)
        shift += height() - before
        layout.fresh = Set(changed)
        defer { layout.fresh = [] }
        byItself {
            layout.invalidateLayout()
            if shift != 0 {
                layout.note(held: shift)
                collection.contentOffset.y += shift
            }
            collection.layoutIfNeeded()
        }
    }

    /// How far what is read in a row on the screen, measured just now, moves
    /// within it: as far as the end of the last drawing that begins over it.
    private func moved(in item: Int, from y: CGFloat) -> CGFloat {
        guard let cell = collection.cellForItem(at: IndexPath(item: item, section: 0)) else { return 0 }
        let top = collection.contentOffset.y + collection.adjustedContentInset.top - y
        sizer.frame.size.height = layout.heights[shown[item]] ?? 0
        sizer.layoutIfNeeded()
        let (before, after) = (ChatDrawingMark.places(in: cell), ChatDrawingMark.places(in: sizer))
        guard before.count == after.count, let last = before.lastIndex(where: { $0.minY < top }) else { return 0 }
        return after[last].maxY - before[last].maxY
    }

    /// The feed's rows read last, until the feed changes.
    private var made: Made?
    private struct Made {
        var ids: [String]
        var rows: [String: ChatFeed.Row]
        var live: [ChatFeed.Row]
        var running: ChatItem?
        /// What the finished rows were made of: they change only with it.
        var settled: Settled

        /// The row that this one is now, or that holds its first step with others.
        func holding(_ row: String) -> String? {
            if ids.contains(row) { return row }
            guard row.hasPrefix(ChatFeed.Row.run) else { return nil }
            let step = row.dropFirst(ChatFeed.Row.run.count)
            return ids.first { rows[$0]?.holds(String(step)) == true }
        }
    }
    private struct Settled: Equatable {
        var items: [ChatItem]
        var state: ChatState?
        var opened: Set<String>
        var left: [String: Int]
        var rests: [String: ChatFeed.Rest]
        var shows: ChatShows
        /// Whether the head of the turn at work is among them, as it says for how long
        /// that has worked.
        var works: Bool
        /// Whether the person left off at one of them.
        var new: Bool
    }

    /// The rows now. A turn folds as it ends: where somebody reads in it, it stays open
    /// until they fold it.
    private func read() -> Made {
        let made = make()
        guard let place = feed.stand.place, held(place, in: made) == nil,
            let turn = turn(of: place.row.row), !feed.opened.contains(turn),
            feed.items.contains(where: { $0.id == turn && $0["end"] != nil })
        else { return made }
        feed.opened.insert(turn)
        return make()
    }

    /// The turn that a row is of.
    private func turn(of row: String) -> String? {
        if row.hasPrefix(ChatRowStore.running) { return String(row.dropFirst(ChatRowStore.running.count)) }
        let run = ChatFeed.Row.run
        let id = row.hasPrefix(run) ? String(row.dropFirst(run.count)) : row
        return feed.items.first { $0.id == id }?.turn
    }

    private func make() -> Made {
        let floor = feed.more ? feed.floor : nil
        let items = ChatFeed.whole(feed.items, more: feed.more, floor: floor)
        let running = items.last { $0.kind == "turn" && $0["end"] == nil }
        // Of a turn that ran before the conversation came here only what is newer is in
        // its cell: a page that goes into a cell would move what is read in it.
        let live = running.flatMap { turn in feed.began.flatMap { turn.at < $0 ? $0 : nil } }
        var rows = ChatFeed.rows(
            items, state: feed.state, opened: feed.opened, shows: feed.shows, over: feed.over, left: feed.left,
            rests: feed.rests, floor: floor, live: live)
        if let at = feed.newAfter?.over(rows, items) { rows.insert(.new(at: rows[at].at), at: at) }
        var cut = rows.count
        let head = running.map { "turn-" + $0.id }
        if let at = rows.firstIndex(where: { $0.id == head }) {
            cut = live.map { live in rows[at...].firstIndex { $0.at >= live } ?? rows.endIndex } ?? at
        }
        var ids = [String]()
        ids.reserveCapacity(cut + 2)
        var byID = [String: ChatFeed.Row](minimumCapacity: cut)
        // Where rows from long before are over what is on its way, its place says so.
        if feed.more && feed.ready && !rows.contains(where: { $0.id == ChatFeed.Row.gap }) {
            ids.append(ChatRowStore.more)
        }
        // The head of a turn at work shows nothing until there is something to fold.
        var works = false
        if case .turn(_, _, _, _, true, _)? = rows[..<cut].first(where: { $0.id == head }) { works = true }
        for row in rows[..<cut] where byID[row.id] == nil && (row.id != head || works) {
            ids.append(row.id)
            byID[row.id] = row
        }
        let tail = Array(rows[cut...])
        if let running, !tail.isEmpty { ids.append(ChatRowStore.running + running.id) }
        // What waits to be sent stands where it will once sent.
        if ChatQueue.shows(feed) { ids.append(ChatRowStore.queue) }
        let end = live ?? running?.at ?? .infinity
        // With a step goes what is inside of it, however new.
        var over = Set<String>()
        let settled = items.filter { item in
            guard item.at < end || item["in"]?.string.map(over.contains) == true else { return false }
            over.insert(item.id)
            return true
        }
        return Made(
            ids: ids, rows: byID, live: tail, running: running,
            settled: Settled(
                items: settled, state: feed.state, opened: feed.opened, left: feed.left, rests: feed.rests,
                shows: feed.shows, works: works, new: byID["new"] != nil))
    }

    /// Measures rows for two fifths of a frame; the rest after the next. True
    /// when all are.
    private func measure(_ ids: [String], _ rows: [String: ChatFeed.Row]) -> Bool {
        let start = CACurrentMediaTime()
        let budget = 0.4 / Double(max(60, window?.screen.maximumFramesPerSecond ?? 60))
        for id in ids {
            if CACurrentMediaTime() - start > budget {
                guard !measuring else { return false }
                measuring = true
                Task { @MainActor [weak self] in
                    try? await Task.sleep(for: .milliseconds(1))
                    guard let self else { return }
                    measuring = false
                    if made == nil { redraw() } else { update() }
                }
                return false
            }
            measure(id, rows[id])
        }
        return true
    }

    private func measure(_ id: String, _ row: ChatFeed.Row?) {
        guard let row else { return }
        let width = collection.bounds.width
        let drawn = ChatDrawings.shared.noting {
            sizer.contentConfiguration = UIHostingConfiguration {
                ChatListColumn { ChatRowView(host: host, terminal: terminal, feed: feed, row: row) }
                    .id(sized)
                    .environment(\.theme, theme).environment(fleet).environment(\.chatWidth, width)
                    .environment(feed.drawings).environment(\.chatMarks, .never)
            }
            .margins(.all, 0).minSize(height: 0)
            // The size of a cell in the list: what is laid out relative to its container sees the same.
            sizer.frame = CGRect(x: 0, y: 0, width: width, height: 400)
            sizer.layoutIfNeeded()
            layout.heights[id] = sizer.height(width: width)
        }
        drawings[id] = drawn.isEmpty ? nil : (drawn, drawn.reduce(0) { $0 + $1.turn })
        if !drawn.isEmpty { sized += 1 }
    }

    private func apply(_ made: Made) {
        let ids = made.ids
        // What is read, before the rows of now take its cells.
        let hold = layout.pins ? nil : hold(in: made)
        if made.settled != settled {
            store.rows = made.rows
            settled = made.settled
        }
        store.live = made.live
        running = made.running?.id
        defer { told(ids, made.live) }
        guard ids != shown else {
            follow()
            seek()
            // A page that brought only a turn's tail: the next one.
            loadIfNearTop()
            return
        }
        #if DEBUG
            let before = meter?.places()
        #endif
        let old = Set(shown)
        let came = ids.drop { $0 == ChatRowStore.more }.prefix { !old.contains($0) }.count
        let back = old.isEmpty ? feed.stand.place.flatMap { held($0, in: made) } : nil
        if old.isEmpty, back == nil { feed.stand.stands(0) }
        shown = ids
        layout.ids = ids
        var snapshot = NSDiffableDataSourceSnapshot<Int, String>()
        snapshot.appendSections([0])
        snapshot.appendItems(ids)
        byItself {
            source.apply(snapshot, animatingDifferences: false)
            collection.layoutIfNeeded()
            if let back, let y = layout.minY(of: back.row) {
                collection.contentOffset.y = min(y - back.y, end)
                // The height of the turn at work is known once its cell was in sight.
                collection.layoutIfNeeded()
                collection.contentOffset.y = min(y - back.y, end)
            } else if layout.pins {
                pinToEnd()
            } else if let hold, let y = hold.ends ? layout.maxY(of: hold.row) : layout.minY(of: hold.row) {
                // The row held is where it was on the screen, in this same pass, as far as
                // what is under it fills that.
                let target = min(y - hold.y, end)
                layout.note(held: target - collection.contentOffset.y)
                collection.contentOffset.y = target
            }
            collection.layoutIfNeeded()
        }
        #if DEBUG
            meter?.applied(before: before, page: came > 0 && !old.isEmpty)
        #endif
        follow()
        keepPlace()
        seek()
        loadIfNearTop()
    }

    /// What is marked goes by the rows as they are now.
    private func told(_ ids: [String], _ live: [ChatFeed.Row]) {
        let running = live.map(\.id)
        if !marks.has(ids.flatMap { $0.hasPrefix(ChatRowStore.running) ? running : [$0] }) { marking.clear() }
        marking.moved()
    }

    /// What stays where it is on the screen while other rows go in: where a row begins,
    /// or, of a run of steps that now begins with others, where it ends.
    private struct Hold {
        var row: String
        var y: CGFloat
        var ends = false
    }

    private func hold(in made: Made) -> Hold? {
        guard let (row, within) = reading() else { return nil }
        if made.ids.contains(row.row) { return Hold(row: row.row, y: row.y) }
        let read = within ?? row
        if let now = made.holding(read.row) {
            return now == read.row ? Hold(row: now, y: read.y) : Hold(row: now, y: read.ends, ends: true)
        }
        if let left = layout.firstInSight(among: Set(made.ids)) {
            return Hold(row: left.id, y: left.y - collection.contentOffset.y)
        }
        // None in sight is left: the line they folded into stands at the top.
        return turn(of: row.row).map { "turn-" + $0 }.flatMap { made.ids.contains($0) ? $0 : nil }
            .map { Hold(row: $0, y: collection.adjustedContentInset.top) }
    }

    /// The row to stand at for who comes back: the one they read, or what holds that
    /// by now with others.
    private func held(_ place: (row: ChatStand.Place, within: ChatStand.Place?), in made: Made) -> ChatStand.Place? {
        if made.ids.contains(place.row.row) { return place.row }
        let read = place.within ?? place.row
        guard let now = made.holding(read.row) else { return nil }
        guard now != read.row else { return read }
        return ChatStand.Place(row: now, y: max(read.y, collection.adjustedContentInset.top), ends: read.ends)
    }

    /// The row at the top of what is in sight, and where that is the turn at work, the
    /// one of its rows.
    private func reading() -> (row: ChatStand.Place, within: ChatStand.Place?)? {
        guard let first = layout.firstInSight(), let ends = layout.maxY(of: first.id) else { return nil }
        let above = collection.contentOffset.y
        let cell = ChatStand.Place(row: first.id, y: first.y - above, ends: ends - above)
        guard first.id.hasPrefix(ChatRowStore.running) else { return (row: cell, within: nil) }
        let top = collection.adjustedContentInset.top - cell.y
        for row in store.live {
            guard let at = store.places[row.id], at.maxY > top else { continue }
            return (row: cell, within: ChatStand.Place(row: row.id, y: cell.y + at.minY, ends: cell.y + at.maxY))
        }
        return (row: cell, within: nil)
    }

    // MARK: Scrolling

    /// A turn that was opened from elsewhere comes into sight, its first row
    /// at the top, and is read from there; so does a step. What was looked for stands in the
    /// middle.
    private func seek() {
        guard let sought = feed.sought else { return }
        feed.sought = nil
        let own = shown.first { store.rows[$0]?.turn == sought.id } ?? shown.first { store.rows[$0]?.has(sought.id) == true }
        let live = store.live.contains { $0.has(sought.id) }
        guard let row = own ?? (live ? shown.first { $0.hasPrefix(ChatRowStore.running) } : nil) else { return }
        let inset = collection.adjustedContentInset
        let room = collection.bounds.height - inset.top - inset.bottom
        /// `minY`, `height`: of what is gone to, in its row.
        func goes(to minY: CGFloat, _ height: CGFloat) {
            guard let top = layout.minY(of: row) else { return }
            let over = sought.middle ? max(0, (room - height) / 2) : 0
            let place = max(-inset.top, min(top + minY - over - inset.top, end))
            feed.stand.stands(end - place)
            byItself {
                collection.contentOffset.y = place
                collection.layoutIfNeeded()
            }
        }
        /// To the step itself, among the others of its row, and in long words to those looked for.
        func closer() {
            guard let item = shown.firstIndex(of: row),
                let cell = collection.cellForItem(at: IndexPath(item: item, section: 0)),
                let place = (sought.middle ? ChatStepMark.place(of: ChatStepMark.words, in: cell) : nil)
                    ?? ChatStepMark.place(of: sought.id, in: cell)
            else { return }
            goes(to: place.minY, place.height)
        }
        goes(to: 0, (layout.maxY(of: row) ?? 0) - (layout.minY(of: row) ?? 0))
        closer()
        keepPlace()
        report()
        feed.lands(sought.id)
        guard sought.middle else { return }
        // A row that was in sight says a moment later where in it what was found is.
        let at = collection.contentOffset.y
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(50))
            guard let self, !stopped, feed.sought == nil, collection.contentOffset.y == at else { return }
            closer()
            keepPlace()
            report()
        }
    }

    private var end: CGFloat { collection.end }

    private func pinToEnd() {
        guard abs(collection.contentOffset.y - end) > 0.01 else { return }
        byItself { collection.contentOffset.y = end }
    }

    /// Goes to the end that is followed: under a finger once that is gone, however
    /// little it moved.
    private func follow() {
        guard feed.stand.follows, !stopped else { return }
        if layout.pins { return pinToEnd() }
        guard !waits else { return }
        waits = true
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(100))
            self?.waits = false
            self?.follow()
        }
    }

    /// What was pressed opens or folds under its line, which stays where it is, also at the
    /// end: that is followed again once all of it is laid out, and only where it is in sight
    /// still. Where little of what opened would be, as under the last line of a conversation,
    /// the list goes on to it.
    func opens() {
        feed.stand.stands(.infinity)
        before = laid()
        opening?.cancel()
        opening = Task { [weak self] in
            while true {
                try? await Task.sleep(for: .milliseconds(120))
                guard !Task.isCancelled, let self, !stopped else { return }
                if made == nil, !queued, !measuring { break }
            }
            self?.opened()
        }
    }

    private func opened() {
        opening = nil
        if !feed.stand.follows {
            let place = min(collection.contentOffset.y + intoSight(), max(end, collection.contentOffset.y))
            if place > collection.contentOffset.y + 1 {
                if UIAccessibility.isReduceMotionEnabled {
                    byItself { collection.contentOffset.y = place }
                } else {
                    collection.glides = .now + .milliseconds(500)
                    collection.setContentOffset(CGPoint(x: 0, y: place), animated: true)
                }
            }
            feed.stand.stands(end - place <= 1 && !marks.stands ? 0 : .infinity)
        }
        keepPlace()
        report()
        follow()
    }

    /// Where a row begins, one of the turn at work by itself, and how high it is.
    private struct Laid {
        let id: String
        let y, high: CGFloat
    }

    private func laid() -> [Laid] {
        guard let first = layout.firstInSight()?.index else { return [] }
        return shown[min(first, shown.count)...].flatMap { id -> [Laid] in
            guard let y = layout.minY(of: id), let ends = layout.maxY(of: id) else { return [] }
            guard id.hasPrefix(ChatRowStore.running) else { return [Laid(id: id, y: y, high: ends - y)] }
            return store.live.compactMap { row in
                store.places[row.id].map { Laid(id: row.id, y: y + $0.minY, high: $0.height) }
            }
        }
    }

    /// How far the list goes on for what was opened to be in sight.
    private func intoSight() -> CGFloat {
        let was = Dictionary(before.map { ($0.id, $0.high) }, uniquingKeysWith: { one, _ in one })
        let now = laid()
        // What opens is at the end of the row it was pressed in, or in rows of its own under it.
        guard !was.isEmpty, let row = now.first(where: { $0.high > (was[$0.id] ?? 0) + 1 }) else { return 0 }
        let inset = collection.adjustedContentInset
        let foot = collection.contentOffset.y + collection.bounds.height - inset.bottom
        // Of rows that came the first lines are enough to read on from. What a row opened in
        // itself, as what a step printed, is looked at whole, and the way to the end stands over
        // the last fifty of what is in sight.
        let least: CGFloat = was[row.id] == nil ? 56 : 120
        return Self.goesOn(
            for: now.reduce(0) { $0 + $1.high } - before.reduce(0) { $0 + $1.high },
            seen: foot - row.y - (was[row.id] ?? 0),
            least: UIFontMetrics.default.scaledValue(for: least, compatibleWith: traitCollection),
            room: collection.bounds.height - inset.top - inset.bottom)
    }

    /// What is `high` was opened under a line in sight, and so much of it is `seen`: with less
    /// than the `least` of it, and than all, the list goes on until all of it is, or half of its
    /// `room` full.
    static func goesOn(for high: CGFloat, seen: CGFloat, least: CGFloat, room: CGFloat) -> CGFloat {
        guard high > 0, seen > -least / 2, seen < min(high, least) else { return 0 }
        return max(0, min(high + ChatListLayout.bottom, room / 2) - seen)
    }

    /// The end is no longer followed: the meter scrolls.
    func release() { feed.stand.stands(.infinity) }

    private func byItself(_ move: () -> Void) {
        let outer = moves
        moves = true
        UIView.performWithoutAnimation(move)
        moves = outer
        noteMark()
    }

    private func noteMark() {
        mark = layout.firstInSight().map { ($0.id, $0.y - collection.contentOffset.y, collection.bounds.size) }
    }

    /// Kept while the person reads, for when they come back.
    private func keepPlace() { feed.stand.place = feed.stand.follows ? nil : reading() }

    private func goToEnd(animated: Bool) {
        feed.stand.stands(0)
        collection.setContentOffset(CGPoint(x: 0, y: end), animated: animated)
        report()
    }

    private var width: CGFloat = 0

    override func layoutSubviews() {
        if bounds.width != width || layout.bucket.isEmpty {
            width = bounds.width
            refit()
            update()
        }
        super.layoutSubviews()
    }

    /// At another width or text size: the heights of that one, and the end or the row in
    /// sight held, which UIKit loses as it makes the rows anew.
    private func refit() {
        let hold = feed.stand.follows ? nil : layout.firstInSight()
        let screen = hold.map { $0.y - collection.contentOffset.y }
        layout.bucket = "\(bounds.width) \(traitCollection.preferredContentSizeCategory.rawValue)"
        byItself {
            collection.frame = bounds
            var snapshot = source.snapshot()
            if snapshot.numberOfItems > 0 {
                snapshot.reconfigureItems(snapshot.itemIdentifiers)
                source.apply(snapshot, animatingDifferences: false)
            }
            layout.invalidateLayout()
            collection.layoutIfNeeded()
            if let hold, let screen, let y = layout.minY(of: hold.id) {
                collection.contentOffset.y = min(y - screen, end)
            } else {
                follow()
            }
        }
    }

    private func laidOut() {
        if !moves { follow() }
        // What folded at the end leaves no room under it.
        if opening != nil, !collection.isTracking, !collection.isDecelerating, collection.contentOffset.y > end {
            pinToEnd()
        }
        report()
        nears()
        let room = CGRect(origin: .zero, size: collection.contentSize)
        if marking.frame != room { marking.frame = room }
        let now = (rows: layout.rows, held: layout.held)
        if marks.stands, now != marked { marking.moved() }
        marked = now
    }

    /// Where the end is followed there is no way to it to show, as under a finger that
    /// rests while rows come.
    private func report() {
        let atEnd = feed.stand.follows || end - collection.contentOffset.y < ChatStand.slack
        if control.atEnd != atEnd { control.atEnd = atEnd }
        if control.unseen != feed.stand.unseen { control.unseen = feed.stand.unseen }
    }

    private func loadIfNearTop() {
        // Older items load before the top is reached, or the place that they come to
        // under rows from long before: within one and a half screens of it, and once the
        // page before has gone in.
        guard made == nil, !queued else { return }
        let top = layout.minY(of: ChatFeed.Row.gap) ?? 0
        guard collection.contentOffset.y < top + collection.bounds.height * 1.5 else {
            pages = 0
            return
        }
        // Where there is nothing to read yet, more of it always comes.
        let reads = shown.contains { $0 != ChatRowStore.more }
        guard !reads || !feed.stand.follows || pages < Self.pagesByItself else { return }
        if feed.loadOlder(), feed.stand.follows { pages += 1 }
    }

    /// Whatever moved the rows on the screen, but the list itself and the room it has, is
    /// somebody's wish: a finger, a wheel, the keys, what reads the screen out, a tap at
    /// its top.
    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        if !moves {
            if !collection.settles, let mark, mark.size == scrollView.bounds.size, let y = layout.minY(of: mark.row) {
                let rows = y - scrollView.contentOffset.y - mark.y
                if abs(rows) > 0.01 {
                    pages = 0
                    feed.stand.moved(rows, end: end - scrollView.contentOffset.y)
                    keepPlace()
                }
            }
            noteMark()
        }
        report()
        loadIfNearTop()
    }

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        collection.glides = nil
        marking.scrolls()
        feed.stays()
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate goesOn: Bool) {
        if !goesOn { marking.rests() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { marking.rests() }

    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) {
        collection.glides = nil
        if feed.stand.follows { pinToEnd() }
    }

    // MARK: For the meter

    /// Where each row in sight is in the window, by id.
    func places() -> [String: CGFloat] {
        var places = [String: CGFloat]()
        for path in collection.indexPathsForVisibleItems where path.item < shown.count {
            guard let cell = collection.cellForItem(at: path), cell.bounds.height > 0 else { continue }
            places[shown[path.item]] = cell.convert(CGPoint.zero, to: nil).y
        }
        return places
    }

    var held: CGFloat { layout.held }
    var unlike: Int { layout.unlike }
}
