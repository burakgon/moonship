import MoonshipBridge
import SwiftUI

/// What stands in an answer and may take another height as it is drawn.
@MainActor protocol ChatGrows: AnyObject {
    /// Counted up as the room it takes in an answer may change.
    var turn: Int { get }
    /// It is known what comes of it.
    var settled: Bool { get }
}

/// A diagram or a formula of an answer, wherever it stands in this app's
/// chats (ADR-0054): what is drawn of it, or why nothing is. Until either is
/// known, its text stands as it was written.
@MainActor @Observable
final class ChatDrawing: Identifiable, ChatGrows {
    /// A diagram, a formula on lines of its own, or one in a line.
    enum What: String, Sendable { case diagram, block, line }

    /// Why one is not drawn.
    enum Why: Error, Equatable {
        /// It could not be read, at this line and for this, where that is known.
        case line(Int?, said: String = "")
        /// It took longer than one may: another time it may not.
        case slow
        case kind, large, formula
        /// What draws them failed.
        case failed

        init(_ said: [String: Any]) {
            switch said["no"] as? String {
            case "line":
                let wrong = (said["said"] as? String ?? "").unicodeScalars
                    .filter { $0.properties.generalCategory != .control }.prefix(Self.told)
                self = .line(
                    (said["line"] as? Int).flatMap { $0 > 0 ? $0 : nil }, said: String(String.UnicodeScalarView(wrong)))
            case "slow": self = .slow
            case "kind": self = .kind
            case "large": self = .large
            case "formula": self = .formula
            default: self = .failed
            }
        }

        /// So much of what is wrong there is told at most.
        private static let told = 200

        func words(bundle: Bundle = .main) -> String {
            switch self {
            case .line(let line, let said) where !said.isEmpty:
                // What is wrong there is told as what draws it says it.
                (line.map { String(localized: "Not drawn: line \($0) could not be read", bundle: bundle) }
                    ?? String(localized: "Not drawn: this diagram could not be read", bundle: bundle))
                    + ": " + said.trimmingCharacters(in: ["."]) + (said.last.map("…!?".contains) == true ? "" : ".")
            case .line(let line?, _): String(localized: "Not drawn: line \(line) could not be read.", bundle: bundle)
            case .line(nil, _): String(localized: "Not drawn: this diagram could not be read.", bundle: bundle)
            case .kind: String(localized: "Not drawn: Moonship cannot draw this kind yet.", bundle: bundle)
            case .large: String(localized: "Not drawn: it is too large.", bundle: bundle)
            case .slow: String(localized: "Not drawn: it took too long.", bundle: bundle)
            case .formula: String(localized: "Not drawn: this formula could not be read.", bundle: bundle)
            case .failed: String(localized: "Not drawn.", bundle: bundle)
            }
        }
    }

    /// The colours one is drawn in, those of the words around it.
    struct Colors: Equatable, Sendable {
        let dark: Bool
        /// What it lies on: a card of the chat.
        let paper: UInt32
        let ink: UInt32
        let accent: UInt32

        init(_ theme: Theme, contrast: ColorSchemeContrast) {
            dark = theme.isDark
            paper = theme.planeRGB(.raised, contrast: contrast)
            ink = theme.foreground
            // `Ink.working`, as a number.
            accent = theme.isDark ? 0x4f7dff : 0x2f62f0
        }
    }

    let what: What
    let text: String
    fileprivate(set) var drawn: Drawing? { didSet { if drawn?.size != oldValue?.size { turn += 1 } } }
    fileprivate(set) var why: Why? { didSet { turn += 1 } }
    /// Its text stands in place of its picture.
    var asText = false {
        didSet {
            turn += 1
            ChatDrawings.shared.changed()
        }
    }
    /// Counted up as the room it takes in an answer may change.
    @ObservationIgnored private(set) var turn = 0
    /// It is known what comes of it.
    var settled: Bool { drawn != nil || why != nil }
    /// The colours it was drawn in, and those it was asked for in.
    @ObservationIgnored fileprivate(set) var colors: Colors?
    @ObservationIgnored fileprivate var asked: Colors?
    /// When it was last to be seen.
    @ObservationIgnored fileprivate var used: CFTimeInterval = 0
    @ObservationIgnored private var pictures: [(by: CGFloat, scale: CGFloat, picture: UIImage)] = [] {
        didSet { ChatDrawings.shared.painted += pixels - Self.pixels(oldValue) }
    }
    /// How many pixels its pictures have.
    fileprivate var pixels: CGFloat { Self.pixels(pictures) }
    private static func pixels(_ pictures: [(by: CGFloat, scale: CGFloat, picture: UIImage)]) -> CGFloat {
        pictures.reduce(0) { $0 + $1.picture.size.width * $1.picture.size.height * pow($1.picture.scale, 2) }
    }

