import MoonshipBridge
import SwiftUI

/// What the blocks of a plan know of the notes on its lines.
struct PlanLines {
    /// The column that all of them stand in: the ground of a line with a note
    /// begins at its edge, however far in the line's words stand.
    static let column = "plan"

    let notes: [PlanNote]
    /// The first line of each of its blocks that holds no others, in order.
    let starts: [Int]
    /// The agent waits for an answer to it, and none is on its way.
    let takes: Bool
    /// A finger on a block of these lines, and what VoiceOver offers there.
    let press: @MainActor (ClosedRange<Int>) -> Void
    let add: @MainActor (ClosedRange<Int>) -> Void
    let edit: @MainActor (PlanNote) -> Void
    let delete: @MainActor (PlanNote) -> Void

    /// Those that stand under a block: a note stands under the one that its
    /// last line is in, and a blank line there belongs to what is over it.
    func under(_ lines: ClosedRange<Int>) -> [PlanNote] {
        PlanNote.ordered(notes).filter { note in
            (starts.last { $0 <= note.to } ?? starts.first) == lines.lowerBound
        }
    }

    static func starts(_ blocks: [MarkdownBlock], _ places: [MarkdownPlace]) -> [Int] {
        zip(blocks, places).flatMap { block, place in
            switch block {
            case .quote(let inside), .callout(_, let inside), .folded(_, _, let inside): starts(inside, place.blocks)
            case .notes(let notes): zip(notes, place.items).flatMap { starts($0.blocks, $1.blocks) }
            case .list(_, _, let items): zip(items, place.items).flatMap { starts($0.blocks, $1.blocks) }
            default: [place.from]
            }
        }
    }
}

extension EnvironmentValues {
    /// The plan that the blocks are of.
    @Entry var planLines: PlanLines?
}

/// A plan in the conversation. While the agent waits for an answer to it, a
/// press on a block writes a note on its lines, which stands under them.
struct ChatPlan: View {
    let item: ChatItem
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet
    @Environment(\.codeFiles) private var files

    var body: some View {
        let read = ChatMarkdown.placed(item.text, open: item.open)
        let takes = !item.open && feed.noted(item.id) != nil
        // A plan is full of files' names: while it takes notes a finger on
        // one is for a note on its line.
        let files = takes ? nil : files
        let blocks = feed.linked.linked(read.blocks, of: item.id, in: files)
        let notes = feed.writing.plans.notes(on: item.id)
        let long = ChatPlanFoot.isLong(item) && notes.isEmpty
        let folded = long && !ChatPlanFoot.isOpen(item, feed)
        let shown = folded ? ChatPlanFoot.beginning(read.places) : blocks.count
        VStack(alignment: .leading, spacing: 4) {
            ChatMarkdownView(blocks: Array(blocks.prefix(shown)), said: feed.agentName, places: Array(read.places.prefix(shown)))
                .environment(\.codeFiles, files)
                .environment(
                    \.planLines,
                    PlanLines(
                        notes: feed.writing.plans.notes(on: item.id), starts: PlanLines.starts(read.blocks, read.places),
                        takes: takes,
                        press: press, add: { feed.note(on: $0, of: item) },
                        edit: { feed.editNote($0.id) },
                        delete: { fleet.delete($0, of: feed, in: terminal) }))
            ChatPlanFoot(item: item, feed: feed, long: long)
        }
    }

    /// While something is written in the field, a finger on the plan puts the
    /// keyboard away, as anywhere in the chat, and no more.
    func press(_ lines: ClosedRange<Int>) {
        guard terminal.chatKeyboard == nil else {
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
            return
        }
        feed.note(on: lines, of: item)
    }
}

extension Fleet {
    /// Deletes a note on a plan, with the way to have it back.
    func delete(_ note: PlanNote, of feed: ChatFeed, in terminal: Terminal) {
        say(String(localized: "The note was removed."), in: terminal, undo: feed.deleteNote(note.id))
    }
}

