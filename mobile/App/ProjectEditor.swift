import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// A file, open to read and to change: a page over its session, or a tab of
/// it. What is written stays a draft on this device until Save writes it to
/// the computer.
struct ProjectEditor: View {
    let terminal: Terminal
    let host: Computer
    let draft: ProjectDraft
    var inTab = false
    /// Its page goes: a draft of a file that is nowhere else was discarded.
    var leave: () -> Void = {}
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.horizontalSizeClass) private var width
    @State private var editor: UITextView?
    @State private var position = SourcePosition()
    @State private var typing = false
    /// The computer's version is in sight, the draft behind it.
    @State private var theirs = false
    @State private var discarding = false
    @State private var copied: String?
    /// The draft may stand in a tab and in a page over that: one of them asks.
    @State private var inSight = false

    private var desk: TerminalDesk { TerminalDesk(host: host, terminal: terminal) }
    private var shownTheirs: SourceFile? { theirs ? draft.comparing : nil }

    var body: some View {
        Group {
            if inTab {
                VStack(spacing: 0) {
                    head
                    source
                }
            } else {
                source
                    .navigationTitle(ReviewSource.visible(draft.name))
                    .barSubtitle(subtitle, beside: draft.changed || draft.saving ? 2 : 1)
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        if draft.changed || draft.saving { ToolbarItem(placement: .confirmationAction) { save } }
                        PageMenu { items }
                    }
            }
        }
        .askInMiddle(Text("Discard the draft of “\(draft.name)”?"), isPresented: $discarding) {
            Button("Discard Draft", role: .destructive, action: discard)
                .accessibilityIdentifier("project-discard-confirm")
        }
        .nameAlert(
            Text("Save a Copy"),
            isPresented: Binding(
                get: { inSight && draft.copying }, set: { if !fleet.locked { draft.copying = $0 } }),
            text: Bindable(draft).copy, prompt: Text(verbatim: draft.name), confirm: Text("Save"),
            confirmID: "project-copy-save"
        ) { saveCopy(as: $0) }
        .onChange(of: draft.comparing == nil) { theirs = false }
        .onChange(of: draft.notice) { _, notice in if notice != nil { copied = nil } }
        .task(id: draft.notice) {
            guard let notice = draft.notice else { return }
            let undo = notice == .loaded || notice == .discarded
            try? await Task.sleep(for: undo ? NoticeLine.undone : NoticeLine.shown)
            if !Task.isCancelled { draft.notice = nil }
        }
        .task(id: copied) {
            guard copied != nil else { return }
            try? await Task.sleep(for: NoticeLine.shown)
            if !Task.isCancelled { copied = nil }
        }
        // The computer's file may have changed since it was read: as the
        // page opens, the app comes back, or the computer is reached anew.
        .task(id: phase == .active && desk.open) {
            guard phase == .active, desk.open, draft.seen.map({ .now - $0 > .seconds(3) }) != false else { return }
            draft.check(on: desk, quiet: true)
        }
        // Saved, or read anew: its folder shows it as it is now.
        .onChange(of: draft.file.revision) { terminal.files.wrote(draft.whole) }
        .onAppear { inSight = true }
        .onDisappear {
            inSight = false
            FileShelf.of(host).flush()
        }
    }

    /// The text under the bars and the foot; the computer's version stands
    /// over the draft, which stays as it is behind it.
    private var source: some View {
        @Bindable var draft = draft
        return GeometryReader { room in
            ZStack {
                SourceEditor(
                    text: $draft.text, generation: draft.generation, editable: draft.file.editable && shownTheirs == nil,
                    name: draft.name, insets: room.safeAreaInsets, selection: draft.selection,
                    top: draft.top, begins: draft.file.isNew && draft.text.isEmpty,
                    remember: { draft.moved(to: $0) }, scrolled: { draft.top = $0 }, view: $editor,
                    position: $position, typing: $typing
                )
                .opacity(shownTheirs == nil ? 1 : 0)
                .accessibilityHidden(shownTheirs != nil)
                if let file = shownTheirs {
                    SourceEditor(
                        text: .constant(file.text), generation: draft.id, editable: false, id: "project-disk",
                        name: draft.name, insets: room.safeAreaInsets, top: draft.top, view: .constant(nil),
                        position: .constant(.init()), typing: .constant(false))
                }
            }
            .ignoresSafeArea(edges: .vertical)
        }
        .safeAreaBar(edge: .bottom, spacing: 0) { foot }
        .onChange(of: draft.jump) {
            guard let editor, Range(draft.selection, in: draft.text) != nil else { return }
            editor.selectedRange = draft.selection
            editor.scrollRangeToVisible(draft.selection)
        }
    }

    // MARK: Where it is, and how it stands

    private var place: String {
        let folder = (draft.file.path as NSString).deletingLastPathComponent
        let whole = draft.root.isEmpty || draft.file.path.hasPrefix("/")
        let room = width == .regular || inTab ? 56 : 30
        if !whole, let one = host.repositories(of: terminal).first(where: { SourceFile.same($0.folder, draft.root) }) {
            return Self.place(folder, in: one.name, room: room)
        }
        let place = whole ? host.abbreviate(folder) : folder.isEmpty ? (draft.root as NSString).lastPathComponent : folder
        return Self.end(of: ReviewSource.visible(place), room: room)
    }

    /// A folder of one of several repositories, whose name stays in sight:
    /// "server/src/auth", and with less room "server/…/auth".
    static func place(_ folder: String, in repository: String, room: Int) -> String {
        let name = ReviewSource.visible(repository)
        guard !folder.isEmpty else { return name }
        return name + "/" + end(of: ReviewSource.visible(folder), room: max(12, room - name.count - 1))
    }

    /// The end of a long path, whole folders of it: the bar would cut what
    /// follows it.
    static func end(of path: String, room: Int) -> String {
        guard path.count > room else { return path }
        var kept = [Substring]()
        for part in path.split(separator: "/").reversed() {
            guard kept.isEmpty || kept.joined(separator: "/").count + part.count + 3 <= room else { break }
            kept.insert(part, at: 0)
        }
        return "…/" + kept.joined(separator: "/")
    }

    private var subtitle: String {
        let word: String? =
            if shownTheirs != nil {
                String(localized: "On the computer")
            } else if !draft.file.editable {
                String(localized: "Read only")
            } else if draft.changed {
                String(localized: "Draft")
            } else {
                nil
            }
        return word.map { place + " · " + $0 } ?? place
    }

    /// In a tab the bar is the session's: the file says where it is, and
    /// holds its own controls, over its text.
    private var head: some View {
        HStack(spacing: Measure.gap) {
            Text(verbatim: subtitle).font(.footnote).foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.middle)
                .accessibilityIdentifier(draft.changed ? "project-unsaved" : "project-place")
            Spacer(minLength: 0)
            Menu {
                items
            } label: {
                Image(systemName: "ellipsis").font(.body)
                    .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityLabel(Text("File Actions"))
            .accessibilityIdentifier("project-editor-actions")
            if draft.changed || draft.saving {
                save.buttonStyle(.borderedProminent).buttonBorderShape(.capsule).labelStyle(.titleOnly)
                    .font(.subheadline.weight(.semibold))
            }
        }
        .padding(.leading, Measure.margin).padding(.trailing, Measure.gap)
        .frame(minHeight: Measure.target)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    // MARK: What can be done with it

    @ViewBuilder private var save: some View {
        if draft.saving {
            ProgressView().accessibilityLabel("Saving file")
        } else {
            Button("Save", systemImage: "checkmark") {
                editor?.unmarkText()
                draft.save(on: desk)
            }
            .tint(Brand.blue).keyboardShortcut("s")
            .disabled(!draft.savable || !desk.open || shownTheirs != nil)
            .accessibilityIdentifier("project-save")
        }
    }

    @ViewBuilder private var items: some View {
        Section {
            Button("Find in File", systemImage: "magnifyingglass") {
                theirs = false
                editor?.findInteraction?.presentFindNavigator(showingReplace: false)
            }
            .keyboardShortcut("f").accessibilityIdentifier("project-find")
            Button("Copy Path and Lines", systemImage: "doc.on.doc", action: copyReference)
                .accessibilityIdentifier("project-copy")
            Button("Ask Agent", systemImage: "sparkle", action: ask)
                .disabled(!host.has(terminal)).accessibilityIdentifier("project-ask")
        }
        if draft.comparing != nil {
            Section {
                Button(
                    theirs ? "Show My Draft" : "Show the Computer’s", systemImage: theirs ? "square.and.pencil" : "desktopcomputer"
                ) {
                    rest()
                    theirs.toggle()
                }
                .accessibilityIdentifier("project-compare")
            }
        }
        Section {
            Button("Check File", systemImage: "checkmark.seal") { draft.check(on: desk) }
                .disabled(draft.saving || !desk.open).accessibilityIdentifier("project-check-menu")
            ShareLink(
                item: SharedSource(draft: draft),
                preview: SharePreview(draft.name, image: Image(systemName: "doc.text"))
            ) { Label("Share…", systemImage: "square.and.arrow.up") }
            if draft.root.isEmpty || !draft.file.editable || draft.copyHelps {
                Button("Save a Copy…", systemImage: "plus.square.on.square", action: startCopy).disabled(!desk.open)
            }
        }
        if draft.changed || draft.previous != nil {
            Section {
                if draft.previous != nil {
                    Button("Restore Draft", systemImage: "arrow.uturn.backward") { draft.restore() }
                        .disabled(draft.saving).accessibilityIdentifier("project-restore")
                }
                if draft.changed {
                    Button("Discard Draft", systemImage: "trash", role: .destructive) { discarding = true }
                        .disabled(draft.saving).accessibilityIdentifier("project-discard")
                }
            }
        }
    }

    // MARK: The foot

    @ViewBuilder private var foot: some View {
        let saying = says
        let tools = typing && shownTheirs == nil
        if saying || tools {
            VStack(spacing: Measure.gap) {
                if saying { plane }
                if tools { self.tools }
            }
            .padding(.horizontal, Measure.margin).padding(.top, 6).padding(.bottom, Measure.gap)
            // The text it is about stays in sight, and its long words whole.
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        }
    }

    private var says: Bool {
        draft.gone || draft.comparing != nil || !desk.open || draft.message != nil || copied != nil
            || draft.notice != nil || draft.changed && FileShelf.of(host).issue != nil
    }

    /// The one line over the text's foot: what is to be chosen, else what
    /// keeps the file from being written, else what was just done.
    @ViewBuilder private var plane: some View {
        if draft.gone, draft.changed {
            AskPlane(sign: .failed, title: Text("The file is no longer on the computer"), folded: typing, unfold: rest) {
                AnswerPair(
                    plain: Text("Discard Draft"), main: Text("Keep My Draft"),
                    mainShortcut: .init(.return, modifiers: .command), plainID: "project-use-disk",
                    mainID: "project-keep", onPlain: { discarding = true }, onMain: { draft.resolve(load: false) })
            }
        } else if draft.gone {
            NetLine(
                .failed, text: Text("The file is no longer on the computer"), actionTitle: Text("Keep the File"),
                actionID: "project-keep"
            ) { draft.resolve(load: false) }
        } else if draft.comparing != nil {
            AskPlane(sign: .failed, title: Text("The file changed on the computer"), folded: typing, unfold: rest) {
                AnswerPair(
                    plain: Text("Use the Computer’s"), main: Text("Keep My Draft"),
                    mainShortcut: .init(.return, modifiers: .command), plainID: "project-use-disk",
                    mainID: "project-keep", onPlain: { draft.resolve(load: true) },
                    onMain: { draft.resolve(load: false) })
            }
        } else if !desk.open {
            ComputerLine(host: host, id: "project-connect")
        } else if let message = draft.message {
            if draft.copyHelps {
                NetLine(.failed, text: Text(verbatim: message), actionTitle: Text("Save a Copy…"), action: startCopy)
            } else if draft.needsCheck {
                NetLine(
                    .failed, text: Text(verbatim: message), actionTitle: Text("Check"), actionID: "project-check"
                ) { draft.check(on: desk) }
            } else {
                NetLine(.failed, text: Text(verbatim: message))
            }
        } else if draft.changed, let issue = FileShelf.of(host).issue {
            NetLine(.failed, text: Text(verbatim: issue))
        } else if let copied {
            NoticeLine(Text("Copied \(copied)"), undo: nil).accessibilityIdentifier("project-copied")
        } else if let notice = draft.notice {
            switch notice {
            case .checked: NoticeLine(Text("Checked against the computer"), undo: nil)
            case .loaded: NoticeLine(Text("The computer’s version is shown"), undoID: "project-restore-notice") { draft.restore() }
            case .discarded: NoticeLine(Text("Draft discarded"), undoID: "project-restore-notice") { draft.restore() }
            case .copied(let name): NoticeLine(Text("Saved as \(name)"), undo: nil)
            }
        }
    }

    /// The row over the keyboard, where a terminal has its keys.
    private var tools: some View {
        HStack(spacing: Measure.gap) {
            HStack(spacing: 0) {
                tool("Indent", "increase.indent", "project-indent") { editor?.insertText("    ") }
                tool("Undo", "arrow.uturn.backward", "project-undo") { editor?.undoManager?.undo() }
                tool("Redo", "arrow.uturn.forward", "project-redo") { editor?.undoManager?.redo() }
            }
            .padding(.horizontal, 4)
            .glassEffect(.regular.interactive(), in: .capsule)
            Text("Ln \(String(position.line)), Col \(String(position.column))").font(.footnote.monospacedDigit())
                .foregroundStyle(Ink.secondary).lineLimit(1).minimumScaleFactor(0.7)
                .frame(maxWidth: .infinity)
                .accessibilityLabel(Text("Line \(String(position.line)), column \(String(position.column))"))
                .accessibilityIdentifier("project-position")
            GlassCircle("Hide Keyboard", systemImage: "keyboard.chevron.compact.down", action: rest)
                .accessibilityIdentifier("project-hide")
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func tool(
        _ name: LocalizedStringKey, _ symbol: String, _ id: String, _ action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: symbol).frame(width: Measure.target, height: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityLabel(Text(name)).accessibilityIdentifier(id)
    }

    // MARK: Doing it

    private func rest() { editor?.resignFirstResponder() }

    private func discard() {
        let nowhere = draft.gone || draft.file.isNew
        rest()
        draft.discard()
        if nowhere { leave() }
    }

    private func startCopy() {
        draft.copy = draft.copyName()
        draft.copying = true
    }

    /// Writes the draft beside the file under another name; the draft goes on.
    private func saveCopy(as name: String) {
        let text = draft.text
        let folder = (draft.whole as NSString).deletingLastPathComponent
        let name = name.isEmpty ? FileName.copy(of: draft.name) : name
        Task {
            do {
                guard FileName.valid(name) else {
                    throw BridgeFailure.remote(String(localized: "Choose a valid filename."))
                }
                guard let session = host.fileSession, host.canInteract else { throw ProjectFileIssue.offline }
                let path = try await session.upload(try draft.bytes(of: text), name: name, folder: folder)
                draft.say(nil)
                terminal.files.wrote(path)
                draft.notice = .copied((path as NSString).lastPathComponent)
            } catch {
                draft.refusedCopy = name
                draft.say(ProjectCopy.message(error), copyHelps: true)
            }
        }
    }

    private func selection() throws -> SourceSelection {
        try SourceSelection(draft.text, range: editor?.selectedRange ?? draft.selection)
    }

    private func copyReference() {
        do {
            let reference = try selection().reference(host.near(draft, in: terminal))
            UIPasteboard.general.string = reference
            draft.notice = nil
            copied = (reference as NSString).lastPathComponent
        } catch { draft.say(ProjectCopy.message(error)) }
    }

    private func ask() {
        do {
            editor?.unmarkText()
            guard host.has(terminal) else { throw ProjectFileIssue.offline }
            let quote = try selection().quote(host.near(draft, in: terminal), unsaved: draft.changed)
            try terminal.agent.appendReview(quote)
            if inTab && terminal.supportsChat {
                terminal.showChat(true)
            } else {
                fleet.panel = .send(host.id, terminal.id)
            }
        } catch { draft.say(ProjectCopy.message(error)) }
    }
}

/// A file as it is shared from its page: under its own name, with what is
/// written in it now, or as plain text where only text is taken.
private struct SharedSource: Transferable {
    let draft: ProjectDraft

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .plainText) { shared in
            let (bytes, name) = try await (shared.draft.bytes(of: shared.draft.text), shared.draft.name)
            return SentTransferredFile(try PassingFile.write(bytes, named: name))
        }
        DataRepresentation(exportedContentType: .utf8PlainText) { shared in Data(await shared.draft.text.utf8) }
    }
}
