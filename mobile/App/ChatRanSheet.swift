import MoonshipBridge
import SwiftUI

/// What ran in a finished turn: a row for each run of tests, build and check
/// with how it ended, then what else ran, what was seen and what was allowed.
/// A run opens to its output over the rows; a command without a row of its
/// own is in the turn. The conversation under it stays where it was read.
struct ChatRanSheet: View {
    let feed: ChatFeed
    let turn: String
    /// As they were told last: the sheet shows them still while the
    /// conversation comes anew, and as it goes itself.
    @State private var last = [ChatRan.Row]()
    @State private var width: CGFloat = 0
    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale

    private var told: [ChatRan.Row] {
        let device = UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone"
        return feed.ran(in: turn)?.rows(feed.items, me: feed.session.by, device: device) ?? []
    }

    var body: some View {
        let told = told
        let rows = told.isEmpty ? last : told
        NavigationStack(path: Binding(get: { feed.ranPath }, set: { feed.ranPath = $0 })) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(rows) { row in
                        if row.id != rows.first?.id { Rectangle().fill(Plane.line).frame(height: 1 / max(1, scale)) }
                        ChatRanRow(row: row, feed: feed, turn: turn)
                    }
                }
                .padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background(theme.raisedSheet)
            .sheetTitle("What Ran")
            .navigationDestination(for: ChatRan.Run.self) {
                // On the ground of the rows, not on the grey the system gives a
                // page over the first.
                ChatRanOutput(feed: feed, turn: turn, opened: $0).environment(\.pushedPage, true)
                    .containerBackground(theme.raisedSheet, for: .navigation)
            }
        }
        // Not said by the rows: with a run open from the start, as after a
        // Duo was folded, they are not there yet.
        .wholeSheet(!feed.ranPath.isEmpty)
        // Its pictures have the room of the sheet, not of the chat under it.
        .environment(\.chatWidth, width)
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .fullScreenCover(item: Binding(get: { feed.looking }, set: { feed.looking = $0 })) {
            ChatLook(feed: feed, picture: $0)
        }
        .onChange(of: told, initial: true) { if !told.isEmpty { last = told } }
        // The turn is no longer there: it was gone back over, or another
        // conversation begun.
        .onChange(of: told.isEmpty && feed.ready, initial: true) {
            if $1, feed.sheet == .ran(turn) { feed.sheet = nil }
        }
    }
}

