import MoonshipBridge
import SwiftUI

/// What a step holds that its chat is not told with it: the lines it read, each place a search found, what a tool
/// was given, all pages a search of the web led to (0.51). Its computer is asked for that once the step is opened,
/// and takes it from the agent's own record. The last ones asked for are kept: what is measured is what is shown.
@MainActor @Observable final class ChatInside {
    enum State: Equatable {
        case coming
        /// With its computer's words for why, where it gave any.
        case failed(String?)
        case here(ChatItem)
    }

    private var states = [String: State]()
    @ObservationIgnored private var order = [String]()
    private static let most = 30

    /// Whether there is such a thing in a step.
    static func holds(_ step: ChatItem) -> Bool {
        guard step.kind == "step", step.state != "doing" else { return false }
        return step["lines"] != nil || step["input"]?.bool == true || step["links"]?.array?.isEmpty == false
            || ["files", "hits"].contains { step["found"]?[$0]?.int ?? 0 > 0 }
    }

    func state(of step: ChatItem) -> State? { states[step.id] }

    /// Asks for it, once. What a lost connection kept is asked for again as the next is there.
    func want(_ step: ChatItem, of feed: ChatFeed) {
        guard Self.holds(step), feed.ready, [nil, .failed(nil)].contains(states[step.id]) else { return }
        let id = step.id
        states[id] = .coming
        order.removeAll { $0 == id }
        order.append(id)
        if order.count > Self.most { states[order.removeFirst()] = nil }
        Task { [weak self, session = feed.session] in
            let state: State
            do {
                let told = try await session.request(["do": "item", "id": id], again: false)["item"].flatMap { ChatItem($0) }
                state = told.map(State.here) ?? .failed(nil)
            } catch ChatFailure.refused(let why) {
                state = .failed(why)
            } catch {
                state = .failed(nil)
            }
            if self?.states[id] == .coming { self?.states[id] = state }
        }
    }

    /// The first lines of a text, and how many it has more.
    nonisolated static func first(_ lines: Int, of text: String) -> (text: String, left: Int) {
        let all = text.utf8.reduce(0) { $0 + ($1 == 10 ? 1 : 0) } + (text.isEmpty || text.hasSuffix("\n") ? 0 : 1)
        guard all > lines else { return (text, 0) }
        return (text.split(separator: "\n", maxSplits: lines, omittingEmptySubsequences: false).prefix(lines).joined(separator: "\n"), all - lines)
    }

    /// Which lines of a file a step read, where it was not all of it: "Lines 38–54".
    static func part(_ lines: ChatValue?) -> String? {
        guard let lines, let count = lines["count"]?.int, count > 0 else { return nil }
        let from = max(1, lines["from"]?.int ?? 1)
        guard from > 1 || lines["of"]?.int.map({ $0 > count }) == true else { return nil }
        return count == 1 ? String(localized: "Line \(String(from))") : String(localized: "Lines \(String(from))–\(String(from + count - 1))")
    }
}

/// What a step is opened to, where that is more than its chat was told.
struct ChatStepInside: View {
    let step: ChatItem
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// Shows all of a part of it, by its name, or folds that again.
    let turn: (String) -> Void

    static let inset: CGFloat = 12

    private var told: ChatItem? { if case .here(let told)? = feed.inside.state(of: step) { told } else { nil } }

    /// What it holds that its place needs all of. The words of its computer for why there is none say so instead.
    private var why: String? { told?["error"]?.string }

