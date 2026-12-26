import MoonshipBridge
import SwiftUI

/// Copy mode owns a secondary viewport, so the display and keyboard of the
/// attached Terminal can keep following new output while selection moves.
@MainActor @Observable
final class CopySession {
    let terminal: Terminal
    var cursor = Position(0, 0)
    var anchor: Position?
    var shape: UInt32 = 0
    var viewport: Screen?
    var message: String?
    var busy = false
    var copied = false
    var query = ""
    var character = ""
    var count = ""
    var match: Match?
    @ObservationIgnored private var queue: [Step] = []
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var source: Screen?

    enum Step {
        case move(UInt32, UInt32, String)
        case go(Position)
        case search(String, Bool)
        case mark, copy
    }

    init(_ terminal: Terminal) { self.terminal = terminal }

    func begin() {
        guard let screen = terminal.visible else { return }
        let frame = screen.frame
        let first = frame.first
        // Opened over marked words it goes on from them, beyond the screen too.
        if let mark = terminal.selection, mark.text == .printed {
            enqueue(.go(Position(UInt64(clamping: mark.first.row), UInt32(clamping: mark.first.col))))
            enqueue(.mark)
            enqueue(.go(Position(UInt64(clamping: mark.last.row), UInt32(clamping: mark.last.col))))
        } else if let (from, to) = terminal.markedCells {
            enqueue(.go(Position(first &+ UInt64(from.row), UInt32(from.col))))
            enqueue(.mark)
            enqueue(.go(Position(first &+ UInt64(to.row), UInt32(to.col))))
        } else {
            enqueue(.go(Position(first &+ UInt64(frame.row), UInt32(frame.column))))
        }
    }

    func close() {
        job?.cancel()
        job = nil
        queue.removeAll()
    }

    func move(_ tag: UInt32) {
        let times = min(9999, max(1, UInt32(count) ?? 1))
        count = ""
        enqueue(.move(tag, times, String(character.prefix(1))))
    }

    func enqueue(_ step: Step) {
        guard queue.count < 64 else { return }
        queue.append(step)
        guard job == nil else { return }
        job = Task {
            busy = true
            defer {
                busy = false
                job = nil
            }
            do {
                while !queue.isEmpty && !Task.isCancelled {
                    try await perform(queue.removeFirst())
                }
            } catch {
                if !Task.isCancelled { message = error.localizedDescription }
                queue.removeAll()
            }
        }
    }

    private func perform(_ step: Step) async throws {
        guard let live = terminal.live else { throw BridgeFailure.disconnected }
        let id = terminal.id
        var address = cursor
        var movement: UInt32 = 0
        var times: UInt32 = 1
        var text = ""
        copied = false
        message = nil
        switch step {
        case .mark:
            anchor = anchor == nil ? cursor : nil
            return
        case .copy:
            let reply = try await terminal.readHistory(.copy(id, anchor ?? cursor, cursor, shape))
            guard case .text(let result) = reply else { throw BridgeFailure.malformed }
            try Task.checkCancellation()
            UIPasteboard.general.string = result
            copied = true
            return
        case .go(let point): address = point
        case .move(let tag, let count, let target):
            movement = tag
            times = count
            text = target
        case .search(let query, let backward):
            guard !query.isEmpty else { return }
            let reply = try await terminal.readHistory(.copyFind(id, cursor, query, backward))
            guard case .match(let found) = reply else { throw BridgeFailure.malformed }
            match = found
            guard let found else {
                message = String(localized: "No matches")
                return
            }
            address = found.first
        }
        let result = try await terminal.readHistory(.motion(id, address, movement, times, text))
        try Task.checkCancellation()
        guard case .moved(let next, let start) = result else { throw BridgeFailure.malformed }
        cursor = next
        if let anchor, anchor.row < start { self.anchor = nil }
        if live.alternate {
            viewport = live
            return
        }
        if let viewport, source === live, next.row >= viewport.first, next.row - viewport.first < UInt64(viewport.rows),
            viewport.first >= start && viewport.first < live.first
        {
            return
        }
        let offset = UInt64(live.rows) / 2
        let top = min(live.first, max(start, next.row < offset ? 0 : next.row - offset))
        let reply = try await terminal.readHistory(.scroll(id, top))
        guard case .scroll(let first, _, _, let bytes) = reply else { throw BridgeFailure.malformed }
        try Task.checkCancellation()
        let screen = Screen(live.columns, live.rows)
        screen.number(first)
        screen.feed(bytes)
        source = live
        viewport = screen
    }
}