/// One row: its sign in a column of their own, its words, and the arrow of
/// what a press opens.
private struct ChatRanRow: View {
    let row: ChatRan.Row
    let feed: ChatFeed
    let turn: String
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .body) private var sign = ChatType.mark

    /// At the largest sizes the words need the room more than the signs.
    private var mark: CGFloat { min(sign, 34) }
    private static let gap: CGFloat = 11

    var body: some View {
        switch row {
        case .untested:
            line(.unfinished) { words("No tests ran.") }.accessibilityElement(children: .combine)
        case .run(let run):
            Button {
                feed.ranPath = [run]
            } label: {
                line(run.sign, opens: true) {
                    what(run)
                    if !run.more.isEmpty { quiet(run.more) }
                }
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens its output")
            .accessibilityIdentifier("ran-run")
        case .rest(let id, let what, let failed):
            Button {
                feed.openCommands(of: turn)
            } label: {
                line(nil, opens: true) {
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 12) {
                            words(verbatim: what)
                            if let failed {
                                Spacer(minLength: 0)
                                quiet(failed)
                            }
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            words(verbatim: what)
                            if let failed { quiet(failed) }
                        }
                    }
                }
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens the turn")
            .accessibilityIdentifier("ran-" + id)
        case .pictures(let all):
            // As far in as the words of the other rows.
            let inset = mark + Self.gap
            ChatStrip(pictures: all, feed: feed, inset: inset + 2 * (Measure.margin - Measure.edge))
                .padding(.leading, inset).padding(.vertical, 13)
        case .clip(_, let name, let bytes, let path):
            VStack(alignment: .leading, spacing: 0) {
                line(.recording) {
                    words(verbatim: name + (bytes.map { " · " + $0 } ?? ""))
                    quiet(path)
                }
                .accessibilityElement(children: .combine)
                if let plays = feed.recording(of: turn, at: path) {
                    let inset = mark + Self.gap
                    ChatPlayRow(media: plays, feed: feed).environment(\.chatInset, inset + 2 * (Measure.margin - Measure.edge))
                        .padding(.leading, inset).padding(.bottom, 13)
                }
            }
            .accessibilityIdentifier("ran-clip")
        case .answer(_, let sign, let what, let who, let why):
            line(sign) {
                words(verbatim: what)
                if let why { quiet(why).lineLimit(3) }
                if let who { quiet(who) }
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("ran-answer")
        case .note(_, let what):
            line(nil) { quiet(what) }.accessibilityIdentifier("ran-note")
        }
    }

    /// The command of a run and how that ended. Which of several repositories
    /// it was in stands after the command where one line has room for both,
    /// else before how it ended: no name is cut, and a long command keeps the
    /// whole width.
    @ViewBuilder private func what(_ run: ChatRan.Run) -> some View {
        let command = Text(verbatim: run.what).chatFont(size: ChatType.line, design: .monospaced)
        let lines = size.isAccessibilitySize ? 6 : 3
        if let place = run.place {
            ViewThatFits(in: .horizontal) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        command
                        quiet(place.after)
                    }
                    .lineLimit(1).fixedSize()
                    // The line over it alone says whether there is room.
                    ended(run).frame(idealWidth: 0, maxWidth: .infinity, alignment: .leading)
                }
                VStack(alignment: .leading, spacing: 2) {
                    command.lineLimit(lines)
                    ended(run, in: place.words)
                }
            }
        } else {
            command.lineLimit(lines)
            ended(run)
        }
    }

    private func ended(_ run: ChatRan.Run, in place: String? = nil) -> some View {
        ChatRanEnd(run: run, feed: feed, place: place).chatFont(size: 14, digits: true).foregroundStyle(Ink.secondary)
    }

    private func line(_ sign: ChatRan.Sign?, opens: Bool = false, @ViewBuilder words: () -> some View) -> some View {
        HStack(spacing: Self.gap) {
            Group { if let sign { ChatRanSign(sign: sign, size: 16) } else { Color.clear.frame(height: 1) } }
                .frame(width: mark)
            VStack(alignment: .leading, spacing: 2, content: words).multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            if opens {
                Image(systemName: "chevron.forward").chatFont(size: 12, weight: .semibold)
                    .foregroundStyle(Ink.tertiary).accessibilityHidden(true)
            }
        }
        .padding(.vertical, 9).frame(minHeight: 50).contentShape(.rect)
    }

    private func words(_ words: LocalizedStringKey) -> some View { Text(words).chatFont(size: 16) }
    private func words(verbatim words: String) -> some View { Text(verbatim: words).chatFont(size: 16) }

    private func quiet(_ words: String) -> some View {
        Text(verbatim: words).chatFont(size: 14).foregroundStyle(Ink.secondary)
    }
}

/// How a run ended; of one that goes on, for how long it has. Before it
/// which of several repositories that was in, where nothing over it says so.
private struct ChatRanEnd: View {
    let run: ChatRan.Run
    let feed: ChatFeed
    var place: String?

    var body: some View {
        if run.began != nil {
            TimelineView(.periodic(from: .now, by: 1)) { words(run.ended(at: feed.clock($0.date))) }
        } else {
            words(run.ended)
        }
    }

    private func words(_ ended: String) -> Text { Text(verbatim: (place.map { $0 + " · " } ?? "") + ended) }
}

/// A run opened from What Ran, or any step of the chat: its command whole, what there is to
/// know of it, and what it printed, from the end of that on; what was found or listed from its
/// beginning on. The phone holds the end of a long output; the rest comes as this opens.
struct ChatRanOutput: View {
    let feed: ChatFeed
    /// The turn it is a run of; of a step of the chat none.
    var turn: String?
    /// As it was told when it was pressed.
    let opened: ChatRan.Run
    @State private var whole: ChatItem?
    /// Its output.
    @State private var all = [Part]()
    @State private var failed = false
    /// How often a person asked for the rest again.
    @State private var again = 0
    @Environment(\.displayScale) private var scale
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast

    /// As its turn tells it now: one that went on may have ended since.
    private var run: ChatRan.Run {
        turn.flatMap { feed.ran(in: $0)?.runs.first { $0.id == opened.id } } ?? opened
    }
    private var held: ChatItem? { feed.item(opened.step) }
    /// All of it, once it was fetched. Of a run that still went on it is only
    /// what that had printed: the phone's own part, which grows, goes before it.
    private var fetched: ChatItem? {
        guard let held else { return whole }
        return held.state == "doing" || whole?.state == "doing" ? nil : whole
    }
    /// There is more of it on the computer than here.
    private var misses: Bool { fetched == nil && held?.state != "doing" && (held.map { Self.cut($0) > 0 } ?? true) }

