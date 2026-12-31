import MoonshipBridge
import MoonshipLink
import SwiftUI

// The page that a chat's agent works with in its computer's browser, small over the chat (0.53). It is made of what
// the chat tells anyway: which page the agent's steps speak of, and the last picture it took of that. A simulator or
// an emulator that it works with stands there the same way, live (`ChatLittleDevice.swift`).

/// One command of Moonship's browser, as a step ran it: `moonship browser WHAT …`.
struct BrowserCommand: Equatable {
    let what: String
    /// Which page of the browser it speaks of, where that is told.
    var page: Int?
    /// The address it opens.
    var address: URL?
    /// The file that a picture of the page was written to, by its name.
    var picture: String?

    private static let pictures: Set = ["screenshot", "fullpage"]
    /// Nobody looks at a page by these.
    private static let apart: Set = ["close", "list", "status", "help", "profiles"]
    private static let tool = "moonship_browser_"

    /// The last one of a step; none where it did something else.
    init?(_ step: ChatItem) {
        guard step.kind == "step" else { return nil }
        let line = step["what"]?.string ?? ""
        // A tool of the agent's says its name alone.
        for said in [line, step["title"]?.string ?? ""] {
            guard let at = said.range(of: Self.tool) else { continue }
            let what = String(said[at.upperBound...].prefix { $0.isLetter || $0 == "_" })
            guard !what.isEmpty, !Self.apart.contains(what) else { continue }
            self.what = what
            return
        }
        guard step["verb"]?.string == "run", line.contains("browser") else { return nil }
        let said = Self.parts(line).reversed().lazy.map { $0.filter { !$0.hasPrefix("--") } }.first {
            $0.count > 2 && Self.name($0[0]) == "moonship" && $0[1] == "browser"
        }
        guard let said, !Self.apart.contains(said[2]) else { return nil }
        what = said[2]
        let rest = said.dropFirst(3)
        let number = what == "open" ? step["out"]?.string?.prefix { !$0.isNewline }.description : rest.first
        page = number.flatMap { Int($0.trimmingCharacters(in: .whitespaces)) }.flatMap { $0 > 0 ? $0 : nil }
        if what == "open" { address = rest.last.flatMap { (WebAddress($0) ?? WebAddress("http://" + $0))?.url } }
        if Self.pictures.contains(what), rest.count > 1 { picture = Self.name(rest[rest.startIndex + 1]) }
    }

    static func name(_ path: String) -> String { path.split(separator: "/").last.map(String.init) ?? "" }

    /// The commands of a line, each by its words: without what is set before it, and as a shell reads what stands
    /// between quotes.
    static func parts(_ line: String) -> [[String]] {
        var all = [[String]](), words = [String](), word = "", begun = false
        func ends() {
            if begun { words.append(word) }
            (word, begun) = ("", false)
        }
        func next() {
            ends()
            if let from = words.firstIndex(where: { !isSet($0) }) { all.append(Array(words[from...])) }
            words = []
        }
        let letters = Array(line)
        var at = 0
        while at < letters.count {
            let one = letters[at]
            switch one {
            case "\\" where at + 1 < letters.count:
                at += 1
                if letters[at] != "\n" {
                    word.append(letters[at])
                    begun = true
                }
            case "'", "\"":
                let end = letters[(at + 1)...].firstIndex(of: one) ?? letters.count
                word += String(letters[(at + 1)..<end])
                begun = true
                at = end
            case ";", "&", "|", "(", ")", "`", "\n": next()
            case _ where one.isWhitespace: ends()
            default:
                word.append(one)
                begun = true
            }
            at += 1
        }
        next()
        return all
    }

    /// What is set for a command, or takes what one prints.
    private static func isSet(_ word: String) -> Bool {
        if word == "$" { return true }
        guard let at = word.firstIndex(of: "="), let first = word.first, first.isLetter || first == "_" else { return false }
        return word[..<at].allSatisfy { $0.isLetter || $0.isNumber || $0 == "_" }
    }
}

/// What stands small over a chat: the page of the turn under way, its address where that is known, and the picture of
/// it that its agent took last.
struct LittlePage: Equatable {
    let turn: String
    var address: URL?
    var picture: ChatPicture?

    /// A heavier one is not asked for only to be seen small.
    private static let heavy = 3 << 20

    /// The place it is of, as "localhost:5173".
    var host: String? {
        guard let address, let host = address.host() else { return nil }
        let place = host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
        return address.port.map { "\(place):\($0)" } ?? place
    }

