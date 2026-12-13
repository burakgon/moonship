import SwiftUI

struct ModelSelection: Equatable {
    var id = ""
    var effort = ""

    func validated(with choices: [ModelChoice]) -> Self {
        guard let model = choices.first(where: { $0.id == id }) else { return Self() }
        return Self(id: model.id, effort: model.efforts.contains(effort) ? effort : "")
    }
}

struct ModelPicker: View {
    let provider: String
    let choices: [ModelChoice]
    let apply: (ModelSelection) -> Void
    @State private var selection: ModelSelection
    @State private var query = ""
    @Environment(\.dismiss) private var dismiss

    init(provider: String, choices: [ModelChoice], selection: ModelSelection, apply: @escaping (ModelSelection) -> Void)
    {
        self.provider = provider
        self.choices = choices
        self.apply = apply
        _selection = State(initialValue: selection.validated(with: choices))
    }

    private var filtered: [ModelChoice] {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if term.isEmpty { return choices }
        return choices.filter { $0.title.localizedStandardContains(term) || $0.id.localizedStandardContains(term) }
    }

    var body: some View {
        List {
            if query.isEmpty, let active = choices.first(where: { $0.id == selection.id }), !active.efforts.isEmpty {
                Section {
                    Picker("Reasoning", selection: $selection.effort) {
                        Text("Default").tag("")
                        ForEach(active.efforts, id: \.self) { effort in Text(verbatim: effort).tag(effort) }
                    }
                }
            }
            Section(provider) {
                if query.isEmpty { item(id: "", title: String(localized: "Default")) }
                ForEach(filtered) { choice in item(id: choice.id, title: choice.title) }
                if !query.isEmpty && filtered.isEmpty { EmptySearch("No matching models", text: $query, id: "model") }
            }
        }
        .navigationTitle("Model")
        .navigationBarTitleDisplayMode(.inline)
        .searchable(text: $query, prompt: "Find a model")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button("Done", systemImage: "checkmark") {
                    apply(selection.validated(with: choices))
                    dismiss()
                }.prominentAction()
            }
        }
    }

    private func item(id: String, title: String) -> some View {
        Button {
            if id != selection.id { selection = ModelSelection(id: id) }
            query = ""
        } label: {
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text(verbatim: title).foregroundStyle(.primary)
                    if id != title && !id.isEmpty {
                        Text(verbatim: id).font(.caption.monospaced()).foregroundStyle(.secondary)
                    }
                }
                Spacer()
                if id == selection.id { Image(systemName: "checkmark").fontWeight(.semibold) }
            }.contentShape(.rect)
        }.accessibilityAddTraits(id == selection.id ? .isSelected : [])
    }
}

struct ConversationStart: View {
    @Environment(\.dynamicTypeSize) private var type
    @State private var showPath = false
    let folder: String
    let edits: Bool
    let suggestions: Bool
    let insert: (String) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                if !type.isAccessibilitySize { MoonMark().frame(width: 65).accessibilityHidden(true) }
                if !folder.isEmpty {
                    let leaf = (folder as NSString).lastPathComponent
                    Button {
                        showPath.toggle()
                    } label: {
                        HStack(spacing: 9) {
                            Text(verbatim: leaf).font(.headline)
                                .fixedSize(horizontal: false, vertical: true)
                            Image(systemName: showPath ? "chevron.up" : "chevron.down")
                                .font(.caption.weight(.medium)).foregroundStyle(theme.muted)
                        }
                        .frame(minWidth: 44, minHeight: 44, alignment: .leading).contentShape(.rect)
                    }
                    .accessibilityLabel("Project folder")
                    .accessibilityValue(Text(verbatim: leaf))
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("agent-folder")
                }
            }
            if showPath && !folder.isEmpty {
                Text(verbatim: folder)
                    .font(.caption.monospaced()).foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
            Text(edits ? "What should change?" : "Ask about this project")
                .font(.system(.title2, design: .rounded, weight: .bold))
            Text(
                edits
                    ? "Task can edit project files. Review the message before sending."
                    : "Ask for advice or switch to Task to allow edits. The agent runs on your computer."
            )
            .font(.subheadline).foregroundStyle(.secondary)
            if suggestions && !edits {
                VStack(spacing: 0) {
                    suggestion(
                        "Review my changes", symbol: "arrow.triangle.branch",
                        message: String(
                            localized:
                                "Review the current changes for bugs and regressions. Refer to files and lines where you can."
                        ))
                    Divider().padding(.leading, 46)
                    suggestion(
                        "Explain this project", symbol: "square.stack.3d.up",
                        message: String(
                            localized:
                                "Explain how this project is organized and where I should start reading the code."))
                    Divider().padding(.leading, 46)
                    suggestion(
                        "Find missing tests", symbol: "checkmark.diamond",
                        message: String(
                            localized:
                                "Which important edge cases are missing from the tests? Start with the files that changed."
                        ))
                }
                .padding(.vertical, 4)
                .background(theme.tint.opacity(0.065), in: .rect(cornerRadius: 19))
                .overlay {
                    RoundedRectangle(cornerRadius: 19).strokeBorder(theme.tint.opacity(0.12)).allowsHitTesting(false)
                }
                .padding(.top, 4)
            }
        }.padding(.vertical, 10).padding(.horizontal, 4).frame(maxWidth: 540, alignment: .leading)
    }

    private func suggestion(_ title: LocalizedStringKey, symbol: String, message: String) -> some View {
        Button {
            insert(message)
        } label: {
            HStack(spacing: 10) {
                Image(systemName: symbol).frame(width: 24).foregroundStyle(theme.tint)
                Text(title).font(.subheadline.weight(.medium)).multilineTextAlignment(.leading)
                Spacer(minLength: 6)
                Image(systemName: "arrow.up.left").font(.caption.weight(.semibold)).foregroundStyle(theme.muted)
            }.padding(.horizontal, 13).padding(.vertical, 6).frame(minHeight: 47).contentShape(.rect)
        }.buttonStyle(.plain)
    }
}
