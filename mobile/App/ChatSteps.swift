import MoonshipBridge
import SwiftUI

/// What the steps of a turn did, in words, as the window counts them.
enum ChatWork {
    /// So many sub-agents begun one after the other are one line.
    static let several = 3

    /// "Read 3 files, ran 2 commands": each kind of step in the order it was first used,
    /// and a file that was read or edited more than once as one.
    static func summary(_ steps: [ChatItem]) -> String {
        let known: Set = ["read", "search", "edit", "run", "fetch", "agent", "thought"]
        var kinds = [(verb: String, count: Int)]()
        var seen = Set<[String]>()
        for step in steps {
            let told = step.kind == "thought" ? step.kind : step["verb"]?.string ?? ""
            let verb = known.contains(told) ? told : "other"
            let files = verb == "read" || verb == "edit" ? step.names : []
            let count = files.isEmpty ? 1 : files.count { seen.insert([verb, $0]).inserted }
            if let at = kinds.firstIndex(where: { $0.verb == verb }) {
                kinds[at].count += count
            } else {
                kinds.append((verb, count))
            }
        }
        let said = kinds.map { words($0.verb, $0.count) }.joined(separator: ", ")
        return said.prefix(1).uppercased() + said.dropFirst()
    }

    private static func words(_ verb: String, _ count: Int) -> String {
        let one = count == 1
        return switch verb {
        case "read": one ? String(localized: "read 1 file") : String(localized: "read \(count) files")
        case "search": one ? String(localized: "searched once") : String(localized: "searched \(count) times")
        case "edit": one ? String(localized: "edited 1 file") : String(localized: "edited \(count) files")
        case "run": one ? String(localized: "ran 1 command") : String(localized: "ran \(count) commands")
        case "fetch": one ? String(localized: "fetched 1 page") : String(localized: "fetched \(count) pages")
        case "agent": one ? String(localized: "ran 1 agent") : String(localized: "ran \(count) agents")
        case "thought": one ? String(localized: "thought once") : String(localized: "thought \(count) times")
        default: one ? String(localized: "1 other step") : String(localized: "\(count) other steps")
        }
    }

    /// How many of these failed at last: of each kind those after the last that went well.
    /// What was mended since is no failure any more.
    static func failed(_ steps: [ChatItem]) -> Int {
        var well = Set<String>()
        var count = 0
        for step in steps.reversed() where step.kind == "step" {
            let verb = step["verb"]?.string ?? ""
            if step.bad {
                if !well.contains(verb) { count += 1 }
            } else if step.well {
                well.insert(verb)
            }
        }
        return count
    }

    static func failed(count: Int) -> String { String(localized: "\(count) failed") }

    /// How many files a search names, or how much it found.
    static func found(_ out: String) -> String {
        let lines = out.split(whereSeparator: \.isNewline).filter { !$0.allSatisfy(\.isWhitespace) }
        let files = Set(lines.compactMap { line in line.firstIndex(of: ":").map { line[..<$0] } })
        if !files.isEmpty { return RepositoryWords.files(files.count) }
        return lines.count == 1 ? String(localized: "1 found") : String(localized: "\(lines.count) found")
    }

    /// "2 working, 1 failed": how several sub-agents stand; nothing where all went well.
    static func stand(_ agents: [ChatItem]) -> String {
        func count(_ state: String) -> Int { agents.count { $0.state == state } }
        let (works, failed, stopped) = (count("doing"), count("failed"), count("stopped"))
        return [
            works > 0 ? String(localized: "\(works) working") : nil,
            failed > 0 ? Self.failed(count: failed) : nil,
            stopped > 0 ? String(localized: "\(stopped) stopped") : nil,
        ].compactMap(\.self).joined(separator: ", ")
    }

    /// The lines of an output that stand in the chat, its last or its first, no more of them
    /// than fill `rows` of about `letters` each, and how many of it are out of sight.
    static func part(_ all: [[Printed.Run]], end: Bool, rows: Int = 12, letters: Int) -> (lines: [[Printed.Run]], left: Int) {
        guard all.contains(where: { !$0.isEmpty }) else { return ([], 0) }
        var lines = [[Printed.Run]]()
        var room = rows
        for line in end ? Array(all.suffix(rows).reversed()) : Array(all.prefix(rows)) {
            let needs = max(1, (line.columns + letters - 1) / letters)
            if needs > room {
                // One line alone may be as long as a file.
                if lines.isEmpty {
                    let (most, more) = (rows * letters - 1, [Printed.Run("…", .init())])
                    lines.append(end ? more + line.cut(to: most, end: true) : line.cut(to: most, end: false) + more)
                }
                break
            }
            room -= needs
            lines.append(line)
        }
        return (end ? lines.reversed() : lines, all.count - lines.count)
    }
}

