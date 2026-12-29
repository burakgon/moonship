import MoonshipBridge
import SwiftUI

/// What the steps of a turn did, in words, as the window counts them.
enum ChatWork {
    /// So many sub-agents begun one after the other are one line.
    static let several = 3

    /// How many of these are wrong still: of each kind those after the last that went well. One
    /// that was put right since is no failure any more, and its program may say so itself.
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

    /// What a sub-agent was given to do, by which its line goes.
    var given: String? {
        guard kind == "step", self["verb"]?.string == "agent" else { return nil }
        let line = (self["what"]?.string ?? "").split(whereSeparator: \.isNewline).first { !$0.allSatisfy(\.isWhitespace) }
        return line.map { ReviewSource.visible($0.trimmingCharacters(in: .whitespaces)) }
    }

    /// With what a command ended, where that says that it did not go well.
    var exit: Int? { self["exit"]?.number.flatMap { $0 == 0 ? nil : Int(exactly: $0) ?? -1 } }

    /// A step that failed, and one that went well: what goes on, was stopped or was not
    /// allowed is neither. One that failed and was put right later in its turn (`mended`, 0.51)
    /// says how it ended, and is no alarm.
    var bad: Bool { kind == "step" && self["mended"] == nil && (state == "failed" || exit != nil) }
    var well: Bool { kind == "step" && (self["mended"] != nil || state == "done" && exit == nil) }

    /// Why a step was not run: somebody said no, or nobody could tell what it would delete, which its person has
    /// refused by their settings (0.52).
    var refusal: String {
        self["by"]?.string == "auto"
            ? String(localized: "refused by auto mode") : self["by"]?.string == "settings" ? String(localized: "could not be checked") : String(localized: "not allowed")
    }

    /// What stands under a sub-agent's line without it being opened, where its own steps are
    /// not told: what it does now, and once it is over how what it came back with begins. `asks`:
    /// it waits for its person, and says that.
    func tells(asks: Bool) -> ChatItem? {
        let doing = state == "doing"
        guard kind == "step", self["verb"]?.string == "agent",
            let words = asks ? "" : (doing ? self["does"]?["text"] : self["came"])?.string,
            asks || !words.allSatisfy(\.isWhitespace)
        else { return nil }
        return ChatItem(
            .object([
                "id": .string(id + "-says"), "kind": .string("says"), "at": .number(at), "in": .string(id),
                "text": .string(words), "open": .bool(doing), "asks": .bool(asks),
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
    @ChatMetric private var letter = ChatType.output * 0.6
    @ChatMetric private var small = ChatType.small * 0.6

    private static let inset: CGFloat = 12
    /// How many lines of the output stand there, and where the box was made taller at its foot.
    private static let rows = 12, tall = 40
    private var key: String { "tall-" + item.id }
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
        let letters = max(20, Int(room / max(1, letter)))
        let isTall = feed.opened.contains(key)
        let (lines, left) = ChatWork.part(
            PrintedLines.of(out), end: command, rows: isTall ? Self.tall : Self.rows, letters: letters)
        let more = Self.more(left, cut: item["cut"]?.int ?? 0, out: out, shown: lines, end: command)
        VStack(alignment: .leading, spacing: 9) {
            if !ran.isEmpty {
                ChatRanCommand(item: item, words: ran, feed: feed, letters: max(20, Int(room / max(1, small))))
                if !lines.isEmpty || more != nil || item.state != "doing" { Rectangle().fill(Ink.rule).frame(height: 1) }
            }
            if command { whole(more) }
            if command, lines.isEmpty, more == nil, item.state != "doing" {
                Text("No output.").chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
            }
            if !lines.isEmpty {
                Text(PrintedLook(theme, contrast: contrast, quiet: !ran.isEmpty).words(lines))
                    .chatFont(size: ChatType.output, design: .monospaced)
                    .foregroundStyle(ran.isEmpty ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                    .accessibilityIdentifier("chat-printed-" + item.id)
            }
            if !command { whole(more) }
            foot(left: left, isTall: isTall)
        }
        .padding(Self.inset).background(Plane.raised, in: .rect(cornerRadius: 12))
    }

    /// At the box's foot: more of its lines or fewer, and where all of it lies that its agent kept a part of.
    @ViewBuilder private func foot(left: Int, isTall: Bool) -> some View {
        if left > 0 || isTall {
            Button {
                feed.turn(key)
            } label: {
                Image(systemName: isTall ? "chevron.compact.up" : "chevron.compact.down")
                    .chatFont(size: 17, weight: .semibold).foregroundStyle(Ink.tertiary)
                    .frame(maxWidth: .infinity, minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -14)
            .accessibilityLabel(isTall ? Text("Show Fewer Lines") : Text("Show More Lines"))
            .accessibilityIdentifier("chat-taller-" + item.id)
        }
        if let log = item["log"]?.string, !log.isEmpty, item["cut"]?.int ?? 0 > 0 {
            HStack(spacing: 8) {
                Text("Not all of it is here.").foregroundStyle(Ink.secondary)
                Button("Copy Path of Its Output") { UIPasteboard.general.string = log }
                    .fontWeight(.medium).foregroundStyle(Brand.blue).buttonStyle(.plain)
                    .accessibilityIdentifier("chat-copy-log")
            }
            .chatFont(size: 13)
        }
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
                case "refused": step.refusal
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
