/// In which order the list stands, and which of its drawers are open: by when
/// the person last wrote, made anew only while nobody uses the app. It knows
/// no computer and draws nothing: `docs/cases/order.txt` says what it does,
/// and the window and Android do the same.
struct ListOrder: Sendable {
    /// Untouched for so long, the order is made anew.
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
        /// When the person last wrote in it and last looked at it, by this
        /// phone's clock: 0 where that is not known.
        var wrote: UInt64 = 0
        var looked: UInt64 = 0
        var rows = [Line]()
        /// It has Terminals open and no agent.
        var shells = false

        /// When it was last written in, as far as that is known.
        var time: UInt64 { wrote == 0 ? looked : shells ? max(wrote, looked) : wrote }
    }

    /// A piece of work or an agent in it.
    struct Line: Equatable, Sendable {
        let key: String
        var wrote: UInt64 = 0
        var looked: UInt64 = 0
        /// It works, asks, failed, or has an answer nobody read.
        var alive = false
        var front = false
        var pinned = false

        var time: UInt64 { wrote > 0 ? wrote : looked }
        fileprivate var stays: Bool { alive || front || pinned }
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

    fileprivate struct Drawer {
        var open: Bool
        var pinned: Bool
        var wrote: UInt64
        var rows: [String]
        /// When each row was last written in, as it was told last.
        var last: [String: UInt64]
        /// Those that are pinned, as it was told last.
        var pinnedRows: Set<String>
        var older: Set<String>
        /// Nothing goes under the line until the order is made again.
        var all = false
    }

    private var touched: UInt64?
    private var places = [String]()
    private var drawers = [String: Drawer]()
    private(set) var hands: [String: Hand]

    /// `hands`: what a hand did to its drawers before, kept on the phone.
    init(hands: [String: Hand] = [:]) { self.hands = hands }

    fileprivate static func since(_ time: UInt64, _ now: UInt64) -> Bool {
        time > 0 && (now > time ? now - time : 0) < fresh
    }

    /// The person uses the app: from now on the order holds.
    mutating func touch(_ now: UInt64) { touched = now }

    /// As if nobody had touched it: the next one is made anew.
    mutating func release() { touched = nil }

    /// Whether the order is free to be made anew.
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
        let by = Dictionary(told.map { ($0.key, $0) }, uniquingKeysWith: { first, _ in first })
        drawers = drawers.filter { by[$0.key] != nil }
        if free(now) { make(now, told) } else { hold(now, told, by) }
        return places.compactMap { key in
            guard let drawer = drawers[key] else { return nil }
            let (rows, older) = drawer.shown
            return Shown(key: key, open: drawer.open, rows: rows, older: older)
        }
    }

    /// Makes it anew: every place, every drawer, every line of older rows.
    private mutating func make(_ now: UInt64, _ told: [Told]) {
        // Where two were written in at once the one their computer lists
        // first stands first.
        let rest = told.filter { !$0.pinned }.enumerated()
            .sorted { ($1.element.time, $0.offset) < ($0.element.time, $1.offset) }
        places = told.filter(\.pinned).map(\.key) + rest.map(\.element.key)
        for one in told { drawers[one.key] = begin(now, one) }
    }

    /// A drawer as it is when the order is made.
    private mutating func begin(_ now: UInt64, _ told: Told) -> Drawer {
        let open: Bool
        switch hands[told.key] {
        case .shut(let at)? where told.wrote <= at: open = false
        case .opened(let at)? where Self.since(at, now): open = true
        default:
            hands[told.key] = nil
            open = Self.since(told.time, now) || told.rows.contains { $0.alive || $0.front }
        }
        let rows = told.rows.enumerated().sorted { one, other in
            guard one.element.pinned == other.element.pinned else { return one.element.pinned }
            return (other.element.time, one.offset) < (one.element.time, other.offset)
        }.map(\.element)
        return Drawer(
            open: open, pinned: told.pinned, wrote: told.wrote, rows: rows.map(\.key),
            last: Dictionary(rows.map { ($0.key, $0.wrote) }, uniquingKeysWith: { first, _ in first }),
            pinnedRows: Set(rows.filter(\.pinned).map(\.key)),
            older: Set(rows.dropFirst().filter { !$0.stays && !Self.since($0.time, now) }.map(\.key)))
    }

    /// Keeps every place, but for what the person writes in and what was not
    /// there before.
    private mutating func hold(_ now: UInt64, _ told: [Told], _ by: [String: Told]) {
        var up = [String]()
        for one in told {
            guard var drawer = drawers[one.key] else { continue }
            if one.wrote > drawer.wrote {
                drawer.wrote = one.wrote
                if !drawer.open {
                    // Written in, a shut drawer is as good as new.
                    hands[one.key] = nil
                    (drawer.open, drawer.all) = (true, false)
                    up.append(one.key)
                }
            }
            drawer.hold(now, one)
            drawers[one.key] = drawer
        }
        // Pinned or unpinned it is placed as one that was not there.
        let moved = Set(told.filter { drawers[$0.key]?.pinned != $0.pinned }.map(\.key))
        places.removeAll { by[$0] == nil || moved.contains($0) }
        for one in told where moved.contains(one.key) {
            if drawers[one.key] != nil {
                drawers[one.key]?.pinned = one.pinned
            } else {
                drawers[one.key] = begin(now, one)
            }
            place(one, told, by)
        }
        for key in up where by[key]?.pinned == false {
            places.removeAll { $0 == key }
            places.insert(key, at: pins(by))
        }
    }

    private func pins(_ by: [String: Told]) -> Int { places.prefix { by[$0]?.pinned == true }.count }

    /// Before the first one that is older; a pinned one where its computer
    /// lists it among those.
    private mutating func place(_ one: Told, _ told: [Told], _ by: [String: Told]) {
        let pins = pins(by)
        let at: Int
        if one.pinned {
            let nth = Dictionary(told.enumerated().map { ($1.key, $0) }, uniquingKeysWith: { first, _ in first })
            at = places[..<pins].firstIndex { nth[$0, default: 0] > nth[one.key, default: 0] } ?? pins
        } else {
            at = places[pins...].firstIndex { by[$0].map { $0.time < one.time } == true } ?? places.count
        }
        places.insert(one.key, at: at)
    }
}

