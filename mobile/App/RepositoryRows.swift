import MoonshipBridge
import SwiftUI

/// The repositories of a row that has several, in its Changes: those with
/// changes first, each with its files under its name, then the others, a row
/// each. What is strong is the one the button at the foot takes.
struct RepositorySections: View {
    let host: Computer
    let terminal: Terminal
    let several: Repositories
    /// Opens a file in conflict as it is in its folder, where it can be.
    let open: (ChangesBook) -> ((String) -> Void)?

    var body: some View {
        let order = several.order
        ForEach(order.changed) { one in
            Section {
                heading(one, changed: true)
                if several.isOpen(one.id.key) { files(of: one) }
            }
        }
        Section {
            if several.calm { calm }
            ForEach(order.quiet) { heading($0, changed: false) }
            if order.folded > 0 { others(order.folded) }
        }
    }

    private func book(_ one: ProjectRepository) -> ChangesBook {
        host.projects.changes(in: one.id.key, of: several.row, on: host)
    }

    private func heading(_ one: ProjectRepository, changed: Bool) -> some View {
        let key = one.id.key
        let chosen = key == several.chosen
        // The branch on top of the page is not said once more.
        let beside = several.looks[several.chosen]?.branch
        let look = several.looks[key]
        let branch = look.flatMap { $0.branch.isEmpty || $0.branch == beside ? nil : Onward.plain($0.branch) }
        let doing = chosen ? nil : several.doing(in: key) ?? book(one).step?.words
        return RepositoryHeading(
            name: ReviewSource.visible(one.name), short: several.all.short(one), look: look, gone: one.isMissing,
            there: several.isThere(one), chosen: chosen, changed: changed, open: several.isOpen(key),
            calm: several.calm, branch: branch, doing: doing
        ) {
            withAnimation(.snappy) { several.press(key) }
        }
        .id(key)
        .listRowInsets(EdgeInsets())
        .listRowSeparator(.hidden)
        .accessibilityIdentifier("changes-repository-" + one.name)
    }

    @ViewBuilder private func files(of one: ProjectRepository) -> some View {
        let key = one.id.key
        let book = book(one)
        if let ship = book.ship {
            if let paused = ship.paused {
                ConflictRows(book: book, paused: paused, branch: ship.branch, open: open(book)) { path, how in
                    several.turn(to: key)
                    book.settle(path, how)
                }
            }
            FileRows(
                host: host, terminal: terminal, book: book, choice: book.choice, repository: one,
                taken: key == several.chosen
            ) { file in
                several.turn(to: key)
                book.press(file)
            }
        } else if let why = host.projects.troubles[key] {
            Text(verbatim: ChatWords.sentences(why)).font(.subheadline).foregroundStyle(Ink.failedText)
                .padding(.leading, ChangesRow.words - Measure.margin).listRowInsets(ChangesRow.insets)
        } else {
            // Room for them until they are read, so that they come into it.
            ForEach(0..<min(several.looks[key]?.files ?? 0, 30), id: \.self) { _ in
                Color.clear.frame(height: Measure.target).listRowInsets(EdgeInsets()).listRowSeparator(.hidden)
                    .accessibilityHidden(true)
            }
        }
    }