private struct CopyGrid: UIViewRepresentable {
    let screen: Screen
    let cursor: Position
    let anchor: Position?
    let shape: UInt32
    let match: Match?
    let painter: GridPainter
    let scale: CGFloat

    final class Canvas: UIView {
        var grid: CopyGrid?
        override func draw(_ rect: CGRect) {
            guard let grid, let context = UIGraphicsGetCurrentContext() else { return }
            let first = grid.screen.first
            let cell = grid.painter.cell
            _ = grid.painter.draw(
                grid.screen, in: bounds, using: context, match: grid.match, cursor: false, scale: grid.scale)
            if let anchor = grid.anchor {
                let start = min(anchor, grid.cursor)
                let end = max(anchor, grid.cursor)
                let columns = Int(grid.screen.columns)
                context.setFillColor(UIColor(rgb: grid.painter.theme.cursor).withAlphaComponent(0.36).cgColor)
                for i in 0..<Int(grid.screen.rows) {
                    let row = first &+ UInt64(i)
                    guard start.row <= row, row <= end.row else { continue }
                    let lo: Int
                    let hi: Int
                    switch grid.shape {
                    case 1:
                        lo = 0
                        hi = columns
                    case 2:
                        lo = Int(min(start.col, end.col))
                        hi = Int(max(start.col, end.col)) + 1
                    default:
                        lo = row == start.row ? Int(start.col) : 0
                        hi = row == end.row ? Int(end.col) + 1 : columns
                    }
                    context.fill(
                        CGRect(
                            x: CGFloat(lo) * cell.width, y: CGFloat(i) * cell.height,
                            width: CGFloat(max(0, hi - lo)) * cell.width, height: cell.height))
                }
            }
            if grid.cursor.row >= first && grid.cursor.row - first < UInt64(grid.screen.rows) {
                let box = CGRect(
                    x: CGFloat(grid.cursor.col) * cell.width, y: CGFloat(grid.cursor.row - first) * cell.height,
                    width: cell.width, height: cell.height)
                context.setStrokeColor(UIColor(rgb: grid.painter.theme.cursor).cgColor)
                context.setLineWidth(2)
                context.stroke(box.insetBy(dx: 0.5, dy: 0.5))
            }
        }
    }

    func makeUIView(context: Context) -> Canvas { Canvas() }
    func updateUIView(_ canvas: Canvas, context: Context) {
        canvas.grid = self
        canvas.isAccessibilityElement = true
        canvas.accessibilityLabel = screen.text
        canvas.setNeedsDisplay()
    }
}

struct CopyModeView: View {
    @State private var session: CopySession
    @Environment(Preferences.self) private var settings
    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale
    @FocusState private var focus: Bool
    @FocusState private var search: Bool
    @FocusState private var counting: Bool
    @FocusState private var character: Bool
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var keySize: CGFloat = 44

    init(terminal: Terminal) { _session = State(initialValue: CopySession(terminal)) }
    private static let motionKeys = [
        "", "h", "l", "k", "j", "w", "b", "e", "W", "B", "E", "0", "^", "$", "gg", "G", "{", "}", "f", "F", "t", "T",
    ]
    private static let names = [
        "", "←", "→", "↑", "↓", "w", "b", "e", "W", "B", "E", "0", "^", "$", "gg", "G", "{", "}", "f", "F", "t", "T",
    ]