extension ListOrder.Drawer {
    /// Takes in its rows while the order holds.
    fileprivate mutating func hold(_ now: UInt64, _ told: ListOrder.Told) {
        let by = Dictionary(told.rows.map { ($0.key, $0) }, uniquingKeysWith: { first, _ in first })
        rows.removeAll { by[$0] == nil }
        for row in told.rows {
            let before = last.updateValue(row.wrote, forKey: row.key)
            let turned = row.pinned ? pinnedRows.insert(row.key).inserted : pinnedRows.remove(row.key) != nil
            if before != nil, turned {
                // Pinned or unpinned it is placed as one that was not there.
                older.remove(row.key)
                rows.removeAll { $0 == row.key }
                place(row, by)
            } else if before == nil {
                place(row, by)
                if !row.stays, !ListOrder.since(row.time, now), rows.first != row.key { older.insert(row.key) }
            } else if older.contains(row.key), let before, row.wrote > before {
                older.remove(row.key)
                rows.removeAll { $0 == row.key }
                rows.insert(row.key, at: pins(by))
            } else if row.stays {
                older.remove(row.key)
            }
        }
        last = last.filter { by[$0.key] != nil }
        pinnedRows = pinnedRows.filter { by[$0] != nil }
        older = older.filter { by[$0] != nil }
        // Without the row that stood over it the line has all there is.
        if let first = rows.first, older.count == rows.count { older.remove(first) }
    }

    private func pins(_ by: [String: ListOrder.Line]) -> Int { rows.prefix { by[$0]?.pinned == true }.count }

    private mutating func place(_ row: ListOrder.Line, _ by: [String: ListOrder.Line]) {
        let pins = pins(by)
        let among = row.pinned ? 0..<pins : pins..<rows.count
        let at = rows[among].firstIndex { by[$0].map { $0.time < row.time } == true } ?? among.upperBound
        rows.insert(row.key, at: at)
    }

    /// Its rows, those under the line at the end, and how many those are.
    fileprivate var shown: ([String], Int) {
        let under = all ? [] : rows.filter(older.contains)
        guard under.count >= ListOrder.fewest else { return (rows, 0) }
        return (rows.filter { !older.contains($0) } + under, under.count)
    }
}
