import MoonshipBridge
import SwiftUI

struct FileEditor: View {
    @Bindable var draft: FileDraft
    let host: Computer
    let terminal: Terminal
    let saved: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var textView: UITextView?
    @State private var confirm = false
    @State private var forget = false
    @State private var reload = false
    @State private var copy = false
    @State private var copyName = ""
    @State private var line = 1
    @State private var column = 1
    @FocusState private var naming: Bool

    private var available: Bool {
        host.canInteract && host.fileSession?.account == draft.account && host.terminals[terminal.id] === terminal
    }
    private var canSave: Bool {
        available && !draft.saving && !draft.saveUncertain && FileDraft.valid(draft.name)
            && (draft.changed || draft.original == nil)
    }

    var body: some View {
        VStack(spacing: 0) {
            if draft.original == nil {
                TextField("File name", text: $draft.name).literalInput().focused($naming)
                    .onSubmit { textView?.becomeFirstResponder() }
                    .padding(.horizontal, 16).frame(minHeight: 48).background(.bar)
                    .accessibilityIdentifier("source-name")
            }
            HStack {
                Image(systemName: "folder")
                Text(verbatim: draft.folder).lineLimit(1).truncationMode(.middle)
                Spacer()
                if draft.changed { Text("Draft").foregroundStyle(theme.tint) }
            }.font(.footnote).foregroundStyle(theme.muted).padding(.horizontal, 14).frame(minHeight: 36)
            if !available || draft.message != nil {
                Text(verbatim: draft.message ?? String(localized: "Offline. Your draft stays on this device."))
                    .font(.footnote).frame(maxWidth: .infinity, alignment: .leading).padding(12)
                    .background(.orange.opacity(0.12))
            }
            SourceEditor(text: $draft.text, editable: !draft.saving, view: $textView, line: $line, column: $column)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            HStack(spacing: 4) {
                Button("Indent", systemImage: "increase.indent") { textView?.insertText("    ") }
                Button("Undo", systemImage: "arrow.uturn.backward") { textView?.undoManager?.undo() }
                Button("Redo", systemImage: "arrow.uturn.forward") { textView?.undoManager?.redo() }
                Spacer()
                Text("Ln \(line), Col \(column)").font(.caption.monospacedDigit())
                    .lineLimit(1).minimumScaleFactor(0.72).foregroundStyle(theme.muted)
                Spacer()
                Button("Find", systemImage: "magnifyingglass") {
                    textView?.findInteraction?.presentFindNavigator(showingReplace: false)
                }
                Button("Hide keyboard", systemImage: "keyboard.chevron.compact.down") {
                    naming = false
                    textView?.resignFirstResponder()
                }
            }
            .buttonStyle(EditorTool()).labelStyle(.iconOnly).padding(.horizontal, 8).frame(minHeight: 48).background(
                .bar)
        }
        .disabled(draft.saving)
        .interactiveDismissDisabled(draft.saving)
        .navigationTitle(draft.original?.file.name ?? String(localized: "New text file"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Close", systemImage: "xmark") { dismiss() }.disabled(draft.saving)
            }
            ToolbarItemGroup(placement: .primaryAction) {
                Menu {
                    Button("Save a copy", systemImage: "doc.on.doc") {
                        copyName = duplicateName
                        copy = true
                    }.disabled(!available)
                    if draft.original != nil {
                        Button("Reload from computer", systemImage: "arrow.clockwise") { reload = true }.disabled(
                            !available)
                    }
                    ShareLink(item: draft.text)
                    Button("Discard draft", systemImage: "trash", role: .destructive) { forget = true }
                } label: {
                    Label("Edit options", systemImage: "ellipsis")
                }
                .disabled(draft.saving)
                if draft.saving {
                    ProgressView()
                } else {
                    Button("Save") {
                        if draft.original != nil { confirm = true } else { send() }
                    }.disabled(!canSave)
                        .keyboardShortcut("s")
                        .accessibilityIdentifier("source-save")
                }
            }
        }
        .confirmationDialog("Replace the file on the computer?", isPresented: $confirm, titleVisibility: .visible) {
            Button("Save changes") { send() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(
                "Moonship rechecks the contents before replacing the file. The replacement keeps the Unix permissions. Extended attributes and hard links may change."
            )
        }
        .alert("Save a copy", isPresented: $copy) {
            TextField("File name", text: $copyName).literalInput()
            Button("Cancel", role: .cancel) {}
            Button("Save") { send(copyName) }.disabled(
                !FileDraft.valid(copyName) || copyName == draft.original?.file.name)
        } message: {
            Text("A copy can’t overwrite an existing file.")
        }
        .confirmationDialog("Discard your edits?", isPresented: $forget, titleVisibility: .visible) {
            Button("Discard draft", role: .destructive) {
                terminal.fileDraft = nil
                dismiss()
            }
        }
        .confirmationDialog("Discard your edits and reload?", isPresented: $reload, titleVisibility: .visible) {
            Button("Reload from computer", role: .destructive) { refresh() }
        }
        .onAppear { naming = draft.original == nil && draft.name.isEmpty }
        .onDisappear {
            if !draft.changed && !draft.saving && terminal.fileDraft === draft { terminal.fileDraft = nil }
            textView = nil
        }
    }

    private var duplicateName: String {
        let name = draft.name as NSString
        let suffix = name.pathExtension
        return name.deletingPathExtension + "-copy" + (suffix.isEmpty ? "" : "." + suffix)
    }

    private func send(_ copy: String? = nil) {
        guard available, let session = host.fileSession, terminal.fileDraft === draft else { return }
        textView?.resignFirstResponder()
        Task {
            do {
                try await draft.save(on: session, as: copy)
                if terminal.fileDraft === draft { terminal.fileDraft = nil }
                saved()
                dismiss()
            } catch { draft.message = error.localizedDescription }
        }
    }

    private func refresh() {
        guard available, let original = draft.original, let session = host.fileSession else { return }
        draft.saving = true
        Task {
            defer { draft.saving = false }
            do {
                let fresh = try await session.revision(of: original.file.path)
                guard host.fileSession === session, terminal.fileDraft === draft else {
                    throw BridgeFailure.disconnected
                }
                terminal.fileDraft = try FileDraft(session: session, folder: draft.folder, original: fresh)
                dismiss()
            } catch { draft.message = error.localizedDescription }
        }
    }
}

struct EditorTool: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            .opacity(configuration.isPressed ? 0.5 : 1)
    }
}