    /// Nothing changed in any of them.
    private var calm: some View {
        HStack(spacing: 12) {
            RowSign(symbol: "checkmark.circle")
            Text("No changes since the last commit.").foregroundStyle(Ink.secondary)
        }
        .frame(minHeight: Measure.target)
        .listRowInsets(EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
        .listRowSeparator(.hidden)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("changes-none")
    }

    /// Those with nothing to say, in one row that opens them.
    private func others(_ count: Int) -> some View {
        Button {
            withAnimation(.snappy) { several.showQuiet() }
        } label: {
            HStack(spacing: 12) {
                FoldSign(open: false)
                Text("\(count) more without changes").font(.subheadline).foregroundStyle(Ink.secondary)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Measure.margin).frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .listRowInsets(EdgeInsets())
        .listRowSeparator(.hidden)
        .accessibilityIdentifier("changes-more-repositories")
    }
}

/// Whether what is under a name is open, in the column of a row's sign.
private struct FoldSign: View {
    let open: Bool

    var body: some View {
        Image(systemName: open ? "chevron.down" : "chevron.right").font(.footnote.weight(.semibold))
            .foregroundStyle(WaySign.ink).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: ChangesRow.sign).accessibilityHidden(true)
    }
}

/// One repository by its name: how many files changed in it, its branch
/// where that is another than the chosen one's, and at its end what it waits
/// for, its pull request and its lines. A press chooses it. What has no room
/// goes, the least of it first; its name and a conflict stay.
struct RepositoryHeading: View {
    let name: String
    /// Its name where the whole one has no room.
    let short: String
    /// What waits there; nothing yet, and only the name is told.
    let look: RepositoryLook?
    /// Its folder is not there any more.
    let gone: Bool
    /// It can be chosen.
    let there: Bool
    let chosen: Bool
    /// It has something to commit: its files stand under it.
    let changed: Bool
    let open: Bool
    /// That nothing changed is said over all of them.
    var calm = false
    var branch: String?
    /// What is being done in it while another is chosen.
    var doing: String?
    let press: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Group {
            if there {
                Button(action: press) { row }.buttonStyle(.plain)
            } else {
                row
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
        .accessibilityValue(Text(verbatim: folds ? RepositoryWords.stands(open: open) : ""))
        .accessibilityAddTraits(there ? [.isButton, .isHeader] : .isHeader)
        .accessibilityAction { if there { press() } }
    }

    private var folds: Bool { (look?.files ?? 0) > 0 }

    private var row: some View {
        HStack(spacing: 12) {
            if folds { FoldSign(open: open) } else { Color.clear.frame(width: ChangesRow.sign, height: 1) }
            if size.isAccessibilitySize {
                stacked
                Spacer(minLength: 0)
            } else if let problem {
                // A sentence is never cut: where it has no room it goes under the name.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) { why(problem) }.fixedSize()
                    VStack(alignment: .leading, spacing: 2) { why(problem) }.padding(.vertical, 6)
                }
                Spacer(minLength: 0)
            } else {
                ViewThatFits(in: .horizontal) {
                    line(Fit())
                    line(Fit(short: true))
                    line(Fit(short: true, words: false))
                    line(Fit(short: true, words: false, branch: false))
                    line(Fit(short: true, words: false, branch: false, lines: false))
                    line(Fit(short: true, words: false, branch: false, lines: false, waits: false))
                }
            }
        }
        .padding(.horizontal, Measure.margin)
        .padding(.vertical, size.isAccessibilitySize ? 8 : 0)
        .frame(minHeight: Measure.target)
        // A name over its files stands apart from what is above it.
        .padding(.top, changed ? 12 : 0)
        .contentShape(.rect)
    }

    @ViewBuilder private func why(_ problem: String) -> some View {
        title(name).lineLimit(1).truncationMode(.middle)
        Text(verbatim: ChatWords.sentences(problem)).font(.subheadline).foregroundStyle(Ink.tertiary)
    }

    // MARK: Its parts

    /// What a line has room for.
    private struct Fit {
        /// The name is cut in its middle.
        var short = false
        /// "3 files", not only how many.
        var words = true
        var branch = true
        var lines = true
        /// What it waits for, where that holds nothing up.
        var waits = true
    }

    private func line(_ fit: Fit) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            title(fit.short ? short : name)
            if let beside = beside(fit.words) {
                Text(verbatim: beside).font(.subheadline).foregroundStyle(Ink.tertiary)
            }
            if fit.branch, let branch { mark("arrow.triangle.branch", branch).foregroundStyle(Ink.tertiary) }
            Spacer(minLength: 4)
            if let doing {
                working(doing)
            } else {
                if let waiting, waiting.held || fit.waits { waits(waiting) }
                if let pull { request(pull) }
                if fit.lines { counts }
            }
        }
        .lineLimit(1).truncationMode(.middle)
    }

    /// At the largest sizes each stands under the name.
    private var stacked: some View {
        VStack(alignment: .leading, spacing: 4) {
            title(name).lineLimit(2).truncationMode(.middle)
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) { said.fixedSize() }
                VStack(alignment: .leading, spacing: 4) { said }
            }
            if let doing {
                working(doing)
            } else {
                if let waiting { waits(waiting) }
                if let pull { request(pull) }
            }
            if let branch { mark("arrow.triangle.branch", branch).foregroundStyle(Ink.tertiary).lineLimit(2) }
        }
    }

    /// How much changed in it, in words and in lines.
    @ViewBuilder private var said: some View {
        if let beside = beside(true) { Text(verbatim: beside).font(.subheadline).foregroundStyle(Ink.tertiary) }
        if doing == nil { counts }
    }

    private func title(_ name: String) -> some View {
        Text(verbatim: name).font(.body.weight(.semibold))
            .foregroundStyle(chosen ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
    }

    private func mark(_ symbol: String, _ words: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 3) {
            Image(systemName: symbol).imageScale(.small)
            Text(verbatim: words)
        }
        .font(.subheadline)
    }

    private func request(_ pull: PullNote) -> some View {
        mark(pull.state == "merged" ? "arrow.triangle.merge" : "arrow.triangle.pull", "#\(pull.number)")
            .monospacedDigit().foregroundStyle(PullMark.ink(pull)).fixedSize()
    }

    private func waits(_ waiting: RepositoryWords.Waiting) -> some View {
        Text(verbatim: waiting.words).font(.subheadline).foregroundStyle(waiting.ink)
    }

    private func working(_ words: String) -> some View {
        HStack(spacing: 6) {
            ProgressView().controlSize(.mini)
            Text(verbatim: words).font(.subheadline).foregroundStyle(Ink.secondary)
        }
    }

    @ViewBuilder private var counts: some View {
        if let look, look.complete { LineCounts(added: look.added, removed: look.removed) }
    }

    // MARK: What it says

    private var waiting: RepositoryWords.Waiting? { there ? look.flatMap(RepositoryWords.waiting) : nil }
    private var pull: PullNote? { there ? look?.pull : nil }

    /// Why nothing can be done in it, how many files changed, or that none did.
    private func beside(_ words: Bool) -> String? {
        if let problem { return ChatWords.sentences(problem) }
        guard let look else { return nil }
        guard look.files > 0 else { return look.changed || calm ? nil : String(localized: "No changes") }
        return words ? RepositoryWords.files(look.files) : String(look.files)
    }

    private var problem: String? {
        if gone { return RepositoryWords.gone }
        return look?.changed == true ? nil : look?.problem.nilIfEmpty
    }

    /// The heading read aloud: "web, chosen, 3 files, 42 added, 7 removed".
    private var spoken: String {
        var words = [name]
        if chosen { words.append(String(localized: "repository.chosen", defaultValue: "chosen")) }
        if let beside = beside(true) { words.append(beside) }
        if let branch { words.append(String(localized: "on \(branch)")) }
        if let doing {
            words.append(doing)
        } else {
            if let waiting { words.append(waiting.words) }
            if let pull { words.append(PullMark.spoken(pull)) }
        }
        if let look, look.complete {
            if look.added > 0 { words.append(String(localized: "\(look.added) added")) }
            if look.removed > 0 { words.append(String(localized: "\(look.removed) removed")) }
        }
        return words.joined(separator: ", ")
    }
}

