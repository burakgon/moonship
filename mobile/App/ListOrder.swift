/// In which order the list stands, and which of its drawers are open: by when
/// the person last wrote. It knows no computer and draws nothing:
/// `docs/cases/order.txt` says what it does, and the window and Android do the
/// same.
struct ListOrder: Sendable {
    /// Untouched for so long, drawers may shut and open by themselves.
    static let pause: UInt64 = 3600
    /// For so long after the person last wrote there a drawer stands open, and
    /// a row is no older one.
    static let fresh: UInt64 = 12 * 3600
    /// An older row alone stands where it is: a line for it would save nothing.
    private static let fewest = 2

    /// A project as its computer tells it now.
    struct Told: Equatable, Sendable {
        /// Its computer and its folder: one name for good.
        let key: String
        var pinned = false
        /// When the person last wrote in it at all, by this phone's clock: 0
        /// where they never did, or nobody knows. What an agent or a scheduled
        /// task began in it is later than that.
        var wrote: UInt64 = 0
        /// The same of what is open there and has no row: its shells.
        var shells: UInt64 = 0
        var rows = [Line]()

        /// By what it stands: by the last they wrote in what is there. What was
        /// closed, or put away, holds it up no more, as nothing one sees there
        /// would say why; nor does what they did not begin and never wrote in.
        /// Where nothing else is left, or nobody knows of any, it is by when they
        /// last wrote in it at all.
        var stands: UInt64 {
            let last = rows.map(\.wrote).filter(theirs).max() ?? 0
            return last > 0 ? max(last, shells) : wrote
        }

        /// None of its rows says that: it has none, or they gave a command to a
        /// shell since.
        var untold: Bool {
            let stands = stands
            return rows.allSatisfy { $0.wrote != stands }
        }

        /// Whether a row has its time by what the person did: a program that
        /// begins one leaves the project's where it was.
        private func theirs(_ time: UInt64) -> Bool { wrote == 0 || time <= wrote }
    }

    /// A piece of work or an agent in it.
    struct Line: Equatable, Sendable {
        let key: String
        /// When they last wrote in it, or when it was begun, whoever did.
        var wrote: UInt64 = 0
        /// It works, asks, failed, or has an answer nobody read.
        var alive = false
        var front = false
        var pinned = false

        /// Whether it may go under the line of the older ones.
        fileprivate func older(_ now: UInt64) -> Bool {
            !alive && !front && !pinned && !ListOrder.since(wrote, now)
        }
    }

    /// What the list shows of a project.
    struct Shown: Equatable, Sendable {
        let key: String
        let open: Bool
        /// Its rows from the top, also of a drawer that is shut.
        let rows: [String]
        /// So many of them, at the end, are under one line.
        let older: Int
    }

    /// What a hand did to a drawer last.
    enum Hand: Equatable, Sendable, Codable {
        case opened(UInt64)
        /// Shut, when they had last written there at this time.
        case shut(UInt64)
    }

    private struct Drawer {
        var open: Bool
        /// When they had last written there, as it was told last.
        var wrote: UInt64
        /// The rows it had then, and those of them that are under the line.
        var known: Set<String>
        var older: Set<String>
        /// Nothing is under the line until the drawers are looked at again.
        var all = false

        /// Its rows, those under the line at the end, and how many those are.
        func shown(_ rows: [Line]) -> ([String], Int) {
            let under = all ? [] : rows.filter { older.contains($0.key) }
            guard under.count >= fewest else { return (rows.map(\.key), 0) }
            return ((rows.filter { !older.contains($0.key) } + under).map(\.key), under.count)
        }
    }

    private var touched: UInt64?
    private var drawers = [String: Drawer]()
    private(set) var hands: [String: Hand]

    /// `hands`: what a hand did to its drawers before, kept on the phone.
    init(hands: [String: Hand] = [:]) { self.hands = hands }

    private static func since(_ time: UInt64, _ now: UInt64) -> Bool {
        time > 0 && (now > time ? now - time : 0) < fresh
    }