    /// Of a conversation: none unless the turn under way worked in the browser.
    init?(_ items: [ChatItem]) {
        guard let from = items.lastIndex(where: { $0.kind == "turn" }), items[from]["end"] == nil else { return nil }
        turn = items[from].id
        var last: BrowserCommand?
        var written = Set<String>()
        for item in items[from...] where item.kind == "step" && item.turn == turn {
            let command = BrowserCommand(item)
            if let command {
                // What was seen of another page is no picture of this one.
                if let page = command.page, let before = last?.page, page != before { picture = nil }
                last = command
                if let file = command.picture { written.insert(file) }
            }
            // The agent looks at what was written there as a step of its own.
            let looks =
                item["verb"]?.string == "read"
                && written.contains(BrowserCommand.name(String(item["what"]?.string?.prefix { !$0.isNewline } ?? "")))
            if command != nil || looks, let seen = ChatPicture.of(item).last, seen.bytes <= Self.heavy { picture = seen }
        }
        guard let last else { return nil }
        address = last.address
        guard address == nil else { return }
        // The page may have been opened in a turn before this one.
        let opened = items.reversed().lazy.compactMap(BrowserCommand.init).filter { $0.address != nil }
        address = (last.page.map { page in opened.first { $0.page == page } } ?? opened.first)?.address
    }
}

/// What stands small over a chat: what its agent worked with last.
enum LittleSight: Equatable {
    case page(LittlePage)
    case device(LittleDevice)

    var turn: String {
        switch self {
        case .page(let page): page.turn
        case .device(let device): device.turn
        }
    }

    /// How large it stands there; none of a device until its screen is to be seen.
    @MainActor func size(in feed: ChatFeed) -> CGSize? {
        switch self {
        case .page: Little.page
        case .device: feed.littleScreen.map { Little.size(of: $0.size) }
        }
    }
}

extension ChatFeed {
    /// Of the conversation as it is now, read anew only as that changes.
    var little: LittleSight? {
        if let device = LittleDevice(items) { return .device(device) }
        // Most conversations never open the browser, and a turn that is over has no page.
        guard let turn = items.last(where: { $0.kind == "turn" }), turn["end"] == nil else { return nil }
        return LittlePage(items).map(LittleSight.page)
    }
}

/// The corner of a chat it stands in.
enum LittleCorner: String, CaseIterable, Codable {
    // Clockwise.
    case upperLeft, upperRight, lowerRight, lowerLeft

    var isLow: Bool { self == .lowerRight || self == .lowerLeft }
    var isRight: Bool { self == .upperRight || self == .lowerRight }

    /// The next one, clockwise.
    var next: Self { Self.allCases[(Self.allCases.firstIndex(of: self)! + 1) % Self.allCases.count] }

    /// The one nearest to a middle that is so far across and down a chat, each as a part of it.
    static func near(_ across: CGFloat, _ down: CGFloat) -> Self {
        down > 0.5 ? across > 0.5 ? .lowerRight : .lowerLeft : across > 0.5 ? .upperRight : .upperLeft
    }
}

enum Little {
    static let page = CGSize(width: 144, height: 90)
    static let apart: CGFloat = 12
    /// So much of a chat is left at the least, with the room that it takes.
    static let least: CGFloat = 280

    /// The screen of a device, whichever way that is turned: it is known by its shape.
    static func size(of screen: CGSize) -> CGSize {
        let by = 156 / max(1, screen.width, screen.height)
        return CGSize(width: max(56, (screen.width * by).rounded()), height: max(56, (screen.height * by).rounded()))
    }

    /// What one takes from the chat in a lower corner, so that it covers nothing there.
    static func room(_ size: CGSize) -> CGFloat { size.height + apart }

    /// How far down it stands in a chat that is so high. In an upper corner it lies over what was said long since;
    /// where the conversation ends beside it, with `free` of it empty under the last row, it goes into that room.
    static func top(_ corner: LittleCorner, _ size: CGSize = page, high: CGFloat, free: CGFloat) -> CGFloat {
        if corner.isLow { return high - size.height - apart }
        return high - free < size.height + 2 * apart && free >= size.height + 2 * apart
            ? high - size.height - apart : apart
    }
}