    fileprivate init(_ what: What, _ text: String, why: Why?) {
        self.what = what
        self.text = text
        self.why = why
    }

    fileprivate func take(_ made: Result<Drawing, Why>, in colors: Colors) {
        // Whatever came of it, in these colours it did.
        self.colors = colors
        if asked == colors { asked = nil }
        switch made {
        case .success(let drawing):
            pictures = []
            drawn = drawing
            if why != nil { why = nil }
        // What was drawn stays.
        case .failure(let reason) where (drawn?.weight ?? 0) == 0:
            drawn = nil
            why = reason
        case .failure: break
        }
    }

    /// It may be tried again.
    fileprivate func forget() {
        why = nil
        colors = nil
    }

    /// Lets go of what is in its picture, but not of the room that takes: it
    /// is drawn again once it is seen.
    fileprivate func rest() {
        colors = nil
        pictures = []
        drawn = drawn?.room
    }

    /// Lets go of its pictures: what shows one holds it itself.
    fileprivate func spare() { pictures = [] }

    /// A picture of a formula to stand among words, in their own colour. A
    /// very large one has fewer pixels a point.
    func picture(by: CGFloat, scale: CGFloat) -> UIImage? {
        guard let drawn else { return nil }
        if let made = pictures.first(where: { $0.by == by && $0.scale == scale }) { return made.picture }
        let size = CGSize(width: drawn.size.width * by, height: drawn.size.height * by)
        let picture = drawn.picture(by: by, scale: min(scale, Drawing.finest(size)))
            .withRenderingMode(drawn.plain ? .alwaysTemplate : .alwaysOriginal)
        // In the words of an answer and in a heading, a table or a quote.
        pictures = pictures.suffix(1) + [(by, scale, picture)]
        ChatDrawings.shared.spare()
        return picture
    }

    /// What a diagram is.
    var name: String {
        switch drawn?.kind {
        case "flowchart": String(localized: "Flowchart")
        case "sequence": String(localized: "Sequence diagram")
        case "class": String(localized: "Class diagram")
        case "state": String(localized: "State diagram")
        case "er": String(localized: "Entity diagram")
        case "gantt": String(localized: "Gantt chart")
        case "pie": String(localized: "Pie chart")
        case "gitGraph": String(localized: "Git graph")
        case "mindmap": String(localized: "Mindmap")
        case "timeline": String(localized: "Timeline")
        case "journey": String(localized: "User journey")
        case "quadrantChart": String(localized: "Quadrant chart")
        case "xychart": String(localized: "XY chart")
        case "requirement": String(localized: "Requirement diagram")
        case "c4": String(localized: "C4 diagram")
        case "sankey": String(localized: "Sankey diagram")
        case "block": String(localized: "Block diagram")
        case "packet": String(localized: "Packet diagram")
        case "kanban": String(localized: "Kanban board")
        case "architecture": String(localized: "Architecture diagram")
        case "radar": String(localized: "Radar chart")
        case "treemap": String(localized: "Treemap")
        default: String(localized: "Diagram")
        }
    }
}

/// Has the diagrams and the formulas of the chats drawn, by `draw/`, a
/// library in this app: away from the main thread, those asked for last
/// first, for they are seen soonest.
@MainActor final class ChatDrawings {
    static let shared = ChatDrawings()
    /// The longest text that is drawn, in bytes.
    private static func longest(_ what: ChatDrawing.What) -> Int { what == .diagram ? 64 << 10 : 8 << 10 }
    /// How long a diagram is waited for: the library gives itself less.
    private static let patience = Duration.seconds(3)
    /// How many pictures are kept, how much there is to paint in all of them,
    /// and of how many texts it is known what came of them.
    private static let most = (ones: 600, weight: 60_000, texts: 6000)
    /// The most pixels all pictures that are kept have together.
    static let pixels: CGFloat = 48_000_000
    /// How many formulas are drawn at once: they take no time.
    private static let together = 32

    private struct Key: Hashable {
        let what: ChatDrawing.What
        let text: String
    }
    private struct Ask {
        let one: ChatDrawing
        let colors: ChatDrawing.Colors
    }

    /// The lists they stand in: each is told as they change, before its views
    /// are laid out anew.
    let lists = NSHashTable<ChatListView>.weakObjects()
    private var kept: [Key: ChatDrawing] = [:]
    private var waiting: [Ask] = []
    /// Counted up as some are drawn, and which are under way.
    private var last = 0
    private var under: Int?
    private var noted: [any ChatGrows]?
    /// The pixels of all pictures that are kept.
    fileprivate(set) var painted: CGFloat = 0

