import MoonshipBridge
import SwiftUI

/// A change as a step shows it: whole, each line in the colours of its file with its number and its sign, a long
/// one on as many rows as it needs, and stronger what changed within it. What is longer than most of them is
/// read on the page of its file.
struct ChatDiff: View {
    let item: ChatItem
    let host: Computer
    let terminal: Terminal
    /// So many lines stand in the chat.
    static let most = 400
    static let inset: CGFloat = 10
    @Environment(Fleet.self) private var fleet
    @Environment(\.chatWidth) private var width
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var size = ChatType.output
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    /// How many letters of code have room in what `room` a step's plane has.
    static func letters(_ room: CGFloat, size: CGFloat) -> Int {
        max(12, Int((room - 2 * inset) / UIFont.monospacedSystemFont(ofSize: size, weight: .regular).advance))
    }

    var body: some View {
        let diff = item["diff"]?.string ?? ""
        let room = min(width > 0 ? width - 2 * Measure.edge : 340, measure) - (item["in"] == nil ? 0 : mark + ChatType.gap)
        // At the largest sizes a line needs the whole width.
        let change = ChatChangedRows.of(diff, letters: Self.letters(room, size: size), numbered: !type.isAccessibilitySize)
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(change.files.enumerated()), id: \.offset) { at, file in
                ChatFileName(file: file.file, copies: at == 0 ? ("Copy Change", ChatChangedRows.copied(diff)) : nil)
                if file.places.isEmpty { Text("No lines changed").chatFont(size: ChatType.small).foregroundStyle(Ink.secondary).padding(.horizontal, Self.inset) }
                ChatNumberedLines(places: file.places, room: room)
            }
            if change.more > 0 || (item["cut"]?.int ?? 0) > 0 {
                Button(change.more > 0 ? ChatAsk.moreLines(change.more) : String(localized: "The Rest Is in Changes")) {
                    let all = host.changes(by: item, from: terminal.folder(of: terminal.chatFeed()), in: terminal)
                    fleet.open(all.page, of: terminal.id, on: host, in: all.repository)
                }
                .chatFont(size: 13).padding(.horizontal, Self.inset).frame(minHeight: 40)
                .accessibilityIdentifier("chat-more-lines-" + item.id)
            }
        }
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .clipShape(.rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-change-" + item.id)
    }
}

/// Lines of a file in rows for this width, each place of it after a thin line that says that some are left out.
struct ChatNumberedLines: View {
    let places: [ChatChangedRows.Place]
    let room: CGFloat
    /// What a press on a line does, with its number.
    var press: ((Int) -> Void)?
    @Environment(\.chatLights) private var lights
    @Environment(\.displayScale) private var screen

    var body: some View {
        ForEach(Array(places.enumerated()), id: \.offset) { at, place in
            if at > 0 {
                Rectangle().fill(Plane.line).frame(height: 1 / max(1, screen)).frame(height: 11)
                    .accessibilityElement().accessibilityLabel(Text("Lines not shown"))
            }
            if !place.name.isEmpty {
                Text(verbatim: place.name).chatFont(size: 11, design: .monospaced).foregroundStyle(Ink.secondary)
                    .lineLimit(1).padding(.horizontal, ChatDiff.inset).padding(.bottom, 4)
            }
            VStack(alignment: .leading, spacing: ChatChangedGround.between) {
                ForEach(place.parts) { part in
                    Text(part.words.lit(lights))
                        .chatFont(size: ChatType.output, design: .monospaced).lineSpacing(ChatChangedGround.between)
                        .textRenderer(ChatChangedGround(kinds: part.kinds, width: room, inset: ChatDiff.inset))
                        // Its rows are made for this width: nothing of them breaks again.
                        .fixedSize().frame(maxWidth: .infinity, alignment: .leading)
                        // Read aloud it is as wide as its plane, and not as what is drawn beside the words.
                        .accessibilityHidden(true)
                        .overlay {
                            Color.clear.accessibilityElement().accessibilityLabel(Text(verbatim: part.said))
                                .accessibilityAddTraits(.isStaticText)
                        }
                        .background { if part.said.has(lights) { ChatStepMark(step: ChatStepMark.words) } }
                        .modifier(ChatLinePress(numbers: part.numbers, press: press))
                }
            }
            .padding(.horizontal, ChatDiff.inset).padding(.vertical, ChatChangedGround.between / 2)
        }
    }
}