/// It, small in its corner. A finger takes it to any other, a press opens it, and X has it gone until the agent begins
/// with one in another turn.
struct LittleOver: View {
    let sight: LittleSight
    let host: Computer
    let terminal: TerminalID
    let feed: ChatFeed
    /// The chat is what is looked at.
    let inFront: Bool
    /// How much of the chat is empty under its last row.
    let free: CGFloat
    /// The corner it stands in; and it was taken to another one.
    let corner: LittleCorner
    let moves: (LittleCorner) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.accessibilityReduceMotion) private var still
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    @State private var drag = CGSize.zero
    @State private var isHeld = false

    var body: some View {
        GeometryReader { place in
            let known = sight.size(in: feed), size = known ?? Little.page
            let width = min(place.size.width, measure), left = (place.size.width - width) / 2
            let x = corner.isRight ? left + width - size.width - Little.apart : left + Little.apart
            let y = Little.top(corner, size, high: place.size.height, free: free)
            card(size)
                .overlay(alignment: .topTrailing) { close }
                // A device has its picture before it is seen.
                .opacity(known == nil ? 0 : 1).allowsHitTesting(known != nil).accessibilityHidden(known == nil)
                .animation(still ? nil : .easeOut(duration: 0.2), value: known == nil)
                .offset(x: x + drag.width, y: y + drag.height)
                // It glides from corner to corner alone; with the chat under it, it goes along at once.
                .animation(still || isHeld ? nil : .snappy(duration: 0.3), value: corner)
                .gesture(
                    DragGesture(minimumDistance: 8, coordinateSpace: .global)
                        .onChanged {
                            isHeld = true
                            drag = $0.translation
                        }
                        .onEnded { _ in
                            let across = (x + drag.width + size.width / 2 - left) / max(1, width)
                            let down = (y + drag.height + size.height / 2) / max(1, place.size.height)
                            isHeld = false
                            withAnimation(still ? nil : .snappy(duration: 0.3)) {
                                drag = .zero
                                moves(.near(across, down))
                            }
                        }
                )
        }
    }

    private func card(_ size: CGSize) -> some View {
        let shape = RoundedRectangle(cornerRadius: 12)
        return Button(action: open) {
            Group {
                switch sight {
                case .page(let page): LittlePicture(page: page, feed: feed)
                case .device(let device):
                    LittleScreen(device: device, host: host, terminal: terminal, feed: feed, inFront: inFront)
                }
            }
            .frame(width: size.width, height: size.height)
            .background(Plane.field, in: shape).clipShape(shape)
            .overlay { shape.strokeBorder(Plane.line) }
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .shadow(color: .black.opacity(0.2), radius: 6, y: 2)
        .accessibilityLabel(name)
        .accessibilityHint("Open")
        .accessibilityAction(named: Text("Move to Another Corner")) { moves(corner.next) }
        .accessibilityIdentifier(isDevice ? "little-device" : "little-page")
    }

    private var isDevice: Bool { if case .device = sight { true } else { false } }

    private var name: Text {
        switch sight {
        case .page(let page): page.host.map { Text("The agent’s browser, \($0)") } ?? Text("The agent’s browser")
        case .device: Text("The agent’s device, \(feed.littleScreen?.name ?? "")")
        }
    }

    private var close: some View {
        Button {
            feed.littleGone = sight.turn
        } label: {
            Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).foregroundStyle(.primary)
                .frame(width: 22, height: 22).background(Plane.field, in: .circle)
                .overlay { Circle().strokeBorder(Plane.line) }
                .frame(width: 44, height: 44).contentShape(.circle)
        }
        .buttonStyle(.plain).offset(x: 11, y: -11)
        .accessibilityLabel(Text("Close")).accessibilityIdentifier("little-close")
    }

    /// The browser of its computer, on this phone, at the same address; or the device, to be used.
    private func open() {
        switch sight {
        case .page(let page):
            if let address = page.address { host.browser.open(address) }
            fleet.panel = .browser(host.id)
        case .device(let device): fleet.panel = .devices(host.id, feed.littleScreen?.id ?? device.name)
        }
    }
}

/// What is in it: its picture as soon as that is here, and until then the place it is of.
private struct LittlePicture: View {
    let page: LittlePage
    let feed: ChatFeed

    var body: some View {
        let shelf = feed.shelf
        ZStack(alignment: .top) {
            if let picture = page.picture, let seen = shelf.tiles[picture.id] {
                // A page is read from its top.
                Image(uiImage: seen).resizable().interpolation(.high).aspectRatio(contentMode: .fill)
                    .frame(width: Little.page.width, height: Little.page.height, alignment: .top)
            } else {
                VStack(spacing: 6) {
                    Image(systemName: "globe").font(.system(size: 20))
                    // Its room is as large as it is, however large the letters are.
                    (page.host.map { Text(verbatim: $0) } ?? Text("Browser")).font(.system(size: 12))
                        .multilineTextAlignment(.center).lineLimit(2).truncationMode(.middle)
                }
                .foregroundStyle(Ink.secondary).padding(.horizontal, 12)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .accessibilityHidden(true)
        .task(id: [page.picture?.id ?? "", String(shelf.age)]) {
            guard let picture = page.picture else { return }
            shelf.want(picture)
            try? await Task.sleep(for: .seconds(86_400))
            shelf.leave(picture)
        }
    }
}