extension ChatItem {
    /// The files a step read or edited, each by its way there.
    var names: [String] {
        (self["what"]?.string ?? "").split(whereSeparator: \.isNewline)
            .flatMap { $0.components(separatedBy: ", ") }
            .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    /// With what a command ended, where that says that it did not go well.
    var exit: Int? { self["exit"]?.number.flatMap { $0 == 0 ? nil : Int(exactly: $0) ?? -1 } }

    /// A step that failed, and one that went well: what goes on, was stopped or was not
    /// allowed is neither.
    var bad: Bool { kind == "step" && (state == "failed" || exit != nil) }
    var well: Bool { kind == "step" && state == "done" && exit == nil }

    /// What stands under a sub-agent's line without it being opened, where its own steps are
    /// not told: what it does now, and once it is over how what it came back with begins.
    var tells: ChatItem? {
        guard kind == "step", self["verb"]?.string == "agent",
            let words = (state == "doing" ? self["does"]?["text"] : self["came"])?.string,
            !words.allSatisfy(\.isWhitespace)
        else { return nil }
        return ChatItem(
            .object([
                "id": .string(id + "-says"), "kind": .string("says"), "at": .number(at), "in": .string(id),
                "text": .string(words), "open": .bool(state == "doing"),
            ]))
    }
}

/// Three sub-agents or more that were begun one after the other: how many, how they stand and
/// for how long. A press opens it to them.
struct ChatAgentsLine: View {
    let agents: [ChatItem]
    let open: Bool
    let feed: ChatFeed
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    private var works: Bool { agents.contains { $0.state == "doing" } }
    private var failed: Bool { agents.contains { $0.state == "failed" } }

    var body: some View {
        let large = size.isAccessibilitySize
        HStack(spacing: ChatType.gap) {
            Group {
                if works {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: "sparkle").chatFont(size: 14).foregroundStyle(failed ? Ink.failed : Ink.secondary)
                }
            }
            .frame(width: mark).accessibilityHidden(true)
            let layout =
                large
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: ChatType.gap))
            layout {
                HStack(spacing: ChatType.gap) {
                    Text("\(agents.count) sub-agents").chatFont(size: ChatType.line, weight: works ? .semibold : .medium)
                        .fixedSize(horizontal: !large, vertical: false)
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
                        .rotationEffect(.degrees(open ? 90 : 0)).foregroundStyle(Ink.secondary).accessibilityHidden(true)
                }
                let stand = ChatWork.stand(agents)
                if !stand.isEmpty {
                    Text(verbatim: stand).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                        .lineLimit(large ? 2 : 1)
                }
                if !large { Spacer(minLength: 6) }
                time.foregroundStyle(Ink.secondary).fixedSize()
            }
            if large { Spacer(minLength: 0) }
        }
        .chatFont(size: ChatType.small, digits: true)
        .frame(minHeight: ChatType.row).contentShape(.rect)
    }

    /// From when the first of them began until now, or until the last of them was over.
    @ViewBuilder private var time: some View {
        if works {
            if let since = agents.compactMap(feed.since).min() { ChatClock(since: since, feed: feed) }
        } else if let took = Self.took(agents).flatMap(ChatTime.duration) {
            Text(verbatim: took)
        }
    }

    static func took(_ agents: [ChatItem]) -> Int? {
        let ran = agents.compactMap { agent in
            agent["began"]?.number.flatMap { began in agent["ms"]?.number.map { (began, began + $0) } }
        }
        guard let first = ran.map(\.0).min(), let last = ran.map(\.1).max() else { return nil }
        return Int(min(max(0, last - first), 1e12))
    }
}

/// What a step ran and what it printed, in its place in the chat: of a command the last lines, of
/// a search or a list the first. A press on how much more there is opens all of it on a page.
struct ChatPrinted: View {
    let item: ChatItem
    let feed: ChatFeed
    @Environment(\.chatWidth) private var width
    @Environment(\.chatLights) private var lights
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @ScaledMetric(relativeTo: .body) private var letter = ChatType.output * 0.6

    private static let inset: CGFloat = 12
    private var ran: String { item["verb"]?.string == "run" ? item.copied : "" }

    /// Whether there is anything of it to show.
    static func shows(_ item: ChatItem) -> Bool {
        item["verb"]?.string == "run" && !item.copied.isEmpty
            || item["out"]?.string?.contains { !$0.isNewline } == true
    }

