import MoonshipBridge
import SwiftUI

/// A page that an agent drew, as this device has it: the document its computer made of it, or why that is
/// not here, how high it is where it stood, and how it looked last.
@MainActor @Observable
final class VisualPage: Identifiable, ChatGrows {
    enum Why: Equatable {
        /// Its file is there no more.
        case gone
        case large, unread
        /// It ended twice as it was drawn.
        case stopped
        case said(String)

        func words(bundle: Bundle = .main) -> String {
            switch self {
            case .gone: String(localized: "This page is not there any more.", bundle: bundle)
            case .large: String(localized: "This page is too large to show.", bundle: bundle)
            case .unread: String(localized: "This page cannot be read.", bundle: bundle)
            case .stopped: String(localized: "This page stopped.", bundle: bundle)
            case .said(let words): ChatVisible.text(words)
            }
        }
    }

    /// The document, whole, and what tells it from another one of its name.
    struct Drawn: Codable, Equatable, Sendable {
        let stamp, html: String
        /// Whether a script runs in it, and whether it loads nothing from anywhere.
        var runs = true, sealed = false
    }

    let file: String
    fileprivate(set) var drawn: Drawn? { didSet { if drawn != oldValue { turn += 1 } } }
    fileprivate(set) var why: Why? { didSet { if why != oldValue { turn += 1 } } }
    /// By how wide it stands and how large its letters are, for the document with this stamp.
    @ObservationIgnored private(set) var heights = VisualHeights()
    /// Counted up as the room it takes in an answer may change.
    private(set) var turn = 0
    /// How it looked last, as each it stood; and as which it was looked at.
    @ObservationIgnored private var pictures = [(look: VisualLook, width: CGFloat, picture: UIImage)]()
    @ObservationIgnored private var seen = [(look: VisualLook, width: CGFloat)]()

    init(_ file: String) { self.file = file }

    /// What its place shows is another thing by now, for a reason that is not its own.
    fileprivate func turns() { turn += 1 }

    /// It is known how much room it takes, or that it takes none.
    var settled: Bool { why != nil || drawn != nil && !heights.by.isEmpty }

    /// How high it stands at this width: as it did there last, or as at another until that is known.
    func height(_ width: CGFloat, _ look: VisualLook) -> CGFloat {
        _ = turn
        return heights.at(VisualHeights.key(width, look.zoom)) ?? PageHeight.unknown
    }

    /// How high it was at this very width, where it stood there.
    func knownHeight(_ width: CGFloat, _ look: VisualLook) -> CGFloat? {
        heights.stamp == drawn?.stamp ? heights.by[VisualHeights.key(width, look.zoom)].map { CGFloat($0) } : nil
    }

    func takes(_ height: CGFloat, at width: CGFloat, _ look: VisualLook, of stamp: String) {
        guard stamp == drawn?.stamp else { return }
        let key = VisualHeights.key(width, look.zoom)
        if heights.stamp != stamp { heights = VisualHeights(stamp: stamp) }
        guard heights.by[key] != height else { return }
        heights.by[key] = height
        turn += 1
        ChatDrawings.shared.changed()
    }

    /// What is known of its height from before.
    fileprivate func knows(_ heights: VisualHeights) { if self.heights.by.isEmpty { self.heights = heights } }

    func picture(_ look: VisualLook, _ width: CGFloat) -> UIImage? {
        // In other colours, or as wide as the device was before it was folded, it is better than none.
        (pictures.last { $0.look == look && $0.width == width } ?? pictures.last { $0.look.isDark == look.isDark })?.picture
    }

    /// It was seen just so, or there is no picture to be had of it.
    func hasLook(_ look: VisualLook, _ width: CGFloat) -> Bool { seen.contains { $0.look == look && $0.width == width } }

    func looks(_ picture: UIImage?, _ look: VisualLook, _ width: CGFloat) {
        seen = seen.filter { $0.look != look || $0.width != width }.suffix(1) + [(look, width)]
        guard let picture else { return }
        pictures.removeAll { $0.look == look && $0.width == width }
        pictures = pictures.suffix(1) + [(look, width, picture)]
    }

    /// Lets go of how it looked: what shows that holds it itself.
    func spare() { (pictures, seen) = ([], []) }

    /// How much its pictures take.
    var pixels: CGFloat {
        pictures.reduce(0) { $0 + $1.picture.size.width * $1.picture.size.height * pow($1.picture.scale, 2) }
    }
}

/// How high a page stood at each width.
struct VisualHeights: Codable, Equatable, Sendable {
    var stamp = ""
    var by = [String: Double]()

    static func key(_ width: CGFloat, _ zoom: CGFloat) -> String { "\(Int(width.rounded())) \(Int((zoom * 100).rounded()))" }