    /// The diagram or the formula of a text. A new one is drawn in these
    /// colours.
    func one(_ what: ChatDrawing.What, _ text: String, in colors: ChatDrawing.Colors) -> ChatDrawing {
        let key = Key(what: what, text: text)
        let one = kept[key] ?? ChatDrawing(what, text, why: text.utf8.count > Self.longest(what) ? .large : nil)
        one.used = CACurrentMediaTime()
        if kept[key] == nil { kept[key] = one }
        if one.colors == nil { ask(for: one, in: colors) }
        note(one)
        return one
    }

    /// This stands in what is laid out now.
    func note(_ one: any ChatGrows) { noted?.append(one) }

    /// Has one drawn, where it is not in these colours yet. The picture it
    /// has stays until then.
    func ask(for one: ChatDrawing, in colors: ChatDrawing.Colors) {
        guard one.colors != colors, one.asked != colors, one.why == nil else { return }
        one.asked = colors
        waiting.append(Ask(one: one, colors: colors))
        next()
    }

    /// Has all drawn again that were not for no fault of theirs: a formula
    /// among words has no Try Again of its own.
    func tryAgain() {
        for one in kept.values where one.why == .failed {
            guard let colors = one.colors else { continue }
            one.forget()
            ask(for: one, in: colors)
        }
        changed()
    }

    /// The same for one that took too long: the others that did would hold up all that is still to be drawn.
    func tryAgain(_ one: ChatDrawing) {
        guard one.why == .slow, let colors = one.colors else { return }
        one.forget()
        ask(for: one, in: colors)
        changed()
    }

    func changed() { for list in lists.allObjects { list.redraw() } }

    /// Those that stand in what `then` lays out.
    func noting(_ then: () -> Void) -> [any ChatGrows] {
        noted = []
        defer { noted = nil }
        then()
        return noted ?? []
    }

    private func next() {
        guard under == nil else { return }
        // One asked for in other colours since is drawn in those alone.
        waiting.removeAll { $0.one.asked != $0.colors }
        guard let first = waiting.last else { return }
        let alone = first.one.what == .diagram
        let asks = alone ? [first] : waiting.suffix(Self.together).reversed().prefix { $0.one.what != .diagram }
        waiting.removeLast(asks.count)
        last += 1
        let mine = last
        under = mine
        let texts = asks.map { ($0.one.what, $0.one.text, $0.colors) }
        DispatchQueue.global(qos: .userInitiated).async {
            let made = texts.map { Drawing.drawn($0, $1, in: $2) }
            Task { @MainActor in self.done(mine, asks, made) }
        }
        guard alone else { return }
        // One that takes far longer than it may is given up, and the others
        // go on beside it.
        Task {
            try? await Task.sleep(for: Self.patience)
            self.done(mine, asks, [.failure(.slow)])
        }
    }

    private func done(_ mine: Int, _ asks: [Ask], _ made: [Result<Drawing, ChatDrawing.Why>]) {
        guard under == mine else { return }
        under = nil
        for (ask, made) in zip(asks, made) { ask.one.take(made, in: ask.colors) }
        sweep()
        next()
        changed()
    }

    /// Those not seen for longest let go of their pictures, once there are
    /// too many. One that is in sight has it drawn again at once.
    private func sweep() {
        let full = kept.values.filter { ($0.drawn?.weight ?? 0) > 0 }
        let weight = full.reduce(0) { $0 + ($1.drawn?.weight ?? 0) }
        if full.count > Self.most.ones || weight > Self.most.weight {
            let before = CACurrentMediaTime() - 20
            let old = full.sorted { $0.used < $1.used }.prefix(full.count / 3)
            for one in old where one.used < before { one.rest() }
        }
        guard kept.count > Self.most.texts else { return }
        for (key, _) in kept.sorted(by: { $0.value.used < $1.value.used }).prefix(kept.count / 3) { kept[key] = nil }
    }

    /// The pictures of those not seen for longest go, once all have too many
    /// pixels: half of them, so that this is seldom.
    fileprivate func spare() {
        guard painted > Self.pixels else { return }
        // Counted anew: some went with those that are kept no more.
        painted = kept.values.reduce(0) { $0 + $1.pixels }
        guard painted > Self.pixels else { return }
        for one in kept.values.sorted(by: { $0.used < $1.used }) {
            one.spare()
            if painted <= Self.pixels / 2 { break }
        }
    }
}

/// The diagram of a chat that is looked at large. What stands in the words of
/// a page that has none of these, as an issue's, is not drawn.
@MainActor @Observable
final class ChatDrawingLook {
    var at: ChatDrawing?
    /// What a person opened or shut of the answers.
    @ObservationIgnored var folds = [ChatFoldPlace: ChatFoldState]()
    /// Something of this row was folded or opened.
    @ObservationIgnored var folded: (_ row: String) -> Void = { _ in }
}