/// A press on one of several rows of lines, all of them as high.
private struct ChatLinePress: ViewModifier {
    /// Of each row the number of its line.
    let numbers: [Int?]
    let press: ((Int) -> Void)?
    @State private var height: CGFloat = 0

    func body(content: Content) -> some View {
        if let press, !numbers.isEmpty {
            content.contentShape(.rect)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
                .onTapGesture(coordinateSpace: .local) { at in
                    let row = Int(at.y / max(1, height / CGFloat(numbers.count)))
                    if let line = numbers[min(max(0, row), numbers.count - 1)] { press(line) }
                }
        } else {
            content
        }
    }
}

/// The file whose lines follow: a press opens it, where it is still there. `aside`: which of its lines they are;
/// `copies`: what a press puts on the clipboard, and its name.
struct ChatFileName: View {
    let file: ChatChanged.File
    /// Where in the file a press leads, where that is not its beginning.
    var line: Int?
    var aside: String?
    let copies: (name: LocalizedStringKey, words: String)?
    @Environment(\.codeFiles) private var files
    @Environment(\.openURL) private var open

    var body: some View {
        HStack(spacing: 6) {
            if let was = file.was {
                Text(verbatim: ReviewSource.visible(was)).strikethrough().foregroundStyle(Ink.tertiary).lineLimit(1)
                    .truncationMode(.head)
                Image(systemName: "arrow.forward").chatFont(size: 10).foregroundStyle(Ink.tertiary).accessibilityHidden(true)
            }
            let link = ChatLink(path: file.path, line: line)
            let name = Text(verbatim: ReviewSource.visible(file.path)).lineLimit(1).truncationMode(.head)
            if !file.isGone, !file.path.isEmpty, files?.holds(link) == true, let url = link.url {
                Button {
                    open(url)
                } label: {
                    name.padding(.vertical, 14).contentShape(.rect)
                }
                .buttonStyle(.plain).padding(.vertical, -14).accessibilityHint(Text("Opens the file"))
                .accessibilityIdentifier("chat-change-file")
            } else {
                name.foregroundStyle(Ink.secondary)
            }
            Spacer(minLength: 8)
            if let aside { Text(verbatim: aside).monospacedDigit().foregroundStyle(Ink.secondary).lineLimit(1).fixedSize() }
            if let copies { ChatCopyButton(name: copies.name, words: copies.words).padding(.vertical, -14).padding(.trailing, -14) }
        }
        .font(.caption.weight(.medium))
        .padding(.horizontal, ChatDiff.inset).frame(minHeight: 32)
    }
}

/// Lays under each row of a change the ground of what it is, from side to side.
struct ChatChangedGround: TextRenderer {
    let kinds: [ChatChanged.Line.Kind]
    let width, inset: CGFloat
    /// Between two rows, over the font's own.
    static let between: CGFloat = 3

    var displayPadding: EdgeInsets { EdgeInsets(top: Self.between, leading: inset, bottom: Self.between, trailing: width) }

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        let rows = layout.map(\.typographicBounds.rect)
        var at = 0
        while at < rows.count {
            let kind = kinds.indices.contains(at) ? kinds[at] : .same
            // Those that follow one another have one ground.
            var last = at
            while last + 1 < rows.count, kinds.indices.contains(last + 1), kinds[last + 1] == kind { last += 1 }
            if kind != .same {
                let top = at == 0 ? rows[at].minY - Self.between / 2 : (rows[at - 1].maxY + rows[at].minY) / 2
                let bottom = last == rows.count - 1 ? rows[last].maxY + Self.between / 2 : (rows[last].maxY + rows[last + 1].minY) / 2
                context.fill(
                    Path(CGRect(x: -inset, y: top, width: width, height: bottom - top)),
                    with: .color((kind == .added ? Ink.added : Ink.removed).opacity(0.12)))
            }
            at = last + 1
        }
        for line in layout { context.draw(line) }
    }
}