    var body: some View {
        @Bindable var model = session
        VStack(spacing: 10) {
            HStack(spacing: 2) {
                TextField(
                    "Find in history", text: $model.query,
                    prompt: Text(type >= .xxLarge ? "Find" : "Find in history").foregroundStyle(theme.muted)
                ).literalInput().focused($search)
                    .submitLabel(.search).onSubmit { find(true) }
                Button("Previous", systemImage: "chevron.up") { find(true) }.buttonStyle(IconAction()).disabled(
                    session.query.isEmpty)
                Button("Next", systemImage: "chevron.down") { find(false) }.buttonStyle(IconAction()).disabled(
                    session.query.isEmpty)
            }.padding(.leading, 14).padding(.trailing, 3).frame(minHeight: 46).background(.quinary, in: .capsule)
                .labelStyle(.iconOnly).padding(.horizontal, 14)
            if let screen = session.viewport {
                grid(screen)
            } else if !session.busy, let message = session.message {
                RetryNotice(error: message) { session.begin() }
            } else {
                ProgressView().frame(maxHeight: .infinity)
            }
            HStack {
                if session.busy { ProgressView().controlSize(.mini) }
                if let message = session.message {
                    Text(verbatim: message).lineLimit(2).foregroundStyle(Ink.waitingText)
                } else if session.copied {
                    Label("Copied", systemImage: "checkmark")
                } else {
                    Text(verbatim: "\(session.cursor.row+1) × \(session.cursor.col+1)").monospacedDigit()
                    if let match = session.match { Text(verbatim: "\(match.index)/\(match.total)") }
                }
                Spacer()
                Picker("Selection", selection: $model.shape) {
                    Text("Text").tag(UInt32(0))
                    Text("Lines").tag(UInt32(1))
                    Text("Block").tag(UInt32(2))
                }.pickerStyle(.menu)
            }.font(.caption).padding(.horizontal, 16)
            let height = max(44, min(65, keySize))
            KeyBand(minimum: height) { width in
                TextField("1", text: $model.count, prompt: Text(verbatim: "1").foregroundStyle(theme.muted))
                    .numericInput().focused($counting)
                    .multilineTextAlignment(.center).frame(width: width, height: height).accessibilityLabel(
                        "Repeat count")
                // The arrows in the order they have over the keyboard.
                ForEach([1, 4, 3, 2, 5, 6, 7, 11, 12, 13, 14, 15, 16, 17, 8, 9, 10], id: \.self) { key in
                    moveButton(key, width, height)
                }
                TextField("a", text: $model.character, prompt: Text(verbatim: "a").foregroundStyle(theme.muted))
                    .literalInput().focused($character)
                    .multilineTextAlignment(.center).frame(width: width, height: height).accessibilityLabel("Character")
                ForEach(18...21, id: \.self) { key in moveButton(key, width, height).disabled(session.character.isEmpty)
                }
            }
            .font(.system(.body, design: .monospaced)).dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .frame(height: height + 8).padding(.horizontal, 10)
            HStack {
                Button {
                    session.enqueue(.mark)
                } label: {
                    if session.anchor == nil {
                        Label("Start Selection", systemImage: "text.cursor")
                    } else {
                        Label("Clear Selection", systemImage: "xmark")
                    }
                }
                Spacer()
                Button("Copy", systemImage: "doc.on.doc") { session.enqueue(.copy) }.buttonStyle(.bordered)
            }.font(.subheadline.weight(.semibold)).padding(.horizontal, 16).padding(.bottom, 6)
                .disabled(session.viewport == nil)
        }
        .sheetTitle("Copy Mode")
        .toolbar {
            if counting || character || search {
                ToolbarItem(placement: .primaryAction) {
                    Button("Hide Keyboard", systemImage: "keyboard.chevron.compact.down") {
                        counting = false
                        character = false
                        search = false
                        focus = true
                    }
                }
            }
        }
        .onAppear {
            session.begin()
            focus = true
        }
        .onDisappear { session.close() }
    }

    private func moveButton(_ key: Int, _ width: CGFloat, _ height: CGFloat) -> some View {
        Button {
            session.move(UInt32(key))
            focus = true
        } label: {
            Text(verbatim: Self.names[key]).lineLimit(1).minimumScaleFactor(0.75).frame(width: width, height: height)
                .background(
                    .quinary, in: .rect(cornerRadius: 10))
        }.buttonStyle(.plain)
    }

