import MoonshipBridge
import SwiftUI
import UIKit

/// In the "…" of an answer: it is read aloud, or no more.
struct ChatAloudItems: View {
    let answer: ChatItem
    let feed: ChatFeed

    var body: some View {
        if let reading = feed.aloud, reading.item == answer.id {
            if reading.isPaused {
                Button("Resume Reading", systemImage: "play") { reading.goOn() }
                    .accessibilityIdentifier("chat-aloud-resume")
            }
            Button("Stop Reading", systemImage: "stop") { reading.end() }.accessibilityIdentifier("chat-aloud-end")
        } else {
            Button("Read Aloud", systemImage: "speaker.wave.2") { feed.readAloud(answer) }
                .accessibilityIdentifier("chat-aloud-read")
        }
    }
}

/// Over the field while an answer is read aloud, the lowest line there, so that no button of it moves; and for a
/// moment that it could not be.
struct ChatAloudLine: View {
    let feed: ChatFeed

    var body: some View {
        if let reading = feed.aloud {
            ChatAloudBar(reading: reading)
        } else if let why = feed.aloudFailed {
            NoticeLine(Text(why.words), undo: nil)
                .accessibilityIdentifier("chat-aloud-failed")
                .task {
                    try? await Task.sleep(for: NoticeLine.shown)
                    if !Task.isCancelled { feed.aloudFailed = nil }
                }
        }
    }
}

/// Pause or go on, what it does, how fast, and stop.
private struct ChatAloudBar: View {
    let reading: AloudReading
    @Environment(\.scenePhase) private var phase