    var body: some View {
        let ran = ran
        let command = item["verb"]?.string == "run"
        let room = min(width > 0 ? width - 2 * Measure.edge : 340, ChatType.measure) - 2 * Self.inset
        let out = item["out"]?.string ?? ""
        let (lines, left) = ChatWork.part(PrintedLines.of(out), end: command, letters: max(20, Int(room / max(1, letter))))
        let more = Self.more(left, cut: item["cut"]?.int ?? 0, out: out, shown: lines, end: command)
        VStack(alignment: .leading, spacing: 9) {
            if !ran.isEmpty {
                HStack(alignment: .top, spacing: 0) {
                    Text(AttributedString(ran).lit(lights)).chatFont(size: ChatType.small, design: .monospaced).lineLimit(12)
                        .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                    ChatCopyButton(name: "Copy Command", words: ran)
                        .padding(.vertical, -14).padding(.trailing, -14)
                        .accessibilityIdentifier("chat-copy-command")
                }
                if !lines.isEmpty || more != nil { Rectangle().fill(Ink.rule).frame(height: 1) }
            }
            if command { whole(more) }
            if !lines.isEmpty {
                Text(PrintedLook(theme, contrast: contrast, quiet: !ran.isEmpty).words(lines))
                    .chatFont(size: ChatType.output, design: .monospaced)
                    .foregroundStyle(ran.isEmpty ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                    .accessibilityIdentifier("chat-printed-" + item.id)
            }
            if !command { whole(more) }
        }
        .padding(Self.inset).background(Plane.raised, in: .rect(cornerRadius: 12))
    }

    /// How much of it is out of sight: in lines, or where its computer left out some of it, in bytes.
    static func more(_ left: Int, cut: Int, out: String, shown: [[Printed.Run]], end: Bool) -> String? {
        if cut > 0 {
            let here = shown.reduce(0) { $0 + $1.words.utf8.count + 1 }
            let bytes = Int64(cut + max(0, Printed.words(out).utf8.count - here)).formatted(.byteCount(style: .file))
            return end ? String(localized: "\(bytes) earlier") : String(localized: "\(bytes) more")
        }
        guard left > 0 else { return nil }
        guard end else { return ChatAsk.moreLines(left) }
        return left == 1 ? String(localized: "1 earlier line") : String(localized: "\(left) earlier lines")
    }

    @ViewBuilder private func whole(_ more: String?) -> some View {
        if let more {
            Button {
                feed.sheet = .output(item.id)
            } label: {
                HStack(spacing: 5) {
                    Text(verbatim: more).chatFont(size: 13, digits: true)
                    Image(systemName: "chevron.forward").chatFont(size: 10, weight: .semibold)
                }
                .foregroundStyle(Ink.secondary)
                .frame(minWidth: Measure.target, minHeight: Measure.target, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -13)
            .accessibilityIdentifier("chat-whole-output-" + item.id)
        }
    }
}

/// All that one step of the chat printed, over the chat.
struct ChatOutputSheet: View {
    let feed: ChatFeed
    let step: String
    /// As it was when it was pressed: its page stays while the conversation comes anew.
    @State private var held: ChatItem?
    @Environment(\.theme) private var theme

    private var told: ChatItem? { feed.item(step) }

    var body: some View {
        NavigationStack {
            Group {
                if let item = told ?? held {
                    ChatRanOutput(feed: feed, opened: ChatRan.Run(step: item)).closesSheet()
                } else {
                    Color.clear.closesSheet()
                }
            }
            .containerBackground(theme.raisedSheet, for: .navigation)
        }
        .sheetGround(theme.raisedSheet)
        .onChange(of: told, initial: true) { if let told { held = told } }
        // It was gone back over, or another conversation begun.
        .onChange(of: told == nil && feed.ready, initial: true) {
            if $1, feed.sheet == .output(step) { feed.sheet = nil }
        }
    }
}

extension ChatRan.Run {
    /// Any step of the chat, as the page of what it printed says it.
    init(step: ChatItem) {
        let doing = step.state == "doing"
        let how =
            if let exit = step.exit {
                String(localized: "exit \(String(exit))")
            } else {
                switch step.state {
                case "doing": String(localized: "running")
                case "failed": String(localized: "failed")
                case "stopped": String(localized: "stopped")
                case "refused": String(localized: "not allowed")
                default: ""
                }
            }
        let took = doing ? nil : step["ms"]?.int.flatMap(ChatTime.duration)
        let line = step["short"]?.string ?? step["what"]?.string ?? ""
        self.init(
            id: step.id, step: step.id,
            what: step.about ?? (line.isEmpty ? ChatWords.local(step["title"]?.string ?? "") : line),
            typed: step.copied, place: nil, sign: doing ? .running : step.bad ? .failed : .unknown,
            ended: [how, took ?? ""].filter { !$0.isEmpty }.joined(separator: " · "),
            began: doing ? step["began"]?.number : nil, more: "")
    }
}
