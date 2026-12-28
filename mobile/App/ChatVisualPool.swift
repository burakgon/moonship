import MoonshipBridge
import SwiftUI
import WebKit

/// A page that is drawn now: its view of the web, and what comes of it for the answer it stands in.
@MainActor private final class VisualLiving {
    let page: VisualPage
    let web: VisualWeb
    private(set) var width: CGFloat
    weak var visuals: VisualPages?
    /// Where it stands; none while it is only ready to, or was just scrolled past.
    weak var place: VisualPlace? { didSet { if place !== oldValue { oldValue?.lets(go: self) } } }
    private var height: PageHeight
    private var changes: Task<Void, Never>?
    /// A finger was on it: what it did there goes with it.
    private(set) var isUsed = false
    private(set) var isDone = false

    init(
        _ page: VisualPage, _ drawn: VisualPage.Drawn, look: VisualLook, width: CGFloat, list: WKContentRuleList,
        store: WKWebsiteDataStore, visuals: VisualPages?
    ) {
        (self.page, self.width, self.visuals) = (page, width, visuals)
        let known = page.knownHeight(width, look)
        height = PageHeight(known.map(Double.init))
        var told: (VisualWeb.Told) -> Void = { _ in }
        web = VisualWeb(
            drawn, look: look, list: list, store: store,
            size: CGSize(width: width, height: known ?? PageHeight.unknown)
        ) { told($0) }
        told = { [weak self] in self?.heard($0) }
    }

    private func heard(_ told: VisualWeb.Told) {
        switch told {
        case .high(let high):
            stands(at: web.web.bounds.width)
            if height.take(high), let stands = height.stands {
                page.takes(stands, at: width, web.look, of: web.drawn.stamp)
                // In an answer its place takes that height, and it with that.
                if place == nil { web.web.frame.size.height = stands }
            }
            changed()
        case .loaded: changed()
        case .used: isUsed = true
        case .link(let url): place?.opens(url)
        case .gone: VisualPool.shared.lets(go: self)
        case .stopped:
            VisualPool.shared.lets(go: self)
            visuals?.stopped(page)
        }
    }

    /// The device was folded or turned: it is laid out anew and says how high it is there. What a person did
    /// in it stays.
    func stands(at width: CGFloat) {
        guard abs(width - self.width) > 0.5 else { return }
        self.width = width
        height = PageHeight(page.knownHeight(width, web.look).map(Double.init))
        changed()
    }

    /// Other colours and other letters, without a new load.
    func wear(_ look: VisualLook) {
        guard look != web.look else { return }
        web.wear(look)
        height = PageHeight(page.knownHeight(width, look).map(Double.init))
        changed()
    }

    /// Once nothing of it changes for a moment, how it looks is kept for when it rests. What it loads
    /// from elsewhere may never come: it is not waited for longer than a few seconds.
    private func changed() {
        changes?.cancel()
        changes = Task { [weak self] in
            try? await Task.sleep(for: VisualPool.still)
            for _ in 0..<40 where !Task.isCancelled && self?.web.isLoaded == false {
                try? await Task.sleep(for: .milliseconds(100))
            }
            guard !Task.isCancelled, let self else { return }
            await keepsLook()
            isDone = true
            VisualPool.shared.weigh()
        }
    }

    /// `rests`: it goes now, and one that there is no picture of comes again as one that nobody saw.
    func keepsLook(rests: Bool = false) async {
        let look = web.look
        let picture = await web.picture()
        guard look == web.look, page.drawn?.stamp == web.drawn.stamp, picture != nil || !rests else { return }
        page.looks(picture, look, width)
        VisualPool.shared.looked(at: page)
    }

    func close() {
        changes?.cancel()
        web.close()
    }
}

/// The pages that are alive: at most three of all, those nearest to the middle of what is in sight. The
/// others stand as they looked last. One that comes near is drawn before it is in sight where it is not known
/// how high it is, so that it stands there as high as it is, and one that was just scrolled past rests as the
/// person left it.
@MainActor final class VisualPool {
    static let shared = VisualPool()
    static let most = 3
    /// So long nothing of a page changes before a picture of it is taken.
    static var still = Duration.milliseconds(350)
    /// Faster than so many points in a second none is begun: nobody reads there.
    private static let fast: CGFloat = 1800
    /// So many pixels all pictures of pages have together, at most.
    private static let pixels: CGFloat = 24_000_000