    var body: some View {
        let told = told
        VStack(alignment: .leading, spacing: ChatType.gap) {
            if step["lines"] != nil {
                ChatReadLines(step: step, text: told?["read"]?.string, wait: wait, feed: feed, turn: turn)
            } else if step["input"]?.bool == true {
                if let input = told?["input"], input.bool != true {
                    ChatGivenValues(id: step.id, input: input, feed: feed, turn: turn)
                } else {
                    plane { wait }
                }
                // What came back.
                if ChatPrinted.shows(step) { ChatPrinted(item: step, feed: feed) }
            } else if let links = (told ?? step)["links"]?.array, !links.isEmpty {
                ChatFoundPages(links: links)
            } else if let hits = told?["hits"]?.array, !hits.isEmpty {
                ChatFoundPlaces(id: step.id, hits: hits, more: told?["more"]?.int ?? 0, feed: feed, turn: turn)
            } else if ChatPrinted.shows(told ?? step) {
                ChatPrinted(item: step, feed: feed)
            } else {
                plane { wait }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onAppear { feed.inside.want(step, of: feed) }
        .onChange(of: feed.ready) { if $1 { feed.inside.want(step, of: feed) } }
    }

    private func plane(_ what: () -> some View) -> some View {
        what().padding(.horizontal, Self.inset).frame(maxWidth: .infinity, alignment: .leading)
            .background(Plane.raised, in: .rect(cornerRadius: 12))
    }

    /// In the place of what is not here: that it comes, that it waits for its computer, or why it does not.
    @ViewBuilder private var wait: some View {
        switch feed.inside.state(of: step) {
        case .failed(let why?): quiet(Text(verbatim: ChatVisible.text(ChatWords.sentences(why))))
        case .here(let told):
            quiet(told["error"]?.string.map { Text(verbatim: ChatVisible.text(ChatWords.sentences($0))) } ?? Text("No output."))
        case .failed(nil) where feed.ready:
            Button("This didn’t come. Press again to fetch it.") { feed.inside.want(step, of: feed) }
                .buttonStyle(.plain).chatFont(size: ChatType.line).foregroundStyle(Ink.waitingText)
                .frame(minHeight: Measure.target).contentShape(.rect)
                .accessibilityIdentifier("chat-inside-again-" + step.id)
        case .coming, nil, .failed(nil):
            if feed.ready { ChatInsideComes() } else { quiet(Text("Waits for the connection")) }
        }
    }

    private func quiet(_ words: Text) -> some View {
        words.chatFont(size: ChatType.line).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            .padding(.vertical, 11).accessibilityIdentifier("chat-inside-why-" + step.id)
    }
}

/// That something is on its way, said once it takes a moment.
private struct ChatInsideComes: View {
    @State private var says = false

    var body: some View {
        ProgressView().controlSize(.small).opacity(says ? 1 : 0).frame(minHeight: 40)
            .task {
                try? await Task.sleep(for: .milliseconds(300))
                says = !Task.isCancelled
            }
    }
}

/// The lines of a file that a step read, numbered as there and in the colours of the file. A press on one opens the
/// file at it.
struct ChatReadLines<Wait: View>: View {
    let step: ChatItem
    /// None while it is on its way, or cannot be had.
    let text: String?
    let wait: Wait
    let feed: ChatFeed
    let turn: (String) -> Void
    /// So many stand there at first.
    static var first: Int { 24 }
    @Environment(\.chatWidth) private var width
    @Environment(\.codeFiles) private var files
    @Environment(\.openURL) private var open
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var size = ChatType.output
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        let path = step["what"]?.string?.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        let from = max(1, step["lines"]?["from"]?.int ?? 1)
        let link = ChatLink(path: path, line: from > 1 ? from : nil)
        let name = "all-" + step.id
        let isAll = feed.opened.contains(name)
        VStack(alignment: .leading, spacing: 0) {
            ChatFileName(file: .init(path: path), line: link.line, aside: ChatInside.part(step["lines"]), copies: text.map { ("Copy", $0) })
            if let text, !text.isEmpty {
                let room = min(width > 0 ? width - 2 * Measure.edge : 340, measure) - (step["in"] == nil ? 0 : mark + ChatType.gap)
                let (shown, left) = ChatInside.first(isAll ? ChatDiff.most : Self.first, of: text)
                let rows = ChatChangedRows.of(
                    shown, first: from, file: path, letters: ChatDiff.letters(room, size: size), numbered: !type.isAccessibilitySize)
                let opens = !path.isEmpty && files?.holds(link) == true
                ChatNumberedLines(places: rows.files.first?.places ?? [], room: room, press: opens ? { go(path, $0) } : nil)
                if left > 0, !isAll || opens {
                    Button(ChatAsk.moreLines(left)) { isAll ? go(path, from + ChatDiff.most) : turn(name) }
                        .chatFont(size: 13).padding(.horizontal, ChatDiff.inset).frame(minHeight: 40)
                        .accessibilityIdentifier("chat-more-lines-" + step.id)
                }
            } else {
                wait.padding(.horizontal, ChatDiff.inset)
            }
        }
        .padding(.bottom, text?.isEmpty == false ? 8 : 0)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .clipShape(.rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-read-" + step.id)
    }

    private func go(_ path: String, _ line: Int) { if let url = ChatLink(path: path, line: line).url { open(url) } }
}

/// Where a search found something: by file, in the order they were found, a few places of each at first.
struct ChatFoundPlaces: View {
    struct Place: Equatable {
        let line: Int?
        let words: AttributedString
    }
    struct File: Identifiable, Equatable {
        let id: Int
        let path: String
        var places = [Place]()
    }

    let id: String
    let hits: [ChatValue]
    /// How many more there are than it was told.
    let more: Int
    let feed: ChatFeed
    let turn: (String) -> Void
    @Environment(\.openURL) private var open
    @Environment(\.codeFiles) private var codeFiles
    @ScaledMetric(relativeTo: .body) private var size = ChatType.output

    /// So many files stand there at first, so many places of each, and so many once more are asked for.
    static let first = (files: 6, places: 3)
    static let most = (files: 80, places: 100)

    static func files(_ hits: [ChatValue]) -> [File] {
        var files = [File]()
        var at = [String: Int]()
        for hit in hits {
            guard let path = hit["path"]?.string, !path.isEmpty else { continue }
            let file = at[path] ?? files.count
            if file == files.count {
                at[path] = file
                files.append(File(id: file, path: path))
            }
            let text = hit["text"]?.string
            guard text != nil || hit["line"] != nil else { continue }
            files[file].places.append(Place(line: hit["line"]?.int, words: words(text ?? "", hit["marks"]?.array ?? [])))
        }
        return files
    }

    /// A line without the blanks at its front, and what was looked for in it on a ground of its own.
    static func words(_ text: String, _ marks: [ChatValue]) -> AttributedString {
        let units = text.utf16
        let front = text.prefix { $0.isWhitespace }.utf16.count
        var words = AttributedString()
        func add(_ from: Int, _ to: Int, marked: Bool) {
            guard from < to, let start = units.index(units.startIndex, offsetBy: from, limitedBy: units.endIndex),
                let end = units.index(units.startIndex, offsetBy: to, limitedBy: units.endIndex)
            else { return }
            var piece = AttributedString(ChatVisible.text(String(text[start..<end]).replacing("\t", with: "    ")))
            if marked { piece.backgroundColor = Color(uiColor: .systemYellow).opacity(0.38) }
            words += piece
        }
        var at = front
        for mark in marks {
            guard let pair = mark.array, pair.count == 2, let from = pair[0].int, let to = pair[1].int, from >= at, to > from, to <= units.count
            else { continue }
            add(at, from, marked: false)
            add(from, to, marked: true)
            at = to
        }
        add(at, units.count, marked: false)
        return words
    }

    var body: some View {
        let files = Self.files(hits)
        let isAll = feed.opened.contains("all-" + id)
        // One more than those is no line of its own.
        let count = isAll ? Self.most.files : files.count == Self.first.files + 1 ? files.count : Self.first.files
        let shown = files.prefix(count)
        VStack(alignment: .leading, spacing: 0) {
            ForEach(shown) { file in
                name(file)
                let isOpen = feed.opened.contains("all-\(id)-\(file.id)")
                let places = file.places.prefix(isOpen ? Self.most.places : file.places.count == Self.first.places + 1 ? file.places.count : Self.first.places)
                ForEach(Array(places.enumerated()), id: \.offset) { _, place in row(place, of: file) }
                let left = file.places.count - places.count
                if left > 0, !isOpen {
                    press(left == 1 ? String(localized: "1 more match") : String(localized: "\(left) more matches"), "all-\(id)-\(file.id)")
                        .padding(.leading, number(file) + 8)
                }
            }
            let left = files.count - shown.count
            if left > 0, !isAll {
                press(left == 1 ? String(localized: "1 more file") : String(localized: "\(left) more files"), "all-" + id)
            } else if more + left > 0 {
                Text("\(more + left) more").chatFont(size: 13).foregroundStyle(Ink.secondary).padding(.vertical, 8)
            }
        }
        .padding(.horizontal, ChatDiff.inset).padding(.vertical, 5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-found-" + id)
    }

    /// The width of the numbers of a file's places.
    private func number(_ file: File) -> CGFloat {
        let digits = file.places.compactMap(\.line).max().map { max(2, String($0).count) } ?? 0
        return CGFloat(digits) * UIFont.monospacedSystemFont(ofSize: size, weight: .regular).advance
    }

    private func go(_ file: File, _ line: Int?) { if let url = ChatLink(path: file.path, line: line).url { open(url) } }

    private func opens(_ file: File) -> Bool { codeFiles?.holds(ChatLink(path: file.path)) == true }

    private func name(_ file: File) -> some View {
        Button {
            go(file, file.places.first?.line)
        } label: {
            HStack(spacing: 8) {
                ChatPath(path: file.path)
                Spacer(minLength: 6)
                if file.places.count > 1 { Text("\(file.places.count) matches").foregroundStyle(Ink.secondary).fixedSize() }
            }
            .font(.caption.weight(.medium)).frame(minHeight: 34).contentShape(.rect)
        }
        .buttonStyle(.plain).disabled(!opens(file)).accessibilityHint(opens(file) ? Text("Opens the file") : Text(verbatim: ""))
        .accessibilityIdentifier("chat-found-file")
    }

    private func row(_ place: Place, of file: File) -> some View {
        Button {
            go(file, place.line)
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let line = place.line {
                    Text(verbatim: String(line)).foregroundStyle(Ink.tertiary).frame(minWidth: number(file), alignment: .trailing)
                }
                Text(place.words).lineLimit(2).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
            }
            .chatFont(size: ChatType.output, design: .monospaced).padding(.vertical, 5).contentShape(.rect)
        }
        .buttonStyle(.plain).disabled(!opens(file))
        .accessibilityElement(children: .combine)
    }

    private func press(_ words: String, _ name: String) -> some View {
        Button {
            turn(name)
        } label: {
            HStack(spacing: 5) {
                Text(verbatim: words)
                Image(systemName: "chevron.down").chatFont(size: 10, weight: .semibold)
            }
            .chatFont(size: 13).foregroundStyle(Ink.secondary).frame(minHeight: 36).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityIdentifier("chat-found-more")
    }
}

/// A path whose folders are fainter than its name, and give way to that.
struct ChatPath: View {
    let path: String

    var body: some View {
        let whole = ReviewSource.visible(path)
        let name = whole.split(separator: "/").last.map(String.init) ?? whole
        let folder = String(whole.dropLast(name.count))
        HStack(spacing: 0) {
            if !folder.isEmpty {
                // None of them where there is room for no more than a letter.
                let words = Text(verbatim: folder).lineLimit(1).truncationMode(.head)
                ViewThatFits(in: .horizontal) {
                    words.fixedSize()
                    words.frame(minWidth: 40, idealWidth: 40, maxWidth: .infinity, alignment: .trailing)
                    Color.clear.frame(width: 0, height: 0)
                }
                .foregroundStyle(Ink.secondary)
            }
            Text(verbatim: name).lineLimit(1).truncationMode(.middle).layoutPriority(1)
        }
        .accessibilityElement(children: .ignore).accessibilityLabel(Text(verbatim: whole))
    }
}

/// The pages that a search of the web led to, or the one that was fetched: each opens as any link of the chat.
struct ChatFoundPages: View {
    struct Page: Equatable {
        let title, host: String
        let url: URL
    }

    let links: [ChatValue]
    @Environment(\.openURL) private var open

    /// Those that lead to a page. One without a title goes by its address.
    static func pages(_ links: [ChatValue]) -> [Page] {
        links.compactMap { link in
            guard let address = link["url"]?.string, let url = ChatLink.outside(address) else { return nil }
            let host = url.host() ?? address
            let title = ChatVisible.text(link["title"]?.string ?? "").split(whereSeparator: \.isWhitespace).joined(separator: " ")
            return Page(title: title.isEmpty ? ReviewSource.visible(address) : title, host: ReviewSource.visible(host), url: url)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(Self.pages(links).enumerated()), id: \.offset) { _, page in
                Button {
                    open(page.url)
                } label: {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(verbatim: page.title).foregroundStyle(Brand.blue).lineLimit(2).multilineTextAlignment(.leading)
                        Text(verbatim: page.host).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary).lineLimit(1)
                    }
                    .chatFont(size: ChatType.line).padding(.vertical, 6).frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityElement(children: .combine).accessibilityAddTraits(.isLink)
                .accessibilityIdentifier("chat-found-page")
            }
        }
        .padding(.horizontal, ChatStepInside.inset).padding(.vertical, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
    }
}

/// What a tool was given: each value under its name, words as they are and all else as JSON.
struct ChatGivenValues: View {
    struct Value: Equatable {
        let name, words: String
    }

    let id: String
    let input: ChatValue
    let feed: ChatFeed
    let turn: (String) -> Void

    /// So many letters and lines of a value stand there at first, and once all of it is asked for.
    private static let first = (letters: 400, lines: 8)
    private static let most = (letters: 20_000, lines: 400)

    /// In an order of their own, as JSON has none: what is short comes first.
    static func values(_ input: ChatValue) -> [Value] {
        guard let object = input.object else { return [Value(name: "", words: words(input))] }
        let all = object.map { Value(name: ReviewSource.visible($0.key), words: words($0.value)) }
        func isLong(_ value: Value) -> Bool { value.words.count > 60 || value.words.contains(where: \.isNewline) }
        return all.sorted { isLong($0) == isLong($1) ? $0.name < $1.name : isLong($1) }
    }

    /// An empty text and a null are told too: they may be the point of it.
    private static func words(_ value: ChatValue) -> String {
        if let text = value.string { return text.isEmpty ? "\"\"" : ChatVisible.text(text) }
        return ChatVisible.text(value.json)
    }

    /// "path: src/ring.rs", the name quieter.
    private static func told(_ name: String, _ words: String) -> AttributedString {
        guard !name.isEmpty else { return AttributedString(words) }
        var named = AttributedString(name + ": ")
        named.foregroundColor = Ink.secondary
        return named + AttributedString(words)
    }

    private static func cut(_ words: String, _ to: (letters: Int, lines: Int)) -> String? {
        let (text, left) = ChatInside.first(to.lines, of: words)
        return left > 0 || text.count > to.letters ? String(text.prefix(to.letters)) + "…" : nil
    }

    var body: some View {
        let values = Self.values(input)
        let isAll = feed.opened.contains("all-" + id)
        let isCut = values.contains { Self.cut($0.words, Self.first) != nil }
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: 5) {
                    ForEach(Array(values.enumerated()), id: \.offset) { _, value in
                        let words = Self.cut(value.words, isAll ? Self.most : Self.first) ?? value.words
                        Text(Self.told(value.name, words)).fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                    }
                }
                ChatCopyButton(name: "Copy", words: input.json).padding(.vertical, -14).padding(.trailing, -14)
            }
            if isCut {
                Button {
                    turn("all-" + id)
                } label: {
                    HStack(spacing: 5) {
                        Text(isAll ? "Show Less" : "Show All")
                        Image(systemName: isAll ? "chevron.up" : "chevron.down").chatFont(size: 10, weight: .semibold)
                    }
                    .chatFont(size: 13).foregroundStyle(Ink.secondary).frame(minHeight: 32).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityIdentifier("chat-given-all-" + id)
            }
        }
        .chatFont(size: ChatType.small, design: .monospaced)
        .padding(ChatStepInside.inset).frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-given-" + id)
    }
}

extension ChatValue {
    /// As JSON, its names in order; what is long has a line for each part.
    var json: String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        func written() -> String { (try? encoder.encode(self)).map { String(decoding: $0, as: UTF8.self) } ?? "" }
        let line = written()
        guard line.utf8.count > 60, array != nil || object != nil else { return line }
        encoder.outputFormatting.insert(.prettyPrinted)
        return written()
    }
}