    private func grid(_ screen: Screen) -> some View {
        let painter = GridPainter(theme: theme, type: settings.type, scale: scale)
        let cell = painter.cell
        let size = CGSize(width: cell.width * CGFloat(screen.columns), height: cell.height * CGFloat(screen.rows))
        return ScrollViewReader { proxy in
            ScrollView([.horizontal, .vertical]) {
                ZStack(alignment: .topLeading) {
                    CopyGrid(
                        screen: screen, cursor: session.cursor, anchor: session.anchor,
                        shape: session.shape, match: session.match, painter: painter, scale: scale
                    )
                    .frame(width: size.width, height: size.height)
                    .contentShape(.rect).onTapGesture { point in
                        let row = UInt64(max(0, point.y / cell.height))
                        let col = UInt32(max(0, point.x / cell.width))
                        session.enqueue(.go(.init(screen.first &+ row, col)))
                        focus = true
                    }
                    if session.cursor.row >= screen.first {
                        Color.clear.frame(width: cell.width, height: cell.height).id("cursor")
                            .offset(
                                x: CGFloat(session.cursor.col) * cell.width,
                                y: CGFloat(session.cursor.row - screen.first) * cell.height
                            )
                            .allowsHitTesting(false)
                    }
                }.padding(10)
            }
            .onChange(of: session.cursor, initial: true) { _, _ in proxy.scrollTo("cursor") }
        }
        // The Terminal's ground, also beside lines that end before the sheet does.
        .background(Color(rgb: theme.background))
        .focusable().focused($focus).focusEffectDisabled()
        .onKeyPress(phases: [.down, .repeat]) { press in
            switch press.key {
            case .leftArrow: session.move(1)
            case .rightArrow: session.move(2)
            case .upArrow: session.move(3)
            case .downArrow: session.move(4)
            default:
                if press.characters == "y" {
                    session.enqueue(.copy)
                } else if press.characters == "v" {
                    session.enqueue(.mark)
                } else if press.characters == "/" {
                    search = true
                } else if press.characters == "g" {
                    session.move(14)
                } else if let key = Self.motionKeys.firstIndex(of: press.characters), key > 0 {
                    session.move(UInt32(key))
                } else {
                    return .ignored
                }
            }
            return .handled
        }
    }
    private func find(_ backward: Bool) {
        focus = true
        session.enqueue(.search(session.query, backward))
    }
}

/// What is done with the words marked in the Terminal, in the keys' place:
/// copy or share them, go on marking in copy mode, or let them go.
struct SelectionRow: View {
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    /// What was marked for a moment, also where only the computer has it.
    @State private var read: (mark: TerminalMark, words: String)?

    /// Nil while some of it is not here.
    private var marked: String? {
        guard let mark = terminal.selection else { return "" }
        return read?.mark == mark ? read?.words : terminal.words(of: mark)
    }

    var body: some View {
        // Both by name where the row has the room; Share's sign alone says it too.
        ViewThatFits(in: .horizontal) {
            row(inset: Measure.edge)
            row(inset: 10)
            row(inset: Measure.edge, sharesByName: false)
            row(inset: 8, sharesByName: false)
        }
        .frame(height: Measure.target)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .task(id: terminal.selection) {
            guard let mark = terminal.selection else { return }
            // Under a finger it still grows.
            try? await Task.sleep(for: .milliseconds(200))
            guard !Task.isCancelled, let words = try? await terminal.allWords(of: mark), !Task.isCancelled else { return }
            read = (mark, words)
        }
    }

    private func row(inset: CGFloat, sharesByName: Bool = true) -> some View {
        let words = marked
        return HStack(spacing: Measure.gap) {
            Button {
                terminal.copySelection()
            } label: {
                named("Copy", symbol: "doc.on.doc", inset: inset)
            }
            .buttonStyle(.plain).disabled(words?.isEmpty == true)
            .accessibilityIdentifier("selection-copy")
            ShareLink(item: words ?? "") {
                if sharesByName {
                    named("Share", symbol: "square.and.arrow.up", inset: inset)
                } else {
                    Image(systemName: "square.and.arrow.up").font(.body)
                        .frame(width: Measure.target, height: Measure.target).contentShape(.circle)
                        .glassEffect(.regular.interactive(), in: .circle)
                }
            }
            .buttonStyle(.plain).disabled(words?.isEmpty != false)
            .accessibilityLabel("Share")
            .accessibilityIdentifier("selection-share")
            Spacer(minLength: 0)
            if let host = terminal.host {
                GlassCircle("Copy Mode", systemImage: "text.viewfinder") {
                    fleet.panel = .copyMode(host.id, terminal.id)
                }
                .accessibilityIdentifier("selection-copy-mode")
            }
            GlassCircle("Clear Selection", systemImage: "xmark") { terminal.selection = nil }
                .accessibilityIdentifier("selection-clear")
        }
    }

    private func named(_ name: LocalizedStringKey, symbol: String, inset: CGFloat) -> some View {
        HStack(spacing: 6) {
            Image(systemName: symbol)
            Text(name).lineLimit(1)
        }
        .font(.subheadline.weight(.semibold)).fixedSize()
        .padding(.horizontal, inset).frame(height: Measure.target).contentShape(.capsule)
        .glassEffect(.regular.interactive(), in: .capsule)
    }
}