    private let places = NSHashTable<VisualPlace>.weakObjects()
    private var alive = [VisualLiving]()
    private var due: Task<Void, Never>?
    private var lists = [Bool: WKContentRuleList]()
    /// What pages load is kept for the others of their conversation, in memory and only while one is drawn.
    private let stores = NSMapTable<VisualPages, WKWebsiteDataStore>.weakToStrongObjects()
    /// Those that are to be drawn before they are in sight, and where.
    private var ahead: (pages: [VisualPage], look: VisualLook, width: CGFloat, visuals: VisualPages, room: UIView)?
    private var seen: (y: CGFloat, at: CFTimeInterval)?
    private var speed: CGFloat = 0

    private init() {
        NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { VisualPool.shared.spares() } }
        NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { VisualPool.shared.weigh() } }
    }

    /// How many are drawn now, for the tests.
    var count: Int { alive.count }
    func web(of page: VisualPage) -> VisualWeb? { alive.first { $0.page === page }?.web }

    fileprivate func comes(_ place: VisualPlace) {
        places.add(place)
        weigh()
    }

    fileprivate func goes(_ place: VisualPlace) {
        places.remove(place)
        weigh()
    }

    /// The list moves under them.
    func scrolls() {
        guard places.count > 0 || ahead != nil else { return }
        weigh(soon: false)
    }

    /// Looks who is nearest, once for all that changes now.
    func weigh(soon: Bool = true) {
        guard due == nil else { return }
        due = Task { [weak self] in
            if soon { await Task.yield() } else { try? await Task.sleep(for: .milliseconds(100)) }
            guard let self else { return }
            due = nil
            choose()
        }
    }

    /// These come into sight next: `room` is what they are drawn in, under the list.
    func readies(_ pages: [VisualPage], look: VisualLook, width: CGFloat, for visuals: VisualPages, in room: UIView) {
        ahead = pages.isEmpty ? nil : (pages, look, width, visuals, room)
        weigh()
    }

    /// The list that they come into sight in is there no more.
    func leaves(_ room: UIView) {
        guard ahead?.room === room else { return }
        ahead = nil
        weigh()
    }

    private struct Wish {
        let place: VisualPlace
        let page: VisualPage
        let drawn: VisualPage.Drawn
        /// How far it is from what is in sight, and from the middle of that.
        let gap, off: CGFloat
        /// It is in sight, and there is nothing to show for it yet.
        let isBare: Bool
        let isUsed: Bool
    }

    private func choose() {
        measureSpeed()
        guard UIApplication.shared.applicationState != .background else { return }
        var wishes = places.allObjects.compactMap(wish).sorted { one, other in
            if one.isUsed != other.isUsed { return one.isUsed }
            if one.isBare != other.isBare { return one.isBare }
            return (one.gap, one.off) < (other.gap, other.off)
        }
        // A page that stands in two answers is alive in the nearer one.
        var known = Set<ObjectIdentifier>()
        wishes.removeAll { !known.insert(ObjectIdentifier($0.page)).inserted }
        let chosen = wishes.prefix(Self.most)
        var (room, ready) = (Self.most - chosen.count, [VisualLiving]())
        for one in alive where !chosen.contains(where: { $0.page === one.page && $0.drawn.stamp == one.web.drawn.stamp }) {
            guard one.place?.window == nil, isAhead(one), isDrawn(one) else {
                rests(one)
                continue
            }
            if one.isDone {
                ready.append(one)
            } else if room > 0 {
                room -= 1
                makesReady(one)
            } else { rests(one) }
        }
        let next = room > 0 ? nextAhead() : nil
        if next != nil { room -= 1 }
        // One that is ready, or was just scrolled past, stays as a person left it where nobody needs its room.
        for one in ready.reversed() {
            if room > 0 {
                room -= 1
                one.place = nil
                one.web.web.removeFromSuperview()
            } else { rests(one) }
        }
        for wish in chosen { if let one = alive.first(where: { $0.page === wish.page }) { stands(one, as: wish) } }
        // A view of the web takes a moment to be made: one at a time, and the list moves on between them.
        let bare = chosen.filter { wish in !alive.contains { $0.page === wish.page } }
        if let first = bare.first, begins(first) {
            weigh(soon: false)
        } else if let next {
            begins(next)
        }
        spare()
    }

    private func wish(_ place: VisualPlace) -> Wish? {
        guard let window = place.window, let page = place.page, let look = place.look, case .drawn(let drawn)? = place.stand,
            place.bounds.width > 1
        else { return nil }
        let list = place.list
        let seen = (list ?? window).convert((list ?? window).bounds, to: nil), own = place.convert(place.bounds, to: nil)
        let gap = max(0, own.minY - seen.maxY, seen.minY - own.maxY)
        guard gap <= seen.height else { return nil }
        let isBare = gap == 0 && !page.hasLook(look, place.bounds.width)
        let used = alive.first { $0.page === page }?.isUsed == true
        return Wish(
            place: place, page: page, drawn: drawn, gap: gap, off: abs(own.midY - seen.midY), isBare: isBare,
            isUsed: gap == 0 && used)
    }

    private func stands(_ one: VisualLiving, as wish: Wish) {
        guard let look = wish.place.look else { return }
        one.stands(at: wish.place.bounds.width)
        one.wear(look)
        wish.place.takes(one)
    }

    /// Whether it does.
    private func begins(_ wish: Wish) -> Bool {
        guard speed < Self.fast, let look = wish.place.look, let visuals = wish.place.visuals,
            let one = made(wish.page, wish.drawn, look: look, width: wish.place.bounds.width, visuals: visuals)
        else { return false }
        wish.place.takes(one)
        return true
    }

    // MARK: Before it is in sight

    private func isAhead(_ one: VisualLiving) -> Bool { ahead?.pages.contains { $0 === one.page } == true }

    /// It is drawn still as it was made: not one that was written anew, or that waits for its person by now.
    private func isDrawn(_ one: VisualLiving) -> Bool {
        guard case .drawn(let drawn)? = one.visuals?.stand(one.page) else { return false }
        return drawn.stamp == one.web.drawn.stamp
    }

    /// It is drawn under the list, where nobody sees it: out of a window nothing of it would go on.
    private func makesReady(_ one: VisualLiving) {
        guard let room = ahead?.room, one.web.web.superview !== room else { return }
        one.place = nil
        room.addSubview(one.web.web)
    }

    private func nextAhead() -> (page: VisualPage, drawn: VisualPage.Drawn)? {
        guard let ahead, ahead.room.window != nil, speed < Self.fast,
            !alive.contains(where: { $0.place == nil && !$0.isDone })
        else { return nil }
        for page in ahead.pages where page.knownHeight(ahead.width, ahead.look) == nil {
            guard !alive.contains(where: { $0.page === page }),
                case .drawn(let drawn) = ahead.visuals.stand(page)
            else { continue }
            return (page, drawn)
        }
        return nil
    }

    private func begins(_ next: (page: VisualPage, drawn: VisualPage.Drawn)) {
        guard let ahead, let one = made(next.page, next.drawn, look: ahead.look, width: ahead.width, visuals: ahead.visuals)
        else { return }
        makesReady(one)
    }

    // MARK: Making and leaving one

    private func made(
        _ page: VisualPage, _ drawn: VisualPage.Drawn, look: VisualLook, width: CGFloat, visuals: VisualPages
    ) -> VisualLiving? {
        guard let list = lists[!drawn.sealed], VisualDoor.shared.way != .coming else {
            bring(net: !drawn.sealed)
            return nil
        }
        let one = VisualLiving(
            page, drawn, look: look, width: width, list: list, store: store(of: visuals), visuals: visuals)
        alive.append(one)
        return one
    }

    private var bringing = Set<Bool>()

    /// Without the list of what it may load none is drawn, nor before it is known whether the door stands.
    /// Where this device cannot make the list, a page that waits for it says that it stopped, and is tried
    /// again as the person says so.
    private func bring(net: Bool) {
        guard bringing.insert(net).inserted else { return }
        Task {
            await VisualDoor.shared.open()
            let list = try? await VisualRules.list(net: net)
            bringing.remove(net)
            guard let list else {
                for place in places.allObjects {
                    guard case .drawn(let drawn)? = place.stand, drawn.sealed != net else { continue }
                    if let page = place.page { place.visuals?.stopped(page) }
                }
                return
            }
            lists[net] = list
            weigh()
        }
    }

    func store(of visuals: VisualPages) -> WKWebsiteDataStore {
        if let store = stores.object(forKey: visuals) { return store }
        let store = VisualDoor.shared.store()
        stores.setObject(store, forKey: visuals)
        return store
    }

    /// It stands as it looks now from here on: what a person did in it nobody told, and one that was not done
    /// has no picture of how it is.
    private func rests(_ one: VisualLiving) {
        alive.removeAll { $0 === one }
        Task {
            if one.isUsed || !one.isDone { await one.keepsLook(rests: true) }
            one.place = nil
            one.close()
        }
    }

    /// It ended.
    fileprivate func lets(go one: VisualLiving) {
        alive.removeAll { $0 === one }
        one.place = nil
        one.close()
        weigh()
    }

    // MARK: Memory

    /// The pictures of those that no answer shows now go first.
    private var looked = [VisualPage]()

    fileprivate func looked(at page: VisualPage) {
        looked.removeAll { $0 === page }
        looked.append(page)
    }

    private func spare() {
        var all = looked.reduce(0) { $0 + $1.pixels }
        guard all > Self.pixels else { return }
        let shown = Set(places.allObjects.compactMap { $0.window == nil ? nil : $0.page.map(ObjectIdentifier.init) })
        for page in looked where all > Self.pixels && !shown.contains(ObjectIdentifier(page)) {
            all -= page.pixels
            page.spare()
        }
        looked.removeAll { $0.pixels == 0 }
    }

    /// The system needs memory: what is not in sight goes.
    private func spares() {
        let shown = Set(places.allObjects.compactMap { $0.window == nil ? nil : $0.page.map(ObjectIdentifier.init) })
        for one in alive where one.place?.window == nil { lets(go: one) }
        for page in looked where !shown.contains(ObjectIdentifier(page)) { page.spare() }
        looked.removeAll { $0.pixels == 0 }
    }

    private func measureSpeed() {
        let list = places.allObjects.lazy.compactMap(\.list).first
            ?? ahead?.room.superview?.subviews.lazy.compactMap { $0 as? UIScrollView }.first
        let now = CACurrentMediaTime()
        guard let y = list?.contentOffset.y else { return speed = 0 }
        if let seen, now - seen.at > 0.01 { speed = now - seen.at > 0.4 ? 0 : abs(y - seen.y) / (now - seen.at) }
        seen = (y, now)
        // It is looked at once more when it has come to rest.
        if speed >= Self.fast { weigh(soon: false) }
    }
}