    var body: some View {
        HStack(spacing: 4) {
            button(
                reading.isPaused ? "play.fill" : "pause.fill", reading.isPaused ? "Resume Reading" : "Pause Reading",
                "chat-aloud-pause"
            ) {
                if reading.isPaused { reading.goOn() } else { reading.pause() }
            }
            Group {
                if reading.apart {
                    Button {
                        reading.back()
                    } label: {
                        Label("Go to Current Line", systemImage: "arrow.up.and.down.text.horizontal")
                            .fontWeight(.semibold).foregroundStyle(Brand.blue).frame(minHeight: Measure.target)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("chat-aloud-line")
                } else {
                    Text(reading.isPaused ? "Paused" : reading.prepares ? "Preparing to read…" : "Reading aloud")
                        .foregroundStyle(Ink.secondary)
                }
            }
            .font(.subheadline).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
            Menu {
                Picker(
                    "Reading Speed",
                    selection: Binding(
                        get: { reading.rate },
                        set: {
                            Preferences.shared.aloudRate = $0
                            reading.reads(at: $0)
                        })
                ) {
                    ForEach(AloudReading.rates, id: \.self) { Text(verbatim: Self.said($0)).tag($0) }
                }
            } label: {
                Text(verbatim: Self.said(reading.rate)).font(.subheadline.weight(.semibold)).monospacedDigit()
                    .frame(minWidth: Measure.target, minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).fixedSize()
            .accessibilityLabel(Text("Reading Speed")).accessibilityValue(Text(verbatim: Self.said(reading.rate)))
            .accessibilityIdentifier("chat-aloud-rate")
            button("xmark", "Stop Reading", "chat-aloud-stop") { reading.end() }
        }
        .padding(.horizontal, 4)
        .glassEffect(.regular, in: .rect(cornerRadius: Measure.target / 2))
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-aloud-bar")
        .onAppear { reading.isSeen(true) }
        .onDisappear { reading.isSeen(false) }
        .onChange(of: phase == .background) { if $1 { reading.pause() } }
    }

    /// "0.75×", as the device writes it.
    static func said(_ rate: Double) -> String { rate.formatted() + "×" }

    private func button(
        _ symbol: String, _ name: LocalizedStringKey, _ id: String, press: @escaping () -> Void
    ) -> some View {
        Button(action: press) {
            Image(systemName: symbol).font(.body.weight(.medium)).frame(width: 40, height: Measure.target)
                .contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityLabel(Text(name)).accessibilityIdentifier(id)
    }
}

extension ChatPieceView {
    /// Where the letter with this number of its text is on the screen: a formula that is drawn is one there.
    func shown(_ written: Int) -> Int {
        guard !drawn.isEmpty else { return written }
        var (at, left) = (0, written)
        for long in longs {
            guard left >= long else { return at }
            left -= long
            at += 1
        }
        return at
    }

    /// And the other way about.
    func written(_ shown: Int) -> Int { drawn.isEmpty ? shown : longs.prefix(shown).reduce(0, +) }

    /// How many letters each one on the screen stands for.
    private var longs: [Int] {
        var next = 0
        return words.utf16.map { unit in
            guard unit == 0xfffc, drawn.indices.contains(next) else { return 1 }
            next += 1
            return drawn[next - 1].utf16.count
        }
    }
}

extension [MarkdownBlock] {
    /// The words of the text at this path (`ChatPiece`); none of code.
    func spans(at path: ArraySlice<Int>) -> [MarkdownSpan] {
        guard let first = path.first, indices.contains(first) else { return [] }
        let rest = path.dropFirst()
        switch self[first] {
        case .paragraph(let spans), .heading(_, let spans): return spans
        case .quote(let inside), .callout(_, let inside): return inside.spans(at: rest)
        case .folded(let title, _, let inside):
            return rest.first == 0 ? title : inside.spans(at: rest.dropFirst())
        case .notes(let notes):
            guard let note = rest.first, notes.indices.contains(note) else { return [] }
            return notes[note].blocks.spans(at: rest.dropFirst())
        case .list(_, _, let items):
            guard let item = rest.first, items.indices.contains(item) else { return [] }
            return items[item].blocks.spans(at: rest.dropFirst())
        case .table(_, let head, let rows):
            guard let row = rest.first, let cell = rest.dropFirst().first, (0...rows.count).contains(row) else {
                return []
            }
            let cells = row == 0 ? head : rows[row - 1]
            return cells.indices.contains(cell) ? cells[cell] : []
        case .code, .formula, .rule, .page, .pictures: return []
        }
    }
}

/// Lies under the rows of a chat and lights what is read aloud: its block faintly, the word more strongly. The
/// list goes along with it, but never against who scrolls.
final class ChatAloudLight: UIView {
    /// So long the view is the person's after they moved it.
    private static let rest: Duration = .seconds(3)

    /// Where a row is, and how high.
    var place: (_ row: String) -> (y: CGFloat, high: CGFloat)? = { _ in nil }
    /// Brings the list there.
    var goes: (_ y: CGFloat) -> Void = { _ in }
    /// The files that a press on their name opens.
    var files: () -> CodeFiles? = { nil }
    private let marks: ChatMarks
    private let feed: ChatFeed
    private unowned let list: ChatCollectionView
    private let block = CAShapeLayer(), word = CAShapeLayer()
    /// Over what has a ground of its own, as code has.
    private let over = CAShapeLayer()
    private let front = UIView()
    private var queued = false
    private var stopped = false

    init(_ marks: ChatMarks, _ feed: ChatFeed, under list: ChatCollectionView) {
        (self.marks, self.feed, self.list) = (marks, feed, list)
        super.init(frame: .zero)
        for one in [self, front] {
            one.isUserInteractionEnabled = false
            one.isAccessibilityElement = false
            one.accessibilityElementsHidden = true
            list.addSubview(one)
        }
        layer.zPosition = -1
        front.layer.zPosition = 1
        layer.addSublayer(block)
        layer.addSublayer(word)
        front.layer.addSublayer(over)
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (self: Self, _: UITraitCollection) in self.draw() }
        observe()
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func stop() { stopped = true }

    private var reading: AloudReading? { feed.aloud }

    private func observe() {
        guard !stopped else { return }
        withObservationTracking {
            let reading = feed.aloud
            _ = reading?.light
            _ = reading?.apart
        } onChange: { [weak self] in
            Task { @MainActor in self?.observe() }
        }
        // Its texts tell where their letters are for as long as it is read.
        if marks.aloud != reading?.item { marks.aloud = reading?.item }
        draw()
        goAlong()
    }

    /// The texts moved, came or went.
    func moved() {
        guard reading != nil, !queued else { return }
        queued = true
        DispatchQueue.main.async { [weak self] in
            self?.queued = false
            self?.draw()
            self?.goAlong()
        }
    }

    // MARK: What is lit

    private func view(_ path: [Int]) -> ChatPieceView? {
        reading.flatMap { marks.views[.init(row: $0.item, path: path)] }.flatMap { $0.window == nil ? nil : $0 }
    }

    private func rects(_ place: AloudPlace) -> [CGRect] {
        guard let view = view(place.path) else { return [] }
        let count = view.words.utf16.count
        let from = min(view.shown(place.from), count)
        let to = min(max(from, view.shown(place.to)), count)
        guard from < to else { return [] }
        let seen = view.convert(view.inSight, to: self)
        return view.rects(from..<to, on: false).map { view.convert($0, to: self).intersection(seen) }.filter {
            !$0.isEmpty
        }
    }

    private func draw() {
        let (ground, words, front) = (CGMutablePath(), CGMutablePath(), CGMutablePath())
        if let light = reading?.light {
            let own = light.block.compactMap(view).map { $0.convert($0.inSight, to: self) }.filter { !$0.isNull }
            if let first = own.first {
                let all = own.reduce(first) { $0.union($1) }.insetBy(dx: -6, dy: -3)
                ground.addRoundedRect(in: all, cornerWidth: min(6, all.width / 2), cornerHeight: min(6, all.height / 2))
            }
            let blocks = feed.item(reading?.item ?? "").map(feed.read.blocks) ?? []
            for place in light.places {
                let isCode = blocks.spans(at: place.path[...]).isEmpty
                for rect in rects(place) { (isCode ? front : words).addRect(rect) }
            }
        }
        let isDark = traitCollection.userInterfaceStyle == .dark
        let tint = UIColor(Brand.blue).resolvedColor(with: traitCollection)
        // A sentence is lit less than a word is.
        let strong: CGFloat = (isDark ? 0.55 : 0.32) * (reading?.light?.isWord == true ? 1 : 0.5)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        (block.path, word.path, over.path) = (ground, words, front)
        block.fillColor = tint.withAlphaComponent(isDark ? 0.22 : 0.09).cgColor
        word.fillColor = tint.withAlphaComponent(strong).cgColor
        over.fillColor = tint.withAlphaComponent(isDark ? 0.22 : 0.16).cgColor
        CATransaction.commit()
    }

    // MARK: The list goes along

    /// Somebody moved the list: it is theirs for a while, and for as long as what is read is out of sight.
    func scrolled() { reading?.rests = .now + Self.rest }

    /// What is read stays between a fifth and four fifths of the height, and comes to two fifths from outside.
    func goAlong() {
        guard !stopped, let reading, let first = reading.light?.places.first, !list.isTracking, !list.isDecelerating,
            !marks.stands
        else { return }
        let sight = list.bounds.inset(by: list.adjustedContentInset)
        guard sight.height > 0 else { return }
        let line = rects(first).first
        let isSeen = line.map { $0.midY > sight.minY && $0.midY < sight.maxY } == true
        if reading.rests > .now {
            if reading.apart == isSeen { reading.apart = !isSeen }
            return
        }
        if reading.apart {
            if isSeen { reading.apart = false }
            return
        }
        if let line {
            let part = (line.midY - sight.minY) / sight.height
            if part < 0.2 || part > 0.8 { goes(line.midY - list.adjustedContentInset.top - sight.height * 0.4) }
        } else if let row = place(reading.item), row.y >= sight.maxY || row.y + row.high <= sight.minY {
            // Its row is not there: once that is, so is the line.
            goes(row.y - list.adjustedContentInset.top - sight.height * 0.4)
        }
    }

    /// A press on a word of what is read, which goes on from there. One that meets a link is that one's.
    func pressed(at point: CGPoint) -> Bool {
        guard let reading,
            let view = marks.views.values.first(where: {
                $0.key.row == reading.item && $0.convert($0.inSight, to: list).insetBy(dx: -4, dy: -2).contains(point)
            }), let near = marks.word(at: .init(key: view.key, offset: view.offset(at: list.convert(point, to: view))))
        else { return false }
        let at = view.written(near.first.offset)
        return !leads(view.key.path, at, in: reading.item) && reading.press(view.key.path, at)
    }

    private func leads(_ path: [Int], _ offset: Int, in id: String) -> Bool {
        guard let item = feed.item(id) else { return false }
        let files = files()
        var left = offset
        for span in feed.linked.linked(feed.read.blocks(item), of: id, in: files).spans(at: path[...]) {
            let long = span.text.utf16.count
            if left < long { return span.link?.isEmpty == false || span.code && files?.file(span.text) != nil }
            left -= long
        }
        return false
    }
}
