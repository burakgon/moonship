import MoonshipBridge
import SwiftUI

struct ProjectEditor: View {
    let terminal: Terminal
    let host: Computer
    @Bindable var draft: ProjectDraft
    var inTab = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var size
    @State private var editor: UITextView?
    @State private var line = 1
    @State private var column = 1
    @State private var disk = false
    @State private var discarding = false
    @State private var confirming = false
    @State private var copied = false

    private var ready: Bool {
        host.canInteract && draft.matches(host, terminal)
    }

    private var status: String? {
        if !host.canInteract { return ProjectCopy.message(ProjectFileIssue.offline) }
        if !draft.matches(host, terminal) { return ProjectCopy.message(ProjectFileIssue.changed) }
        if let message = draft.message { return message }
        if !draft.file.editable { return ProjectCopy.message(ProjectFileIssue.protected) }
        if draft.previous != nil {
            return String(localized: "Loaded from the computer. Your previous draft is available.")
        }
        return nil
    }

    var body: some View {
        VStack(spacing: 0) {
            if draft.comparing != nil { comparison } else { location }
            if disk, let saved = draft.comparing {
                ReadOnlySource(text: saved.text, selection: draft.selection)
                    .id(saved.revision)
            } else {
                SourceEditor(
                    text: $draft.text, editable: draft.file.editable, initialSelection: draft.selection,
                    remember: { draft.selection = $0 }, view: $editor, line: $line, column: $column
                )
                .id(draft.generation)
                .onChange(of: draft.jump) {
                    guard let editor, Range(draft.selection, in: editor.text) != nil else { return }
                    editor.selectedRange = draft.selection
                    editor.scrollRangeToVisible(draft.selection)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            if draft.comparing != nil { decisions } else { tools }
        }
        .navigationTitle(inTab ? "" : (draft.file.path as NSString).lastPathComponent)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !inTab {
                ToolbarItem(placement: .primaryAction) { menu }
                ToolbarItem(placement: .primaryAction) { writeAction }
            }
        }
        .confirmationDialog("Discard changes to this file?", isPresented: $discarding) {
            Button("Discard draft", role: .destructive) {
                host.closeDocument(draft, in: terminal, discard: true)
                if !inTab { dismiss() }
            }
        } message: {
            Text(verbatim: draft.file.path)
        }
        .confirmationDialog("Use the copy from the computer?", isPresented: $confirming) {
            Button("Load from computer") {
                disk = false
                draft.resolve(load: true)
            }
        } message: {
            Text("You can restore the previous draft until you save.")
        }
        .onChange(of: draft.comparing?.revision) { _, _ in
            disk = draft.comparing != nil
            if disk { editor?.resignFirstResponder() }
        }
        .onDisappear {
            if !draft.inTab && !draft.retained { terminal.projectDrafts.removeAll { $0 === draft } }
        }
    }

    @ViewBuilder private var writeAction: some View {
        if draft.busy {
            ProgressView().accessibilityLabel(draft.saving ? "Saving file" : "Checking file")
        } else if draft.needsCheck && draft.comparing == nil {
            Button("Check file") { draft.check(host, terminal) }.disabled(!ready)
                .accessibilityIdentifier("project-check")
        } else if draft.comparing == nil && draft.file.editable {
            Button("Save") { save() }.keyboardShortcut("s").disabled(!ready || !draft.changed)
                .accessibilityIdentifier("project-save")
        }
    }

    private var location: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 7) {
                Image(systemName: "folder").foregroundStyle(.secondary)
                let parent = (draft.file.path as NSString).deletingLastPathComponent
                Text(verbatim: ((draft.root as NSString).lastPathComponent) + (parent.isEmpty ? "" : " / " + parent))
                    .lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
                Spacer(minLength: 2)
                if draft.changed {
                    Label("Draft", systemImage: "pencil").foregroundStyle(theme.interfaceTint)
                        .lineLimit(1).fixedSize(horizontal: true, vertical: false)
                        .accessibilityIdentifier("project-unsaved")
                } else if draft.file.crlf {
                    Text(verbatim: "CRLF")
                }
                if inTab {
                    menu.labelStyle(.iconOnly).menuIndicator(.hidden).buttonStyle(IconAction())
                        .font(.body).foregroundStyle(theme.tint)
                    writeAction.prominentAction().controlSize(.large)
                        .font(.subheadline.weight(.semibold))
                }
            }.font(.caption).dynamicTypeSize(...DynamicTypeSize.xxLarge)
            if let status {
                HStack(alignment: .firstTextBaseline) {
                    Text(verbatim: status).font(.subheadline).fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                    if draft.previous != nil {
                        Button("Restore") { draft.restore() }.disabled(draft.busy)
                            .accessibilityIdentifier("project-restore")
                    } else if draft.message != nil && !draft.needsCheck {
                        Button("Close", systemImage: "xmark") { draft.message = nil }.labelStyle(.iconOnly)
                    }
                }
            }
        }
        .padding(.horizontal, 15).padding(.vertical, inTab ? 1 : 7)
        .background(.bar)
    }

    private var menu: some View {
        Menu {
            if draft.comparing == nil {
                Button("Find in file", systemImage: "magnifyingglass") {
                    editor?.findInteraction?.presentFindNavigator(showingReplace: false)
                }.keyboardShortcut("f").accessibilityIdentifier("project-find")
                Button("Copy path and lines", systemImage: "doc.on.doc") { copyReference() }
                    .accessibilityIdentifier("project-copy")
                Button("Check file", systemImage: "arrow.clockwise") { draft.check(host, terminal) }
                    .disabled(draft.busy || !ready).accessibilityIdentifier("project-check-menu")
            }
            ShareLink(item: disk ? draft.comparing?.text ?? draft.text : draft.text)
            if draft.retained {
                Divider()
                Button("Discard draft", systemImage: "trash", role: .destructive) { discarding = true }
                    .disabled(draft.busy)
            }
        } label: {
            Label("File actions", systemImage: "ellipsis")
        }
        .accessibilityIdentifier("project-editor-actions")
    }

    private var tools: some View {
        ViewThatFits(in: .horizontal) {
            controls(full: true, compact: false)
            controls(full: false, compact: false)
            controls(full: false, compact: true)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .buttonStyle(EditorTool()).padding(.horizontal, 6).frame(minHeight: 48).background(.bar)
    }

    private func controls(full: Bool, compact: Bool) -> some View {
        HStack(spacing: 3) {
            if draft.file.editable {
                if full {
                    Button("Indent", systemImage: "increase.indent") { editor?.insertText("    ") }
                        .labelStyle(.iconOnly)
                }
                Button("Undo", systemImage: "arrow.uturn.backward") { editor?.undoManager?.undo() }
                    .labelStyle(.iconOnly).accessibilityIdentifier("project-undo")
                if full {
                    Button("Redo", systemImage: "arrow.uturn.forward") { editor?.undoManager?.redo() }
                        .labelStyle(.iconOnly)
                }
            }
            Spacer(minLength: 4)
            if copied {
                Label("Copied", systemImage: "checkmark").font(.caption).lineLimit(1)
            } else {
                if size.isAccessibilitySize {
                    Text(verbatim: "\(line):\(column)").font(.caption.monospacedDigit()).lineLimit(1)
                        .foregroundStyle(.secondary)
                        .accessibilityLabel(Text("Ln \(line), Col \(column)"))
                        .accessibilityIdentifier("project-position")
                } else {
                    Text("Ln \(line), Col \(column)").font(.caption.monospacedDigit())
                        .lineLimit(1).minimumScaleFactor(0.72).foregroundStyle(.secondary)
                        .accessibilityIdentifier("project-position")
                }
            }
            Spacer(minLength: 4)
            Button(action: ask) {
                if compact {
                    Label("Ask agent", systemImage: "text.bubble").labelStyle(.iconOnly)
                } else {
                    Label("Ask agent", systemImage: "text.bubble").font(.subheadline.weight(.semibold)).lineLimit(1)
                        .minimumScaleFactor(0.85)
                }
            }
            .layoutPriority(2)
            .disabled(!ready).accessibilityIdentifier("project-ask")
            Button("Hide keyboard", systemImage: "keyboard.chevron.compact.down") { editor?.resignFirstResponder() }
                .labelStyle(.iconOnly).accessibilityIdentifier("project-hide")
        }
    }

    private var comparison: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text("The file changed on the computer.").font(.subheadline.weight(.medium))
            Picker("Compare versions", selection: $disk) {
                Text("My draft").tag(false)
                Text("On computer").tag(true)
            }.pickerStyle(.segmented)
        }
        .padding(.horizontal, 14).padding(.vertical, 9).background(.bar)
    }

    private var decisions: some View {
        VStack(spacing: 6) {
            Text("Keeping your draft won’t change the computer until you save.")
                .font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center)
            let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout()) : AnyLayout(HStackLayout())
            layout {
                Button("Load from computer") { confirming = true }
                    .buttonStyle(.bordered).accessibilityIdentifier("project-use-disk")
                Button("Keep my draft") {
                    disk = false
                    draft.resolve(load: false)
                }.buttonStyle(.borderedProminent).accessibilityIdentifier("project-keep")
            }
        }
        .frame(maxWidth: .infinity).padding(10).background(.bar)
    }

    private func save() {
        editor?.unmarkText()
        draft.save(host, terminal)
    }

    private func selection() throws -> SourceSelection {
        try SourceSelection(draft.text, range: editor?.selectedRange ?? draft.selection)
    }

    private func copyReference() {
        do {
            UIPasteboard.general.string = try selection().reference(draft.file.path)
            copied = true
            Task {
                try? await Task.sleep(for: .seconds(1.4))
                copied = false
            }
        } catch { draft.message = ProjectCopy.message(error) }
    }

    private func ask() {
        do {
            editor?.unmarkText()
            _ = try draft.bridge(host, terminal)
            let quote = try selection().quote(draft.file.path, unsaved: draft.changed)
            try terminal.agent.appendReview(quote)
            if inTab && terminal.supportsChat {
                terminal.showChat(true)
            } else {
                fleet.panel = .agents(host.id, terminal.id)
            }
        } catch { draft.message = ProjectCopy.message(error) }
    }
}

private struct ReadOnlySource: View {
    let text: String
    let selection: NSRange
    @State private var view: UITextView?
    @State private var line = 1
    @State private var column = 1

    var body: some View {
        SourceEditor(
            text: .constant(text), editable: false, initialSelection: selection,
            view: $view, line: $line, column: $column
        )
        .accessibilityIdentifier("project-disk")
    }
}