/// Where a page stands in its answer: the page itself while it is alive, else as it looked last.
final class VisualPlace: UIView {
    fileprivate(set) weak var visuals: VisualPages?
    fileprivate(set) var page: VisualPage?
    fileprivate(set) var look: VisualLook?
    fileprivate var stand: VisualPages.Stand?
    fileprivate var opens: (URL) -> Void = { _ in }
    fileprivate private(set) var living: VisualLiving?
    private let still = UIImageView()

    init() {
        super.init(frame: .zero)
        clipsToBounds = true
        still.accessibilityIgnoresInvertColors = true
        addSubview(still)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    fileprivate func shows(_ page: VisualPage, _ stand: VisualPages.Stand, _ look: VisualLook, of visuals: VisualPages) {
        guard page !== self.page || stand != self.stand || look != self.look || visuals !== self.visuals else { return }
        if page !== self.page { living?.place = nil }
        (self.page, self.stand, self.look, self.visuals) = (page, stand, look, visuals)
        looks()
        if window != nil { VisualPool.shared.comes(self) }
    }

    /// The list it stands in.
    fileprivate var list: UIScrollView? {
        sequence(first: self as UIView, next: \.superview).dropFirst().lazy.compactMap { $0 as? UIScrollView }.first
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { VisualPool.shared.comes(self) } else { VisualPool.shared.goes(self) }
    }

    /// The picture under the page: that is there at once.
    private func looks() {
        still.image = page.flatMap { page in look.flatMap { page.picture($0, bounds.width) } }
        layoutPicture()
    }

    private func layoutPicture() {
        guard let size = still.image?.size, size.width > 0 else { return still.frame = .zero }
        still.frame = CGRect(x: 0, y: 0, width: bounds.width, height: size.height * bounds.width / size.width)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if still.image == nil || still.frame.width != bounds.width { looks() }
        guard let living, living.web.web.superview === self else { return }
        if living.web.web.frame != bounds { living.web.web.frame = bounds }
        if abs(living.width - bounds.width) > 0.5 { VisualPool.shared.weigh() }
    }

    fileprivate func takes(_ one: VisualLiving) {
        guard living !== one || one.web.web.superview !== self else { return }
        if living !== one { living?.place = nil }
        living = one
        one.place = self
        one.web.web.frame = bounds
        addSubview(one.web.web)
    }

    fileprivate func lets(go one: VisualLiving) {
        guard living === one else { return }
        living = nil
        looks()
        one.web.web.removeFromSuperview()
    }
}

/// A page's place, as wide and as high as it is told.
struct VisualSlot: UIViewRepresentable {
    let page: VisualPage
    let stand: VisualPages.Stand
    let look: VisualLook
    let visuals: VisualPages
    @Environment(\.openURL) private var openURL

    func makeUIView(context: Context) -> VisualPlace { VisualPlace() }

    func updateUIView(_ place: VisualPlace, context: Context) {
        place.opens = { [openURL] in openURL($0) }
        place.shows(page, stand, look, of: visuals)
    }
}