    /// At another width it is about as high: less of it moves then as it is drawn.
    func at(_ key: String) -> Double? {
        if let known = by[key] { return known }
        let width = { (key: String) in Double(key.split(separator: " ").first ?? "") ?? 0 }
        return by.min { abs(width($0.key) - width(key)) < abs(width($1.key) - width(key)) }?.value
    }
}

/// The pages that a conversation's answers show. Its program is asked for each as an answer that shows it
/// comes near to what is in sight, again where another one shows it and once its turn is over, as its agent
/// may have drawn it anew meanwhile; and what this device has already does not come twice. Each is kept
/// with the conversation (`KeptChats`), so that it stands there at once and while its computer is away.
@MainActor @Observable
final class VisualPages {
    /// How long after another a page that is not there yet is asked for again while its agent writes: its
    /// line may come before its file.
    static var later: [Duration] = [.milliseconds(1500), .seconds(4), .seconds(10)]
    /// The most of them that are held in memory, in bytes.
    private static let room = 48 << 20

    /// What of its conversation a page goes by.
    struct Terms: Equatable {
        /// Its agent may do everything unasked.
        var full = false
        /// The program of the chat is from before there were pages, or its computer is not reached.
        var older = false, away = false
    }

    /// How the place of a page looks.
    enum Stand: Equatable {
        case drawn(VisualPage.Drawn)
        /// It is drawn once the person says so.
        case asks
        case coming, away, older
        case why(VisualPage.Why)
    }

    private(set) var terms = Terms()
    /// The person had the pages of this conversation shown that a script runs in. Without `VisualDoor` one
    /// can tell any place what stands in its page: it runs by itself then only where its agent reaches
    /// those unasked too.
    private(set) var lets = false
    /// Shows one large.
    @ObservationIgnored var opens: (DrawnPage) -> Void = { _ in }

    @ObservationIgnored private var pages = [String: VisualPage]()
    @ObservationIgnored private var previews = [(code: String, page: VisualPage)]()
    /// The answers that a page was asked for by, each with whether its turn was over then.
    @ObservationIgnored private var asked = [String: [String: Bool]]()
    /// Those near to what is in sight, the nearest to its end first.
    @ObservationIgnored private var near = [(file: String, answer: String, over: Bool)]()
    /// Those that stand in sight elsewhere than in an answer of the list, and were not asked for yet.
    @ObservationIgnored private var shown = [String]()
    /// Those that are shown large now: they stay here, wherever the chat goes under them.
    @ObservationIgnored private var large = [String]()
    @ObservationIgnored private var tries = [String: Int]()
    @ObservationIgnored private var asking: Task<Void, Never>?
    /// Those that were read from what this device keeps, or that it does not have.
    @ObservationIgnored private var read = Set<String>()
    @ObservationIgnored private var heights = [String: VisualHeights]()
    /// What the conversation goes by, and the computer it is kept with.
    @ObservationIgnored private var chat: String?
    @ObservationIgnored private var home: UUID?
    private var kept: (chat: String, home: UUID)? { if let chat, let home { (chat, home) } else { nil } }
    @ObservationIgnored private var writes: Task<Void, Never>?
    @ObservationIgnored private let session: ChatSession
    /// Those of the conversation that these stand in a step of, as what a sub-agent said: what holds there
    /// holds here.
    @ObservationIgnored private weak var outer: VisualPages?
    /// Nothing is asked while neither the chat is in front nor one of them, large.
    @ObservationIgnored var inFront = false { didSet { if inFront, !oldValue { ask() } } }

    init(_ session: ChatSession, of outer: VisualPages? = nil) {
        (self.session, self.outer) = (session, outer)
        if let outer { terms = outer.terms }
        VisualDoor.shared.knows(self)
    }

    /// The page in this file, as it is known here.
    func page(_ file: String) -> VisualPage {
        if let page = pages[file] { return page }
        let page = VisualPage(file)
        pages[file] = page
        if let heights = heights[file] { page.knows(heights) }
        return page
    }

    /// A page that an answer has as code, to be looked at: made of that code here. Of those that were looked at
    /// some stay.
    func preview(_ code: String) -> VisualPage {
        if let at = previews.firstIndex(where: { $0.code == code }) { return previews[at].page }
        let page = VisualPage("code \(UUID().uuidString)")
        page.drawn = .init(stamp: page.file, html: VisualRules.sealed(code), runs: false, sealed: true)
        previews = previews.suffix(7) + [(code, page)]
        return page
    }