/// A block of a plan: lines with a note stand on a ground of blue, the note
/// under them.
struct PlanBlock<Block: View>: View {
    let lines: ClosedRange<Int>
    @ViewBuilder let block: Block
    @Environment(\.planLines) private var plan

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            block.frame(maxWidth: .infinity, alignment: .leading)
                .background {
                    if plan?.notes.contains(where: { $0.span.overlaps(lines) }) == true {
                        // Over the whole row, a list's mark with it.
                        GeometryReader { block in
                            RoundedRectangle(cornerRadius: 8).fill(Brand.blue.opacity(0.13))
                                .padding(.leading, -block.frame(in: .named(PlanLines.column)).minX - 8)
                                .padding(.trailing, -8).padding(.vertical, -3)
                        }
                    }
                }
                .contentShape(.rect)
                .gesture(TapGesture().onEnded { plan?.press(lines) }, isEnabled: plan?.takes == true)
                .accessibilityActions {
                    if plan?.takes == true { Button("Add Note") { plan?.add(lines) } }
                }
            if let plan {
                ForEach(plan.under(lines)) { PlanNoteCard(note: $0, plan: plan) }
            }
        }
    }
}

/// What was written on lines of a plan, under them: which, what became of it,
/// and its words.
struct PlanNoteCard: View {
    let note: PlanNote
    let plan: PlanLines

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if note.waits && plan.takes {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 0) {
                        state.fixedSize()
                        Spacer(minLength: 12)
                        buttons.padding(.vertical, -13)
                    }
                    VStack(alignment: .leading, spacing: 0) {
                        state
                        buttons.padding(.vertical, -6)
                    }
                }
            } else {
                state
            }
            Text(verbatim: note.text).font(.subheadline).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Plane.line) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("plan-note")
    }

    private var state: some View {
        Text(verbatim: Self.state(note)).font(.footnote).foregroundStyle(Ink.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    private var buttons: some View {
        HStack(spacing: 16) {
            button("Edit", id: "plan-note-edit") { plan.edit(note) }
            button("Delete", id: "plan-note-delete") { plan.delete(note) }
        }
    }

    private func button(_ name: LocalizedStringKey, id: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(name).font(.footnote.weight(.medium)).foregroundStyle(Ink.secondary).fixedSize()
                .frame(minHeight: Measure.target).contentShape(.rect.inset(by: -8))
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }

    /// "Your note · line 4 · not sent".
    static func state(_ note: PlanNote) -> String {
        let lines =
            note.from == note.to
            ? String(localized: "line \(String(note.from))")
            : String(localized: "lines \(String(note.from))–\(String(note.to))")
        let fate =
            switch note.fate {
            case .waits: String(localized: "not sent")
            case .sent(let date): String(localized: "sent \(time(date))")
            case .moved: String(localized: "moved to the field")
            }
        return [String(localized: "Your note"), lines, fate].joined(separator: " · ")
    }

    /// The hour today, and the day before that.
    private static func time(_ date: Date) -> String {
        Calendar.current.isDateInToday(date)
            ? date.formatted(date: .omitted, time: .shortened)
            : date.formatted(.dateTime.day().month(.abbreviated))
    }
}

/// A note on lines of a plan: the lines of what was pressed to choose from,
/// and the note's words at the foot. Its check keeps the note, and so does
/// putting the sheet down; its cross puts away what was typed.
struct PlanNoteSheet: View {
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @FocusState private var typing: Bool
    /// As it was last: the sheet shows it still as it goes.
    @State private var last: PlanNote?
    @State private var source = [String]()
    /// The lines there are to choose from.
    @State private var around = 1...1
    @State private var issue: String?

    private var kept: Bool { last.map { feed.writing.plans.keeps($0.id) } ?? false }

    var body: some View {
        NavigationStack {
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(around, id: \.self) { line in row(line).id(line) }
                    }
                    .padding(.vertical, Measure.gap)
                }
                .scrollBounceBehavior(.basedOnSize)
                .safeAreaInset(edge: .bottom, spacing: 0) { field }
                .task {
                    // Over the keyboard, once that is up.
                    try? await Task.sleep(for: .milliseconds(420))
                    show(in: reader)
                }
                // And again as the room gets another: on a phone on its side
                // the keyboard and the field leave hardly more than a line.
                .onScrollGeometryChange(for: CGFloat.self) {
                    $0.containerSize.height - $0.contentInsets.bottom
                } action: { _, _ in
                    show(in: reader)
                }
            }
            .background(theme.raisedSheet)
            .navigationTitle(last.map(Self.title) ?? Text(verbatim: "")).navigationBarTitleDisplayMode(.inline)
            .closesSheet { feed.leaveNote() }
            .toolbar {
                if kept, let last {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Delete", systemImage: "trash") { fleet.delete(last, of: feed, in: terminal) }
                            .accessibilityIdentifier("plan-note-remove")
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .sheetGround(theme.raisedSheet)
        .tint(.primary)
        .onChange(of: feed.noting, initial: true) { _, note in
            guard let note else { return }
            if note.id != last?.id { read(note) }
            last = note
        }
        .onAppear { typing = true }
        .onDisappear {
            // Another view of the chat shows it on where a Duo folds or opens.
            if feed.sheet != .note, !feed.keepNote() { feed.leaveNote() }
        }
    }

    /// Brings the line it is on into sight.
    private func show(in reader: ScrollViewProxy) {
        if let last { withAnimation(.snappy) { reader.scrollTo(last.from) } }
    }

    static func title(_ note: PlanNote) -> Text {
        note.from == note.to
            ? Text("Line \(String(note.from))") : Text("Lines \(String(note.from))–\(String(note.to))")
    }

    /// Those of the blocks it is on: all steps of a list, a whole table.
    private func read(_ note: PlanNote) {
        let text = feed.items.first { $0.id == note.plan }?.text ?? ""
        source = ChatMarkdown.lines(text)
        around = Self.around(note.span, in: ChatMarkdown.placed(text).places)
    }

    static func around(_ lines: ClosedRange<Int>, in places: [MarkdownPlace]) -> ClosedRange<Int> {
        places.map(\.lines).filter { $0.overlaps(lines) }
            .reduce(lines) { min($0.lowerBound, $1.lowerBound)...max($0.upperBound, $1.upperBound) }
    }

    private func row(_ line: Int) -> some View {
        let words = source.indices.contains(line - 1) ? ChatVisible.text(source[line - 1]) : ""
        let chosen = last?.span.contains(line) == true
        return Button {
            choose(line)
        } label: {
            PlanLineRow(number: line, digits: String(around.upperBound).count, words: words, chosen: chosen)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: String(localized: "Line \(String(line))") + ", " + words))
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .accessibilityIdentifier("plan-line-\(line)")
    }

    /// From the one line that is chosen to another; and then anew.
    private func choose(_ line: Int) {
        guard var note = feed.noting else { return }
        let lines = Self.chosen(line, after: note.span)
        guard note.move(to: lines, of: source.joined(separator: "\n")) else {
            issue = String(localized: "Choose at most 400 lines for a note.")
            return
        }
        issue = nil
        feed.noting = note
    }

    static func chosen(_ line: Int, after lines: ClosedRange<Int>) -> ClosedRange<Int> {
        lines.count == 1 ? min(line, lines.lowerBound)...max(line, lines.lowerBound) : line...line
    }

    private var field: some View {
        FootField(
            Text("What should the agent know about this?"),
            text: Binding(
                get: { feed.noting?.text ?? last?.text ?? "" },
                set: {
                    issue = nil
                    feed.noting?.text = $0
                }),
            focused: $typing, symbol: "checkmark", name: kept ? Text("Save Note") : Text("Add Note"),
            fieldID: "plan-note-field", confirmID: "plan-note-save"
        ) {
            if !feed.keepNote() { issue = ChatFeed.tooMuch }
        } beside: {
            if let issue {
                Text(verbatim: issue).font(.footnote).foregroundStyle(Ink.failedText).padding(.horizontal, 4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityIdentifier("plan-note-issue")
                    // Whole at the largest text too: the field scrolls.
                    .layoutPriority(1)
            }
        }
    }
}

/// A line of a plan as it was written: its number and its words.
private struct PlanLineRow: View {
    let number: Int
    let digits: Int
    let words: String
    let chosen: Bool
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .footnote) private var digit: CGFloat = 8

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            // At the largest sizes the line needs the whole width.
            if !size.isAccessibilitySize {
                Text(verbatim: "\(number)").font(.footnote.monospacedDigit()).foregroundStyle(Ink.tertiary)
                    .lineLimit(1).frame(width: max(20, CGFloat(digits) * digit), alignment: .trailing)
            }
            Text(verbatim: words.isEmpty ? " " : words).font(.subheadline)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Measure.edge).padding(.vertical, 7).frame(minHeight: 36)
        .background(chosen ? Brand.blue.opacity(0.13) : .clear)
        .overlay(alignment: .leading) { if chosen { Rectangle().fill(Brand.blue).frame(width: 3) } }
        .contentShape(.rect)
    }
}