/// The foot of Changes while one message is written for several of them: which
/// they are and how many files go in, over the field.
struct TogetherFoot: View {
    let host: Computer
    @Bindable var several: Repositories
    @FocusState private var typing: Bool
    @State private var selection: TextSelection?

    var body: some View {
        VStack(spacing: 0) {
            HostLine(host: host)
            if let step = several.field {
                FootLine(text: Text(verbatim: Self.line(several, step)), id: "changes-result")
                FootField(
                    Text("Message"), text: $several.message.text, selection: $selection, focused: $typing,
                    symbol: "checkmark", name: Text(verbatim: RepositoryWords.title(step).replacing("…", with: "")),
                    ready: several.ready && several.isRead(step), takesNothing: true, fieldID: "commit-message",
                    confirmID: "commit-confirm"
                ) {
                    typing = false
                    several.commit()
                } beside: {
                    if !typing {
                        FootChip(Text("Cancel"), systemImage: "xmark") { several.stopWriting() }
                            .accessibilityIdentifier("commit-cancel")
                    }
                }
                .accessibilityAction(.escape) { several.stopWriting() }
            }
        }
        .onAppear(perform: focus)
        .onChange(of: several.focusRequests) { focus() }
    }

    private func focus() {
        guard several.takesKeyboard() else { return }
        selection = several.message.selection
        typing = true
    }

    /// "web and server · 4 files", as the button in the field has no name in
    /// sight, and what comes of a field left empty. After one refused what was
    /// said of that stands over those that are left.
    static func line(_ several: Repositories, _ step: Repositories.Together) -> String {
        let which = RepositoryWords.together(step.names) + " · " + RepositoryWords.files(step.files)
        if let said = several.said { return said + "\n" + which }
        guard several.message.text.isEmpty else { return which }
        return which + "\n" + String(localized: "Left empty, each gets a message of its own.")
    }
}

/// The steps that go through all of them that have something to it, last in
/// the page's "…".
struct TogetherSteps: View {
    let several: Repositories

    var body: some View {
        let steps = [several.together(push: false), several.together(push: true)].compactMap { $0 }
        if !steps.isEmpty {
            Section {
                ForEach(steps, id: \.push) { step in
                    Button {
                        if step.push { several.push(step) } else { several.write(step) }
                    } label: {
                        Label {
                            Text(verbatim: RepositoryWords.title(step))
                        } icon: {
                            Image(systemName: step.push ? "arrow.up" : "checkmark")
                        }
                    }
                    .disabled(!several.ready)
                    .accessibilityIdentifier(step.push ? "push-together" : "commit-together")
                }
            }
        }
    }
}

/// What was thrown away in one of the others, at the foot whichever is
/// chosen, with the way back.
struct OthersUndo: View {
    let several: Repositories

    var body: some View {
        ForEach(several.undos, id: \.book.key) { name, book in
            FootLine(
                text: Text(verbatim: RepositoryWords.of(name, ChatWords.sentences(book.result ?? ""))),
                undoID: "changes-undo-" + name
            ) { book.undoDiscard() }
        }
    }
}