    /// How many bytes are missing at the beginning of an output.
    private static func cut(_ step: ChatItem) -> Int { step["cut"]?.int ?? 0 }

    /// What a step printed, without the empty lines at its end.
    private static func text(_ step: ChatItem?) -> String {
        let out = Printed.words(step?["out"]?.string ?? "")
        return out.lastIndex { !$0.isNewline }.map { String(out[...$0]) } ?? ""
    }

    var body: some View {
        let run = run
        let fetched = fetched
        let step = fetched ?? held
        let command = step?.copied ?? run.typed
        // What the phone holds is little, and all of it is laid out: so this
        // opens at its end, where it is told how it ended. The rest may be as
        // long as a file: each part is laid out as it comes into sight.
        let here = Self.parts(held?["out"]?.string ?? "")
        let parts = fetched == nil ? here : all
        // A command's end says how it went; of what was found the beginning is looked for.
        let ends = turn != nil || (step?["verb"]?.string ?? "run") == "run"
        let text = Self.text(step)
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if !command.isEmpty {
                    HStack(alignment: .top, spacing: 0) {
                        Text(verbatim: command).chatFont(size: ChatType.small, design: .monospaced)
                            .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                            .accessibilityIdentifier("ran-command")
                        ChatCopyButton(name: ends ? "Copy Command" : "Copy", words: command)
                            .padding(.vertical, -14).padding(.trailing, -14)
                            .accessibilityIdentifier("ran-copy-command")
                    }
                    .padding(.top, Measure.gap)
                }
                if !run.more.isEmpty {
                    Text(verbatim: run.more).chatFont(size: 14).foregroundStyle(Ink.secondary).padding(.top, 9)
                        .accessibilityIdentifier("ran-more-of-it")
                }
                Rectangle().fill(Plane.line).frame(height: 1 / max(1, scale)).padding(.vertical, 12)
                over(parts.isEmpty, step)
                LazyVStack(spacing: 0) { ForEach(parts.dropLast(here.count), content: printed) }
                VStack(spacing: 0) { ForEach(parts.suffix(here.count), content: printed) }
                    .padding(.bottom, Measure.margin)
                    .background { if ends { KeepsLines(over: fetched != nil) } }
            }
            .padding(.horizontal, Measure.margin)
        }
        .defaultScrollAnchor(ends ? .bottom : .top, for: .initialOffset)
        .defaultScrollAnchor(ends ? .bottom : .top, for: .sizeChanges)
        .defaultScrollAnchor(.top, for: .alignment)
        .toolbar {
            // All of it, once all of it is here.
            if !text.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    ChatCopyButton(name: "Copy Output", words: text).disabled(misses)
                        .accessibilityIdentifier("ran-copy-output")
                }
            }
        }
        .navigationTitle(Text(verbatim: run.what)).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(
            [run.place?.words, run.ended].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "), sheet: true)
        // Over the connection that is there, or once there is one again.
        .task(id: misses ? again : nil) {
            while misses, !Task.isCancelled, await !fetch() { try? await Task.sleep(for: .seconds(1)) }
        }
    }

    private func printed(_ part: Part) -> some View {
        Text(PrintedLook(theme, contrast: contrast, sheet: true).words(part.lines))
            .chatFont(size: ChatType.output, design: .monospaced).foregroundStyle(Ink.secondary)
            .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
    }

    /// What stands before the output, where it is not here whole.
    @ViewBuilder private func over(_ nothing: Bool, _ step: ChatItem?) -> some View {
        if misses, failed {
            Button("The rest didn’t come. Press again to fetch it.") { again += 1 }
                .buttonStyle(.plain).chatFont(size: 14).foregroundStyle(Ink.waitingText)
                .frame(minHeight: Measure.target).contentShape(.rect)
                .accessibilityIdentifier("ran-again")
        } else if misses {
            ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.bottom, 12)
        } else if let step, Self.cut(step) > 0, step.state != "doing" {
            let bytes = Int64(Self.cut(step)).formatted(.byteCount(style: .file))
            Text("The first \(bytes) are not shown.").chatFont(size: 14).foregroundStyle(Ink.secondary)
                .padding(.bottom, 12)
        } else if nothing, step?.state != "doing" {
            Text("No output.").chatFont(size: 14).foregroundStyle(Ink.secondary)
        }
    }

    /// Asks for all of it. Whether that was answered, be it with a no.
    private func fetch() async -> Bool {
        failed = false
        do {
            let reply = try await feed.session.request(["do": "item", "id": opened.step], again: false)
            let told = reply["item"].flatMap { ChatItem($0) }
            // What is here stays until the rest is read: they change places at once.
            let parts = await Self.read(told?["out"]?.string ?? "")
            (whole, all) = (told, parts)
            failed = told == nil
            return true
        } catch {
            failed = true
            return error is ChatFailure
        }
    }

    /// Some lines of an output, by their place from its end, which stays the
    /// same as the rest comes over them.
    struct Part: Identifiable, Equatable {
        let id: Int
        let lines: [[Printed.Run]]
        var text: String { lines.map(\.words).joined(separator: "\n") }
    }

    /// An output in parts, each laid out as it comes into sight, without the
    /// empty lines at its end.
    nonisolated static func parts(_ printed: String, lines: Int = 40, letters: Int = 4_000) -> [Part] {
        let all = Printed.lines(printed)
        guard all.contains(where: { !$0.isEmpty }) else { return [] }
        var parts = [Part]()
        /// The lines taken together so far, from the last on, and how many bytes they are.
        var (open, holds) = ([[Printed.Run]](), 0)
        func close() {
            if !open.isEmpty { parts.append(Part(id: parts.count, lines: open.reversed())) }
            (open, holds) = ([], 0)
        }
        for line in all.reversed() {
            // A single one may be as long as a file.
            let pieces = line.pieces(of: letters)
            for piece in pieces.dropFirst().reversed() {
                close()
                open = [piece]
                close()
            }
            let bytes = pieces[0].words.utf8.count
            if open.count == lines || !open.isEmpty && holds + 1 + bytes > letters { close() }
            holds += bytes + (open.isEmpty ? 0 : 1)
            open.append(pieces[0])
        }
        close()
        return parts.reversed()
    }

    @concurrent private static func read(_ printed: String) async -> [Part] { parts(printed) }
}