struct SourceEditor: UIViewRepresentable {
    @Binding var text: String
    let editable: Bool
    var initialSelection: NSRange?
    var remember: ((NSRange) -> Void)?
    @Binding var view: UITextView?
    @Binding var line: Int
    @Binding var column: Int
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences

    func makeCoordinator() -> Coordinator { Coordinator(self) }
    func makeUIView(context: Context) -> UITextView {
        let editor = UITextView()
        editor.delegate = context.coordinator
        editor.accessibilityIdentifier = "source-editor"
        editor.backgroundColor = .clear
        editor.autocorrectionType = .no
        editor.autocapitalizationType = .none
        editor.smartDashesType = .no
        editor.smartQuotesType = .no
        editor.smartInsertDeleteType = .no
        editor.spellCheckingType = .no
        editor.inlinePredictionType = .no
        editor.isFindInteractionEnabled = true
        editor.keyboardDismissMode = .interactive
        editor.alwaysBounceVertical = true
        editor.textContainerInset = .init(top: 16, left: 10, bottom: 28, right: 10)
        editor.text = text
        if let range = initialSelection, Range(range, in: text) != nil {
            editor.selectedRange = range
        }
        Task { @MainActor [weak editor] in
            guard let editor else { return }
            view = editor
            if initialSelection != nil {
                editor.layoutIfNeeded()
                editor.scrollRangeToVisible(editor.selectedRange)
                context.coordinator.textViewDidChangeSelection(editor)
            }
        }
        return editor
    }
    func updateUIView(_ editor: UITextView, context: Context) {
        context.coordinator.parent = self
        let settings = preferences.type
        let base = settings.font().withSize(max(15, settings.size))
        let font = UIFontMetrics(forTextStyle: .body).scaledFont(
            for: base, maximumPointSize: max(25, settings.size),
            compatibleWith: editor.traitCollection)
        if editor.font != font { editor.font = font }
        let foreground = UIColor(rgb: theme.foreground)
        if editor.textColor != foreground { editor.textColor = foreground }
        if editor.isEditable != editable { editor.isEditable = editable }
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: SourceEditor
        private var work: Task<Void, Never>?
        init(_ parent: SourceEditor) { self.parent = parent }
        func textViewDidChange(_ textView: UITextView) { parent.text = textView.text }
        func textViewDidChangeSelection(_ textView: UITextView) {
            parent.remember?(textView.selectedRange)
            work?.cancel()
            work = Task { @MainActor [weak self, weak textView] in
                try? await Task.sleep(for: .milliseconds(90))
                guard !Task.isCancelled, let self, let textView,
                    let start = textView.selectedTextRange?.start,
                    let selection = textView.textRange(from: textView.beginningOfDocument, to: start),
                    let text = textView.text(in: selection)
                else { return }
                let p = text.lastIndex(where: \.isNewline).map { text.index(after: $0) } ?? text.startIndex
                parent.column = text[p...].count + 1
                parent.line = text.count(where: \.isNewline) + 1
            }
        }
    }
}