    /// Those of its rows that may go under the line, never all of them: the last
    /// written stays, also under pinned ones.
    private static func older(_ now: UInt64, _ rows: [Line]) -> [String] {
        let last = rows.map(\.wrote).max()
        let stays = rows.firstIndex { $0.wrote == last }
        return rows.indices.filter { $0 != stays && rows[$0].older(now) }.map { rows[$0].key }
    }

    /// The last written on top, under what is pinned. Where two were written in
    /// at once the one their computer lists first stands first.
    private static func sorted<One>(_ all: [One], pinned: (One) -> Bool, wrote: (One) -> UInt64) -> [One] {
        all.enumerated().sorted { one, other in
            let over = pinned(one.element)
            guard over == pinned(other.element) else { return over }
            return (wrote(other.element), one.offset) < (wrote(one.element), other.offset)
        }.map(\.element)
    }

    /// The person uses the app: from now on no drawer shuts under their hands.
    mutating func touch(_ now: UInt64) { touched = now }

    /// As if nobody had touched it: the drawers are looked at again.
    mutating func release() { touched = nil }

    /// Whether drawers may shut and open by themselves.
    func free(_ now: UInt64) -> Bool {
        touched.map { (now > $0 ? now - $0 : 0) >= Self.pause } ?? true
    }

    mutating func open(_ key: String, _ now: UInt64) {
        hands[key] = .opened(now)
        guard var drawer = drawers[key] else { return }
        // One that stood open keeps its line of older rows.
        drawer.all = drawer.all || !drawer.open
        drawer.open = true
        drawers[key] = drawer
    }

    mutating func shut(_ key: String) {
        guard let drawer = drawers[key] else { return }
        drawers[key]?.open = false
        hands[key] = .shut(drawer.wrote)
    }

    /// The line of its older rows was pressed.
    mutating func more(_ key: String) { drawers[key]?.all = true }

    /// Nothing is known of these any more, not even what a hand did there.
    mutating func forget(where gone: (String) -> Bool) {
        hands = hands.filter { !gone($0.key) }
    }

    /// Takes in what the computers tell now, and says what the list shows.
    mutating func take(_ now: UInt64, _ told: [Told]) -> [Shown] {
        let before = free(now) ? [:] : drawers
        drawers = [:]
        // Pinned ones as their computer lists them.
        return Self.sorted(told, pinned: \.pinned, wrote: { $0.pinned ? 0 : $0.stands }).map { one in
            let rows = Self.sorted(one.rows, pinned: \.pinned, wrote: \.wrote)
            let drawer = before[one.key].map { hold(now, one, rows, $0) } ?? begin(now, one, rows)
            drawers[one.key] = drawer
            let (shown, older) = drawer.shown(rows)
            return Shown(key: one.key, open: drawer.open, rows: shown, older: older)
        }
    }

    /// A drawer as it is at first, and again once nobody used the app for a
    /// while.
    private mutating func begin(_ now: UInt64, _ told: Told, _ rows: [Line]) -> Drawer {
        let open: Bool
        switch hands[told.key] {
        case .shut(let at)? where told.wrote <= at: open = false
        case .opened(let at)? where Self.since(at, now): open = true
        default:
            hands[told.key] = nil
            open = Self.since(told.stands, now) || rows.contains { $0.alive || $0.front }
        }
        return Drawer(
            open: open, wrote: told.wrote, known: Set(rows.map(\.key)), older: Set(Self.older(now, rows)))
    }

    /// The same while they use it: it neither shuts nor opens, and nothing goes
    /// under its line, but for what they write in and what is new.
    private mutating func hold(_ now: UInt64, _ told: Told, _ rows: [Line], _ before: Drawer) -> Drawer {
        var drawer = before
        if told.wrote > drawer.wrote {
            drawer.wrote = told.wrote
            // Long ago it is no news: a computer that did not tell it before
            // does so once it has a new version, or answers again.
            if !drawer.open, Self.since(told.wrote, now) {
                hands[told.key] = nil
                (drawer.open, drawer.all) = (true, false)
            }
        }
        let older = Self.older(now, rows)
        drawer.older = drawer.older.intersection(older).union(older.filter { !drawer.known.contains($0) })
        drawer.known = Set(rows.map(\.key))
        return drawer
    }
}