/// Behind the last lines of an output: where its end is in sight it stays
/// there as the page becomes longer or its room another, and once the rest has
/// come over these lines they stay where they are read. Whoever is further up
/// is left there. The scroll view itself is asked, which knows each change: a
/// lazy stack guesses its height again and again, a sheet that is made with
/// this page open lays it out before there is a bar over it, and SwiftUI tells
/// only some of that.
private struct KeepsLines: UIViewRepresentable {
    /// What changes now is over these lines, and no more comes after them.
    let over: Bool
    func makeUIView(context: Context) -> Keeper { Keeper() }
    func updateUIView(_ view: Keeper, context: Context) { view.over = over }

    final class Keeper: UIView {
        var over = false
        private var looks = [NSKeyValueObservation]()
        /// At the last look: how tall the page was, what room there was for it,
        /// and how much of it was under what is in sight.
        private var stood = (height: CGFloat(0), room: CGFloat(0), under: CGFloat(0))

        override func didMoveToWindow() {
            super.didMoveToWindow()
            isUserInteractionEnabled = false
            var above = superview
            while let view = above, !(view is UIScrollView) { above = view.superview }
            guard let page = above as? UIScrollView else {
                looks = []
                return
            }
            looks = [
                page.observe(\.contentSize) { [weak self] page, _ in
                    MainActor.assumeIsolated { self?.look(at: page) }
                },
                page.observe(\.contentOffset) { [weak self] page, _ in
                    MainActor.assumeIsolated { self?.look(at: page) }
                },
            ]
        }

        private func look(at page: UIScrollView) {
            let insets = page.adjustedContentInset
            let height = page.contentSize.height
            let room = page.bounds.height - insets.top - insets.bottom
            let before = stood
            stood = (height, room, max(0, height - room - insets.top - page.contentOffset.y))
            guard height != before.height || room != before.room,
                before.under < 1 || over && height != before.height && before.under + before.room <= bounds.height
            else { return }
            page.contentOffset.y = max(-insets.top, height - room - insets.top - before.under)
        }
    }
}
