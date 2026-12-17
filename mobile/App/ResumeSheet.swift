import MoonshipBridge
import SwiftUI

/// The conversations a computer's agents keep, of every agent in one list:
/// those of the project in front first. A press goes on with one, never
/// twice: in the tab that has it, or in a new one in its own folder.
struct ResumeSheet: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var query = ""
    @State private var pressed: String?
    @State private var refusal: String?
    /// It has read since it opened.
    @State private var asked = false
    @FocusState private var focused: Bool

    private var shelf: ComputerConversations { host.conversations }
    private var askable: Bool { host.canInteract && host.resumes && host.bridge != nil }

    private struct Asking: Equatable {
        let connection: UUID
        let askable: Bool
    }
    /// One is on its way: the others take no press meanwhile.
    private var opening: Bool { host.workspaceOpening != nil }

    var body: some View {
        content
            .sheetTitle("Resume a conversation")
            .navigationSubtitle(fleet.computers.count > 1 ? fleet.computerName(host) : "")
            // Read anew each time it opens, what was read before standing
            // meanwhile; and again where nothing is there once the computer
            // can be asked, as after a lost connection or a new bridge.
            .task(id: Asking(connection: host.connectionID, askable: askable)) {
                if ComputerConversations.reads(
                    opening: !asked, askable: askable, rows: shelf.rows != nil, reading: shelf.reading)
                {
                    asked = true
                    shelf.read(on: host)
                }
            }
            .alert(
                "Resume a conversation", isPresented: Binding(get: { refusal != nil }, set: { if !$0 { refusal = nil } })
            ) {
                Button("OK") {}
            } message: {
                Text(verbatim: refusal ?? "")
            }
    }

    @ViewBuilder private var content: some View {
        if !host.canInteract {
            Text(verbatim: WorkspaceIssue.offline.localizedDescription).padding()
        } else if let rows = shelf.rows {
            VStack(spacing: 0) {
                field
                list(rows)
            }
        } else if let failure = shelf.failure {
            RetryNotice(error: failure) { shelf.read(on: host) }
        } else {
            ProgressView()
        }
    }

    private var field: some View {
        HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Search conversations", text: $query).literalInput()
                .frame(minHeight: 44).contentShape(.rect)
                .onTapGesture { focused = true }
                .focused($focused).submitLabel(.search)
                .accessibilityIdentifier("resume-search")
            if !query.isEmpty {
                Button("Clear search", systemImage: "xmark.circle.fill") {
                    query = ""
                    focused = true
                }
                .labelStyle(.iconOnly).foregroundStyle(.secondary).frame(minWidth: 44, minHeight: 44)
            }
        }
        .font(.body).padding(.leading, 13).padding(.trailing, 5)
        .background(.quaternary.opacity(0.65), in: .rect(cornerRadius: 14))
        .padding(.horizontal, 16).padding(.vertical, 6)
    }

    private func list(_ all: [Conversation]) -> some View {
        let places = ConversationPlaces(host)
        let rows = ResumeRows(all, places: places, query: query)
        return List {
            if !rows.here.isEmpty {
                Section {
                    ForEach(rows.here, id: \.key) { row($0, project: nil) }
                }
            }
            if !rows.others.isEmpty {
                // Each of another project says which.
                let others = ForEach(rows.others, id: \.key) { row($0, project: places.name(of: $0.folder)) }
                if rows.headed {
                    Section("Other projects") { others }
                } else {
                    Section { others }
                }
            }
        }
        // Over the list, not in a row of it: a row cuts what was typed to one line.
        .overlay {
            if all.isEmpty {
                ContentUnavailableView("No conversations to resume here yet", systemImage: "clock.arrow.circlepath")
            } else if rows.isEmpty {
                ContentUnavailableView.search(text: query)
            }
        }
        .listStyle(.insetGrouped)
        .contentMargins(.top, 5, for: .scrollContent)
        .scrollContentBackground(.hidden)
        .scrollDismissesKeyboard(.interactively)
        .refreshable { shelf.read(on: host) }
        .accessibilityIdentifier("resume-list")
    }

    private func row(_ talk: Conversation, project: String?) -> some View {
        let agent = AgentName.title(talk.agent)
        let detail = project.map { agent + " · " + $0 } ?? agent
        let choices = ResumePress.choices(talk)
        return Button {
            press(talk, chat: nil)
        } label: {
            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(verbatim: talk.title).font(.body.weight(.medium))
                        .lineLimit(type.isAccessibilitySize ? 2 : 1).truncationMode(.tail)
                        .foregroundStyle(talk.elsewhere ? .secondary : .primary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    state(talk)
                }
                Text(verbatim: detail).font(.caption).lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
            }
            // The whole row is at least 56 points: the list's own space
            // above and below is inside it, its insets at the sides as Open file's.
            .padding(.vertical, 8).frame(maxWidth: .infinity, minHeight: 56, alignment: .leading).contentShape(.rect)
        }
        .listRowInsets(.init(top: 0, leading: 20, bottom: 0, trailing: 20))
        .disabled(opening)
        .contextMenu {
            ForEach(choices, id: \.self) { chat in
                Button(
                    chat ? "Resume as a chat" : "Resume in a terminal",
                    systemImage: chat ? ConversationForm.chat.symbol : ConversationForm.terminal.symbol
                ) { press(talk, chat: chat) }
            }
        }
        .accessibilityLabel(Text(verbatim: talk.title + ", " + detail))
        .accessibilityValue(spoken(talk))
        .accessibilityActions {
            ForEach(choices, id: \.self) { chat in
                Button(chat ? "Resume as a chat" : "Resume in a terminal") { press(talk, chat: chat) }
            }
        }
        .accessibilityIdentifier("conversation-" + talk.title)
    }

    /// At the right of its title: how long ago, or that it is open or runs
    /// elsewhere; a small spinner while it opens.
    @ViewBuilder private func state(_ talk: Conversation) -> some View {
        Group {
            if opening && pressed == talk.key {
                ProgressView().controlSize(.small)
            } else if talk.terminal != nil {
                Text(String(localized: "conversation.open", defaultValue: "Open")).foregroundStyle(theme.interfaceTint)
            } else if talk.running {
                Text("Running").foregroundStyle(.secondary)
            } else {
                Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit().foregroundStyle(.secondary)
            }
        }
        .font(.footnote).lineLimit(1).fixedSize()
    }

    private func spoken(_ talk: Conversation) -> Text {
        if talk.terminal != nil { return Text("Open in a tab") }
        if talk.running { return Text("Running outside Moonship") }
        return Text(verbatim: ConversationAge.spoken(used: talk.used))
    }

    private func press(_ talk: Conversation, chat: Bool?) {
        guard !opening else { return }
        focused = false
        pressed = talk.key
        fleet.resume(talk, on: host, chat: chat) { refusal = $0 }
    }
}