/// A change in rows for one width, read and coloured once: it is measured before it is shown.
@MainActor final class ChatChangedRows {
    /// Rows that are drawn as one text. A long place has several.
    struct Part: Identifiable {
        let id: Int
        var words = AttributedString()
        var kinds = [ChatChanged.Line.Kind]()
        /// Of each the number of its line.
        var numbers = [Int?]()
        /// What VoiceOver reads of them.
        var said = ""
    }
    struct Place { let name: String; let parts: [Part] }
    struct File { let file: ChatChanged.File; let places: [Place] }

    let files: [File]
    /// How many lines are not among them.
    let more: Int

    private static let known: NSCache<NSString, ChatChangedRows> = {
        let known = NSCache<NSString, ChatChangedRows>()
        known.countLimit = 40
        return known
    }()

    static func of(_ diff: String, letters: Int, numbered: Bool) -> ChatChangedRows {
        let key = "\(letters)\(numbered)\u{0}\(diff)" as NSString
        if let read = known.object(forKey: key) { return read }
        let read = ChatChangedRows(ChatChanged(diff, most: ChatDiff.most), letters: letters, numbered: numbered)
        known.setObject(read, forKey: key)
        return read
    }

    /// Lines of a file as they stand in it, from the one with the number `first` on.
    static func of(_ text: String, first: Int, file: String, letters: Int, numbered: Bool) -> ChatChangedRows {
        let key = "\(letters)\(numbered)\(first)\u{0}\(file)\u{0}\(text)" as NSString
        if let read = known.object(forKey: key) { return read }
        let read = ChatChangedRows(ChatChanged(read: text, first: first, of: file), letters: letters, numbered: numbered, signed: false)
        known.setObject(read, forKey: key)
        return read
    }

    /// Its lines with their signs, as they are copied.
    static func copied(_ diff: String) -> String {
        ChatChange.lines(diff).filter { !$0.heads && $0.kind != .note }.map(\.words).joined(separator: "\n")
    }

    /// So many rows are one text at most.
    private static let rows = 40

    private init(_ change: ChatChanged, letters: Int, numbered: Bool, signed: Bool = true) {
        let highest = change.files.flatMap(\.places).flatMap(\.lines).compactMap(\.number).max()
        let digits = numbered ? highest.map { max(2, String($0).count) } ?? 0 : 0
        more = max(0, change.count - ChatDiff.most)
        let gutter = Gutter(digits: digits, signed: signed)
        files = change.files.map { file in
            let reader = CodeWords(ChatCode.kind("", file: file.path))
            return File(file: file, places: file.places.map { Place(name: $0.name, parts: Self.parts($0.lines, reader, letters, gutter)) })
        }
    }

    /// What stands before a line's words: its number, of so many digits, and its sign.
    private struct Gutter {
        let digits: Int
        let signed: Bool
        var letters: Int { (digits > 0 ? digits + 1 : 0) + (signed ? 2 : digits > 0 ? 1 : 0) }

        /// Blanks before what a line goes on with, which stands further in.
        func words(_ line: ChatChanged.Line, first: Bool) -> AttributedString {
            guard first else { return AttributedString(String(repeating: " ", count: letters + 2)) }
            var words = AttributedString()
            if digits > 0 {
                let number = line.number.map(String.init) ?? ""
                words = AttributedString(String(repeating: " ", count: max(0, digits - number.count)) + number + (signed ? " " : "  "))
                words.foregroundColor = Ink.tertiary
            }
            guard signed else { return words }
            var sign = AttributedString(line.kind == .added ? "+ " : line.kind == .removed ? "− " : "  ")
            if line.kind != .same { sign.foregroundColor = line.kind == .added ? Ink.added : Ink.removed }
            return words + sign
        }
    }