    /// How this one stands now.
    func stand(_ page: VisualPage) -> Stand {
        if let why = page.why { return .why(why) }
        if let drawn = page.drawn {
            guard drawn.runs, !lets, outer?.lets != true, !terms.full else { return .drawn(drawn) }
            switch VisualDoor.shared.way {
            case .stands: return .drawn(drawn)
            case .coming: return .coming
            case .none: return .asks
            }
        }
        if terms.older { return .older }
        return terms.away && (kept == nil || read.contains(page.file)) ? .away : .coming
    }

    func goes(by terms: Terms) {
        guard terms != self.terms else { return }
        self.terms = terms
        turns()
        // Its computer may be there again.
        ask()
    }

    /// Each of them may stand otherwise now.
    func turns() {
        for page in pages.values { page.turns() }
        changed()
    }

    private func changed() {
        ChatDrawings.shared.changed()
        VisualPool.shared.weigh()
    }

    /// The pages of the answers near to what is in sight, the nearest to the end first.
    var nearPages: [VisualPage] {
        var known = Set<String>()
        return near.filter { known.insert($0.file).inserted }.map { page($0.file) }
    }

    // MARK: What it is of

    /// The conversation goes by this name from here on. `home`: the computer it is kept with.
    func goes(on chat: String, home: UUID?) {
        (self.chat, self.home) = (chat, home)
        forget()
        lets = VisualScripts.lets.contains(chat)
    }

    /// How high its pages were, before the first of them is laid out.
    func readHeights() async {
        guard let kept else { return }
        let heights = await KeptChats.shared.heights(of: kept.chat, on: kept.home)
        guard self.kept?.chat == kept.chat else { return }
        self.heights = heights
        for (file, one) in heights { pages[file]?.knows(one) }
    }

    /// Its program began anew and numbers the answers otherwise: the files are what they were.
    func askAnew() {
        asked = [:]
        ask()
    }

    /// The files are those of another conversation.
    func forget() {
        asking?.cancel()
        (asking, asked, near, shown, tries, read, pages, heights) = (nil, [:], [], [], [:], [], [:], [:])
        if lets { lets = false }
    }

    /// The person has the pages of this conversation shown.
    func letThem() {
        lets = true
        if let chat { VisualScripts.lets.insert(chat) }
        turns()
        outer?.letThem()
    }

    // MARK: Asking for them

    /// These answers are near to what is in sight; `running`: the turn at work.
    func near(_ answers: [ChatItem], running: String?) {
        var near = [(file: String, answer: String, over: Bool)]()
        for item in answers.reversed() where item.isAnswer {
            let over = item.turn == nil || item.turn != running
            for page in ChatVisual.pages(item.text, open: item.open) { near.append((page.file, item.id, over)) }
        }
        self.near = near
        if !near.isEmpty { opensDoor() }
        ask()
    }

    /// It takes a moment to stand: it does by the time a page is here.
    private func opensDoor() { if VisualDoor.shared.way == .coming { Task { await VisualDoor.shared.open() } } }

    /// It is in sight, wherever it stands.
    func shows(_ page: VisualPage) {
        guard asked[page.file] == nil, !shown.contains(page.file), !near.contains(where: { $0.file == page.file }) else { return }
        shown.append(page.file)
        opensDoor()
        ask()
    }

    /// It is shown large from here on, or no more. The chat is not in front then, and may be anywhere.
    func shows(large file: String, _ on: Bool) {
        if on {
            large.append(file)
            opensDoor()
            ask()
        } else if let at = large.firstIndex(of: file) { large.remove(at: at) }
    }

    /// Those that are wanted now, first those that are looked at.
    private var wanted: [(file: String, answer: String, over: Bool)] {
        let looked = large + shown
        return looked.map { ($0, "", true) } + near
    }

    /// What the button on its card does.
    func goesOn(_ page: VisualPage) { if page.why == nil { letThem() } else { tryAgain(page) } }

    func tryAgain(_ page: VisualPage) {
        guard page.why != nil else { return }
        page.why = nil
        (tries[page.file], asked[page.file]) = (nil, nil)
        changed()
        ask()
    }

    private func ask() {
        guard asking == nil else { return }
        // What this device has stands there first.
        let wanted = wanted
        if let kept, let file = wanted.first(where: { !read.contains($0.file) })?.file {
            asking = Task {
                let page = await KeptChats.shared.page(file, of: kept.chat, on: kept.home)
                guard !Task.isCancelled else { return }
                read.insert(file)
                if let page {
                    take(page, for: self.page(file))
                } else if terms.away {
                    self.page(file).turns()
                    changed()
                }
                asking = nil
                ask()
            }
            return
        }
        guard inFront || !large.isEmpty, session.ready, session.hello?.visuals == true,
            let next = wanted.first(where: {
                asked[$0.file]?[$0.answer] != $0.over && [nil, .gone].contains(page($0.file).why)
            })
        else { return }
        let page = page(next.file)
        asked[next.file, default: [:]][next.answer] = next.over
        shown.removeAll { $0 == next.file }
        asking = Task {
            do {
                let told = try await whole(page)
                guard !Task.isCancelled else { return }
                asking = nil
                takes(told, for: page, writes: !next.over)
            } catch {
                guard !Task.isCancelled else { return }
                asking = nil
                if case ChatFailure.refused(let words) = error {
                    if page.drawn == nil { fails(page, .said(words)) }
                } else {
                    // The connection was lost: it is asked for again once the chat is told anew.
                    asked[next.file]?[next.answer] = nil
                    return
                }
            }
            ask()
        }
    }

