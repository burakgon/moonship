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
    @ObservationIgnored var toEnd: ((_ animated: Bool) -> Void)?
}

/// Where a person was reading a chat: the row at the top of it, and how far
/// down the screen that began. The list made anew when they come back to it,
/// from the page of new work or its Terminal, stands there again; another
/// chat in between, and it opens at its end.
struct ChatPlace {
    weak var feed: ChatFeed?
    let row: String
    let y: CGFloat
}

/// The rows the cells show, by id; the running turn's apart, so that its
/// growth reaches only its own cell.
@MainActor @Observable final class ChatRowStore {
    static let running = "running-"
    static let more = "more"
    /// What waits to be sent, at the conversation's end.
    static let queue = "queue"
    var rows: [String: ChatFeed.Row] = [:]
    var live: [ChatFeed.Row] = []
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
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    var body: some View {
        ChatListColumn {
            if id == ChatRowStore.more {
                ProgressView().frame(maxWidth: .infinity).frame(height: 28)
            } else if id.hasPrefix(ChatRowStore.running) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(store.live) { ChatRowView(host: host, terminal: terminal, feed: feed, row: $0) }
                }
            } else if id == ChatRowStore.queue {
                ChatQueue(feed: feed).padding(.top, ChatType.between)
            } else if let row = store.rows[id] {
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
    override func layoutSubviews() {
        super.layoutSubviews()
        laidOut?()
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
    /// The end is followed: nothing above is held, the view goes to the end.
    var following = true
    /// All the offset was moved by to hold what is in view, and how many
    /// rows on screen came out other than measured: the meter reads them.
    private(set) var held: CGFloat = 0
    private(set) var unlike = 0
    private var frames: [CGRect] = []
    private var index: [String: Int] = [:]
    private var height: CGFloat = 0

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
        let hold = following ? nil : firstInSight()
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

    /// The first row with a height in sight, but the spinner over the top.
    func firstInSight(among keep: Set<String>? = nil) -> (index: Int, id: String, y: CGFloat)? {
        guard let view = collectionView else { return nil }
        let top = view.contentOffset.y + view.adjustedContentInset.top
        let bottom = view.contentOffset.y + view.bounds.height - view.adjustedContentInset.bottom
        var i = first(below: top)
        while i < frames.count, i < ids.count, frames[i].minY < bottom {
            let id = ids[i]
            if frames[i].height > 0, id != ChatRowStore.more, keep?.contains(id) ?? true {
                return (i, id, frames[i].minY)
            }
            i += 1
        }
        return nil
    }

    func minY(of id: String) -> CGFloat? { index[id].flatMap { $0 < frames.count ? frames[$0].minY : nil } }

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
    private let layout = ChatListLayout()
    let collection: ChatCollectionView
    private var source: UICollectionViewDiffableDataSource<Int, String>!
    private let store = ChatRowStore()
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
    private var settled: Settled?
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
        collection = ChatCollectionView(frame: .zero, collectionViewLayout: layout)
        super.init(frame: .zero)
        if fleet.chatPlace?.feed !== feed { fleet.chatPlace = nil }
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
            cell.contentConfiguration = UIHostingConfiguration {
                ChatListRow(store: store, id: id, host: host, terminal: terminal, feed: feed)
                    .environment(\.theme, theme).environment(fleet).environment(\.chatWidth, width)
                    .environment(feed.drawings)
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
        control.toEnd = { [weak self] animated in self?.goToEnd(animated: animated) }
        registerForTraitChanges([UITraitPreferredContentSizeCategory.self]) { (self: Self, _: UITraitCollection) in
            self.refit()
        }
        #if DEBUG
            if ChatListMeter.on { meter = ChatListMeter(list: self) }
        #endif
        observe()
        ChatDrawings.shared.lists.add(self)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func stop() {
        stopped = true
        control.toEnd = nil
    }

    @objc private func tap() { tapped() }

    /// A tap on what opens a menu is that menu's alone: the keyboard going
    /// would close it at once.
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        !sequence(first: touch.view, next: { $0?.superview }).prefix { $0 != nil && $0 !== collection }
            .contains { $0 is UIControl }
    }

    // MARK: Following the feed

    private func observe() {
        guard !stopped else { return }
        withObservationTracking {
            _ = feed.items
            _ = feed.state
            _ = feed.opened
            _ = feed.shows
            _ = feed.sought
            _ = feed.more
            _ = feed.ready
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
        let next = made ?? make()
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
        let hold = layout.following ? nil : layout.firstInSight()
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
        UIView.performWithoutAnimation {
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
    }
    private struct Settled: Equatable {
        var items: ArraySlice<ChatItem>
        var state: ChatState?
        var opened: Set<String>
        var shows: ChatShows
    }

    private func make() -> Made {
        let items = ChatFeed.whole(feed.items, more: feed.more)
        let rows = ChatFeed.rows(
            Array(items), state: feed.state, opened: feed.opened, shows: feed.shows, over: feed.over)
        let running = items.last { $0.kind == "turn" && $0["end"] == nil }
        var cut = rows.count
        if let running, let at = rows.firstIndex(where: { $0.id == "turn-" + running.id }) { cut = at }
        var ids = [String]()
        ids.reserveCapacity(cut + 2)
        var byID = [String: ChatFeed.Row](minimumCapacity: cut)
        if feed.more && feed.ready { ids.append(ChatRowStore.more) }
        for row in rows[..<cut] where byID[row.id] == nil {
            ids.append(row.id)
            byID[row.id] = row
        }
        let live = Array(rows[cut...])
        if let running, !live.isEmpty { ids.append(ChatRowStore.running + running.id) }
        // What waits to be sent stands where it will once sent.
        if ChatQueue.shows(feed) { ids.append(ChatRowStore.queue) }
        let boundary = running.flatMap { turn in items.firstIndex { $0.id == turn.id } } ?? items.endIndex
        let settled = Settled(items: items[..<boundary], state: feed.state, opened: feed.opened, shows: feed.shows)
        return Made(ids: ids, rows: byID, live: live, running: running, settled: settled)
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
                    .environment(feed.drawings)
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
        if made.settled != settled {
            store.rows = made.rows
            settled = made.settled
        }
        store.live = made.live
        guard ids != shown else {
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
        let back = old.isEmpty ? fleet.chatPlace.flatMap { ids.contains($0.row) ? $0 : nil } : nil
        if back != nil { layout.following = false }
        let hold = layout.following ? nil : layout.firstInSight(among: Set(ids))
        let screen = hold.map { $0.y - collection.contentOffset.y }
        shown = ids
        layout.ids = ids
        var snapshot = NSDiffableDataSourceSnapshot<Int, String>()
        snapshot.appendSections([0])
        snapshot.appendItems(ids)
        UIView.performWithoutAnimation {
            source.apply(snapshot, animatingDifferences: false)
            collection.layoutIfNeeded()
            if layout.following {
                pinToEnd()
            } else if let back, let y = layout.minY(of: back.row) {
                collection.contentOffset.y = min(y - back.y, end)
            } else if let hold, let screen, let y = layout.minY(of: hold.id) {
                // The row held is where it was on the screen, in this same pass.
                let target = y - screen
                layout.note(held: target - collection.contentOffset.y)
                collection.contentOffset.y = target
            }
            collection.layoutIfNeeded()
        }
        #if DEBUG
            meter?.applied(before: before, page: came > 0 && !old.isEmpty)
        #endif
        seek()
        loadIfNearTop()
    }

    // MARK: Scrolling

    /// A turn that was opened from elsewhere comes into sight, its first row
    /// at the top, and is read from there.
    private func seek() {
        guard let turn = feed.sought else { return }
        feed.sought = nil
        guard let row = shown.first(where: { store.rows[$0]?.turn == turn }), let y = layout.minY(of: row)
        else { return }
        let place = min(y - collection.adjustedContentInset.top, end)
        layout.following = end - place < 48
        collection.contentOffset.y = place
        collection.layoutIfNeeded()
        keepPlace()
        report()
    }

    private var end: CGFloat {
        max(
            -collection.adjustedContentInset.top,
            collection.contentSize.height - collection.bounds.height + collection.adjustedContentInset.bottom)
    }

    private func pinToEnd() {
        if abs(collection.contentOffset.y - end) > 0.01 { collection.contentOffset.y = end }
    }

    /// The end is no longer followed: the meter scrolls.
    func release() { layout.following = false }

    /// Kept while the person reads, for when they come back.
    private func keepPlace() {
        fleet.chatPlace =
            layout.following
            ? nil
            : layout.firstInSight().map {
                ChatPlace(feed: feed, row: $0.id, y: $0.y - collection.contentOffset.y)
            }
    }

    private func goToEnd(animated: Bool) {
        layout.following = true
        fleet.chatPlace = nil
        collection.setContentOffset(CGPoint(x: 0, y: end), animated: animated)
        report()
    }

    private var width: CGFloat = 0

    override func layoutSubviews() {
        // Another width or text size: the heights of that one, the row in sight held.
        let size = traitCollection.preferredContentSizeCategory.rawValue
        if bounds.width != width || layout.bucket.isEmpty {
            let hold = layout.following ? nil : layout.firstInSight()
            let screen = hold.map { $0.y - collection.contentOffset.y }
            width = bounds.width
            layout.bucket = "\(bounds.width) \(size)"
            collection.frame = bounds
            collection.layoutIfNeeded()
            if let hold, let screen, let y = layout.minY(of: hold.id) { collection.contentOffset.y = y - screen }
            if source.snapshot().numberOfItems > 0 { refit() }
            update()
        }
        super.layoutSubviews()
    }

    private func refit() {
        layout.bucket = "\(bounds.width) \(traitCollection.preferredContentSizeCategory.rawValue)"
        var snapshot = source.snapshot()
        snapshot.reconfigureItems(snapshot.itemIdentifiers)
        source.apply(snapshot, animatingDifferences: false)
        layout.invalidateLayout()
    }

    private func laidOut() {
        if layout.following && !collection.isTracking && !collection.isDecelerating { pinToEnd() }
        report()
    }

    private func report() {
        let atEnd = end - collection.contentOffset.y < 48
        if control.atEnd != atEnd { control.atEnd = atEnd }
    }

    private func loadIfNearTop() {
        // Older items load before the top is reached: within one and a half
        // screens of it, and once the page before has gone in.
        guard made == nil, !queued else { return }
        if collection.contentOffset.y < collection.bounds.height * 1.5 { feed.loadOlder() }
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        if scrollView.isTracking || scrollView.isDecelerating {
            layout.following = end - scrollView.contentOffset.y < 48
            keepPlace()
        }
        report()
        loadIfNearTop()
    }

    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) {
        if layout.following { pinToEnd() }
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