    private static func parts(_ lines: [ChatChanged.Line], _ reader: CodeWords?, _ letters: Int, _ gutter: Gutter) -> [Part] {
        let tones = reader.map { Self.tones(lines, $0) }
        var parts = [Part(id: 0)]
        var said: ChatChanged.Line.Kind?
        for (n, line) in lines.enumerated() {
            for (k, row) in ChatChanged.rows(line.text, letters: letters - gutter.letters).enumerated() {
                if parts[parts.count - 1].kinds.count >= Self.rows {
                    parts.append(Part(id: parts.count))
                    said = nil
                }
                let at = parts.count - 1
                if !parts[at].kinds.isEmpty { parts[at].words += AttributedString("\n") }
                parts[at].kinds.append(line.kind)
                parts[at].numbers.append(line.number)
                parts[at].words += gutter.words(line, first: k == 0)
                parts[at].words += painted(line, row, tones?[n] ?? [])
                if k == 0 {
                    if line.kind != said {
                        if line.kind == .added { parts[at].said += String(localized: "Added") + ": " }
                        if line.kind == .removed { parts[at].said += String(localized: "Removed") + ": " }
                        said = line.kind
                    }
                    parts[at].said += line.text + "\n"
                }
            }
        }
        return parts
    }

    /// A row of a line in its colours, on a stronger ground what changed within it.
    private static func painted(_ line: ChatChanged.Line, _ row: Range<Int>, _ tones: [CodeWords.Run]) -> AttributedString {
        let bytes = line.text.utf8
        var words = AttributedString()
        var cuts = [row.lowerBound, row.upperBound]
        for tone in tones where tone.range.overlaps(row) { cuts += [tone.range.lowerBound, tone.range.upperBound] }
        if let part = line.part { cuts += [part.lowerBound, part.upperBound] }
        cuts = Set(cuts.filter { row.contains($0) || $0 == row.upperBound }).sorted()
        for (from, to) in zip(cuts, cuts.dropFirst()) {
            let start = bytes.index(bytes.startIndex, offsetBy: from)
            var piece = AttributedString(line.text[start..<bytes.index(start, offsetBy: to - from)])
            if let tone = tones.first(where: { $0.range.contains(from) })?.tone { piece.foregroundColor = CodeInk.color(tone) }
            if line.part?.contains(from) == true {
                piece.backgroundColor = (line.kind == .added ? Ink.added : Ink.removed).opacity(0.28)
            }
            words += piece
        }
        return words
    }

    /// The colours of each line, read in all of its own side: what a line before it began goes on in it.
    private static func tones(_ lines: [ChatChanged.Line], _ reader: CodeWords) -> [[CodeWords.Run]] {
        var tones = [[CodeWords.Run]](repeating: [], count: lines.count)
        for side in [ChatChanged.Line.Kind.removed, .added] where side == .added || lines.contains(where: { $0.kind == side }) {
            let own = lines.indices.filter { lines[$0].kind == .same || lines[$0].kind == side }
            let runs = reader.runs(own.map { lines[$0].text }.joined(separator: "\n"))
            var (at, next) = (0, 0)
            for line in own {
                let end = at + lines[line].text.utf8.count
                while next < runs.count, runs[next].range.upperBound <= at { next += 1 }
                if side == .added || lines[line].kind == side {
                    tones[line] = runs[next...].prefix { $0.range.lowerBound < end }.map {
                        ((max(at, $0.range.lowerBound) - at)..<(min(end, $0.range.upperBound) - at), $0.tone)
                    }
                }
                at = end + 1
            }
        }
        return tones
    }
}