    private enum Told {
        case same, drawn(VisualPage.Drawn)
        case not(String)
    }

    /// All of a page, or that it is as it was. A long one comes in parts; where one of them is of another
    /// stamp, the page was drawn anew meanwhile, and that is its beginning.
    private func whole(_ page: VisualPage) async throws -> Told {
        var line: [String: Any] = ["do": "visual", "file": page.file]
        if let have = page.drawn?.stamp { line["have"] = have }
        var (stamp, html) = ("", "")
        while true {
            let answer = try await session.request(line, again: false)
            try Task.checkCancellation()
            guard let told = answer["visual"] else { throw ChatFailure.malformed }
            if let why = told["why"]?.string { return .not(why) }
            if told["same"]?.bool == true { return .same }
            guard let part = told["html"]?.string, let now = told["stamp"]?.string else { throw ChatFailure.malformed }
            if now != stamp { (stamp, html) = (now, "") }
            html += part
            guard let next = told["next"]?.int else {
                return .drawn(
                    .init(
                        stamp: stamp, html: html, runs: told["runs"]?.bool ?? true, sealed: told["sealed"]?.bool ?? false))
            }
            line = ["do": "visual", "file": page.file, "stamp": stamp, "from": next]
        }
    }

    private func takes(_ told: Told, for page: VisualPage, writes: Bool) {
        switch told {
        case .same: break
        case .drawn(let drawn):
            tries[page.file] = nil
            take(drawn, for: page)
            keep(page)
        case .not("gone") where writes && tries[page.file, default: 0] < Self.later.count:
            let wait = Self.later[tries[page.file, default: 0]]
            tries[page.file, default: 0] += 1
            Task { [weak self, weak page] in
                try? await Task.sleep(for: wait)
                guard let self, let page, pages[page.file] === page else { return }
                asked[page.file] = nil
                ask()
            }
        // What is here of it stays, though its file went.
        case .not where page.drawn != nil: break
        case .not("large"): fails(page, .large)
        case .not("not-text"), .not("outside"): fails(page, .unread)
        case .not: fails(page, .gone)
        }
    }

    private func take(_ drawn: VisualPage.Drawn, for page: VisualPage) {
        if page.drawn?.stamp != drawn.stamp { page.spare() }
        page.drawn = drawn
        page.why = nil
        changed()
        sweep()
    }

    private func fails(_ page: VisualPage, _ why: VisualPage.Why) {
        page.why = why
        changed()
    }

    /// It ended as it was drawn, and once more after that.
    func stopped(_ page: VisualPage) { fails(page, .stopped) }

    /// Those that are not near go from memory once all are too much for it: they are read again.
    private func sweep() {
        var room = Self.room - pages.values.reduce(0) { $0 + ($1.drawn?.html.utf8.count ?? 0) }
        let files = Set(wanted.map(\.file))
        for (file, page) in pages where room < 0 && !files.contains(file) {
            room += page.drawn?.html.utf8.count ?? 0
            page.drawn = nil
            read.remove(file)
            asked[file] = nil
        }
    }

    // MARK: Keeping them

    private func keep(_ page: VisualPage) {
        guard let kept, let drawn = page.drawn else { return }
        let before = writes
        writes = Task.detached(priority: .utility) { [file = page.file] in
            await before?.value
            await KeptChats.shared.keep(drawn, of: file, in: kept.chat, on: kept.home)
        }
    }

    /// How high they are is written once nobody looks any more.
    func keepHeights() {
        guard let kept else { return }
        var all = heights
        for (file, page) in pages where !page.heights.by.isEmpty { all[file] = page.heights }
        guard all != heights else { return }
        heights = all
        let before = writes
        writes = Task.detached(priority: .utility) {
            await before?.value
            await KeptChats.shared.keep(all, in: kept.chat, on: kept.home)
        }
    }

    /// All that was to be written is.
    func settled() async { await writes?.value }
}

/// The conversations whose pages the person had shown, scripts and all: for as long as the app runs.
@MainActor enum VisualScripts {
    static var lets = Set<String>()
}
