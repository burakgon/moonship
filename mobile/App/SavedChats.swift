import MoonshipBridge
import SwiftUI

struct SavedChats: View {
    let host: Computer
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var program: SavedConversation.Program = .codex
    @State private var chats: [SavedConversation]?
    @State private var selected: SavedConversation?
    @State private var request: UUID?
    @State private var busy = false
    @State private var issue: String?

    private var available: Bool { host.canInteract && host.ssh != nil }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Label(host.profile.name, systemImage: "desktopcomputer")
                    .font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
                if type >= .xxLarge {
                    Picker("Agent", selection: $program) {
                        ForEach(SavedConversation.Program.allCases, id: \.self) { p in
                            Text(verbatim: p.name).tag(p)
                        }
                    }.pickerStyle(.menu)
                } else {
                    Picker("Agent", selection: $program) {
                        ForEach(SavedConversation.Program.allCases, id: \.self) { p in
                            Text(verbatim: p == .claude ? "Claude" : p.name).tag(p)
                        }
                    }.pickerStyle(.segmented)
                }
                if !available {
                    ContentUnavailableView("Computer offline", systemImage: "wifi.slash")
                } else if let chats {
                    if chats.isEmpty {
                        ContentUnavailableView(
                            "No saved chats", systemImage: "bubble.left.and.bubble.right",
                            description: Text("Start a local session with this agent on the computer."))
                    } else {
                        Text("Recent on this computer").font(.headline)
                        VStack(spacing: 0) {
                            ForEach(Array(chats.enumerated()), id: \.element.id) { index, chat in
                                if index > 0 { Divider().padding(.leading, 14) }
                                Button {
                                    selected = chat
                                } label: {
                                    HStack(spacing: 12) {
                                        VStack(alignment: .leading, spacing: 7) {
                                            HStack {
                                                Label(chat.project, systemImage: "folder").lineLimit(1)
                                                Spacer()
                                                Text(chat.modified, style: .relative).lineLimit(1)
                                            }.font(.caption.weight(.medium)).foregroundStyle(.secondary)
                                            Text(verbatim: chat.title.isEmpty ? program.name : chat.title)
                                                .font(.body.weight(.medium)).multilineTextAlignment(.leading).lineLimit(
                                                    3)
                                        }
                                        Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
                                    }
                                    .padding(15).contentShape(.rect)
                                }
                                .buttonStyle(.plain).accessibilityIdentifier("chat-item-\(index)")
                            }
                        }
                        .background(.quinary, in: .rect(cornerRadius: 20))
                    }
                } else {
                    VStack(alignment: .leading, spacing: 16) {
                        Image(systemName: "text.bubble").font(.largeTitle).foregroundStyle(theme.tint)
                            .accessibilityHidden(true)
                        Text("Read conversations over SSH").font(.title3.weight(.semibold))
                        Text(
                            "Show the project, time and title or first prompt excerpt for up to 12 recent chats. Select a chat to read its messages. These may include sensitive details."
                        )
                        .foregroundStyle(.secondary)
                        Button("Find saved chats", systemImage: "clock.arrow.circlepath") {
                            request = UUID()
                        }.prominentAction().accessibilityIdentifier("read-chats")
                    }
                    .padding(18).background(.quinary, in: .rect(cornerRadius: 22))
                }
                if let issue { Text(verbatim: issue).font(.subheadline).foregroundStyle(StatusInk.error.color) }
            }
            .padding(18).frame(maxWidth: 560, alignment: .leading).frame(maxWidth: .infinity)
        }
        .sheetTitle("Saved chats")
        .toolbar {
            if chats != nil {
                ToolbarItem(placement: .primaryAction) {
                    Button("Refresh", systemImage: "arrow.clockwise") { request = UUID() }
                }
            }
        }
        .disabled(busy)
        .overlay { if busy { ProgressView().padding(20).glassEffect() } }
        .navigationDestination(item: $selected) { item in
            SavedChatView(host: host, item: item, clear: clear)
        }
        .privacySensitive()
        .task(id: request) {
            guard let id = request, selected == nil, available,
                let ssh = host.ssh, phase == .active
            else { return }
            busy = true
            issue = nil
            defer {
                if id == request {
                    busy = false
                    request = nil
                }
            }
            do {
                let result = try await SavedConversation.recent(program, on: ssh)
                guard !Task.isCancelled, id == request, ssh === host.ssh, phase == .active else { return }
                chats = result
            } catch {
                if !Task.isCancelled && id == request {
                    chats = nil
                    issue = error.localizedDescription
                }
            }
        }
        .onChange(of: program) { clear() }
        .onChange(of: host.connectionID) { clear() }
        .onChange(of: available) { clear() }
        .onChange(of: phase) { _, state in if state == .background { clear() } }
    }

    private func clear() {
        selected = nil
        request = nil
        busy = false
        issue = nil
        chats = nil
    }
}

extension ConversationEntry {
    static func group(_ messages: [SavedConversation.Message]) -> [Self] {
        var entries: [Self] = []
        var prompt = ""
        var replies: [String] = []
        func finish() {
            guard !prompt.isEmpty || !replies.isEmpty else { return }
            entries.append(Self(id: String(entries.count), prompt: prompt, reply: replies.joined(separator: "\n\n")))
            replies.removeAll(keepingCapacity: true)
        }
        for message in messages {
            if message.role == .user {
                finish()
                prompt = message.text
            } else {
                replies.append(message.text)
            }
        }
        finish()
        return entries
    }
}

private struct SavedChatView: View {
    let host: Computer
    let item: SavedConversation
    let clear: () -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @State private var transcript: SavedConversation.Transcript?
    @State private var entries: [ConversationEntry] = []
    @State private var request = UUID()
    @State private var following = false
    @State private var reading = false
    @State private var issue: String?
    @State private var review = false
    @State private var start: UUID?
    @State private var find = false
    @State private var jump: String?
    @State private var away = false
    @State private var link: WebInvitation?

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Label(item.project, systemImage: "folder").lineLimit(1)
                Spacer()
                Text(verbatim: item.program.name)
                if following && reading {
                    Image(systemName: "waveform").foregroundStyle(theme.tint).accessibilityLabel("Following")
                }
            }
            .font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
            .padding(.horizontal, 16).frame(minHeight: 44)
            Divider()
            if let issue {
                RetryNotice(error: issue) { request = UUID() }
            } else if let transcript {
                if entries.isEmpty {
                    ContentUnavailableView("No readable messages", systemImage: "text.bubble")
                } else {
                    messages(partial: transcript.partial)
                }
            } else {
                Spacer()
                ProgressView()
                Spacer()
            }
        }
        .navigationTitle(item.title.isEmpty ? item.program.name : item.title)
        .navigationBarTitleDisplayMode(.inline)
        .privacySensitive()
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button("Search messages", systemImage: "text.magnifyingglass") { find = true }
                    .disabled(entries.isEmpty).accessibilityIdentifier("saved-chat-search")
                Menu {
                    Button("Refresh", systemImage: "arrow.clockwise") { request = UUID() }
                    Button(
                        following ? "Stop following" : "Follow for 5 minutes",
                        systemImage: following ? "pause.circle" : "waveform"
                    ) {
                        following.toggle()
                        request = UUID()
                    }
                    if host.profile.mode == .moonship {
                        Button("Resume in new terminal", systemImage: "terminal") { review = true }
                            .disabled(transcript == nil || !host.canInteract || issue != nil)
                            .accessibilityIdentifier("review-resume")
                    }
                } label: {
                    Label("Conversation options", systemImage: "ellipsis")
                }
                .accessibilityIdentifier("chat-options")
                .disabled(start != nil)
            }
        }
        .sheet(isPresented: $find) {
            NavigationStack { ConversationIndex(entries: entries) { jump = $0 } }
        }
        .sheet(isPresented: $review) {
            if let transcript {
                NavigationStack {
                    ResumeReview(host: host.profile.name, item: item, transcript: transcript) {
                        review = false
                        start = UUID()
                    }
                }
            }
        }
        .webDestinations($link)
        .overlay { if start != nil { ProgressView().padding(20).glassEffect() } }
        .task(id: request) { await read() }
        .task(id: start) { await resume() }
        .onChange(of: phase) { _, value in if value == .background { forget() } }
        .onChange(of: host.connectionID) { forget() }
        .onChange(of: host.canInteract) { if !host.canInteract { forget() } }
    }

    private func messages(partial: Bool) -> some View {
        ScrollViewReader { scroll in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 20) {
                    if partial {
                        Text("Showing recent excerpts. Some text was omitted.").font(.footnote).foregroundStyle(
                            .secondary)
                    }
                    ForEach(entries) { entry in
                        VStack(alignment: .leading, spacing: 14) {
                            if !entry.prompt.isEmpty {
                                HStack {
                                    Spacer(minLength: 26)
                                    Text(verbatim: entry.prompt).textSelection(.enabled)
                                        .padding(.horizontal, 16).padding(.vertical, 12)
                                        .background(theme.tint.opacity(0.15), in: .rect(cornerRadius: 20))
                                }
                            }
                            if !entry.reply.isEmpty {
                                Label(item.program.name, systemImage: "sparkle").font(.subheadline.weight(.semibold))
                                AgentAnswer(text: entry.reply) {
                                    link = WebInvitation($0, host: host, terminal: host.selectedTerminal)
                                }
                            }
                        }.id(entry.id)
                    }
                    Color.clear.frame(height: 1).id("end")
                }.padding(16)
            }
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .onScrollGeometryChange(for: Bool.self) {
                $0.contentSize.height - $0.visibleRect.maxY > 120
            } action: { _, value in
                away = value
            }
            .onChange(of: entries) { _, _ in if !away { scroll.scrollTo("end", anchor: .bottom) } }
            .onChange(of: jump) { _, id in
                guard let id else { return }
                scroll.scrollTo(id, anchor: .top)
                jump = nil
            }
            .overlay(alignment: .bottomTrailing) {
                if away {
                    Button("Latest message", systemImage: "arrow.down") { scroll.scrollTo("end", anchor: .bottom) }
                        .labelStyle(.iconOnly).buttonStyle(.glass).controlSize(.large)
                        .buttonBorderShape(.circle).padding(10)
                }
            }
        }
    }

    private func read() async {
        guard host.canInteract, let ssh = host.ssh, phase == .active else { return }
        let id = request
        reading = true
        issue = nil
        defer {
            if id == request {
                reading = false
                following = false
            }
        }
        do {
            try await item.read(on: ssh, follow: following) { value in
                guard id == request, !Task.isCancelled, ssh === host.ssh, phase == .active else { return }
                transcript = value
                entries = ConversationEntry.group(value.messages)
            }
        } catch {
            if id == request && !Task.isCancelled {
                issue = error.localizedDescription
                transcript = nil
                entries = []
            }
        }
    }

    private func resume() async {
        guard let id = start, let transcript, host.profile.mode == .moonship, host.canInteract,
            let ssh = host.ssh, phase == .active
        else { return }
        defer { if id == start { start = nil } }
        do {
            let action = try await item.resumeRequest(for: transcript, on: ssh)
            guard !Task.isCancelled, id == start, phase == .active, !fleet.locked, host.canInteract,
                ssh === host.ssh, self.transcript?.session == transcript.session,
                self.transcript?.folder == transcript.folder
            else { return }
            fleet.show(host)
            host.open(action)
            fleet.panel = nil
        } catch {
            if id == start && !Task.isCancelled { issue = error.localizedDescription }
        }
    }

    private func forget() {
        entries = []
        transcript = nil
        review = false
        find = false
        start = nil
        link = nil
        clear()
    }
}

private struct ResumeReview: View {
    let host: String
    let item: SavedConversation
    let transcript: SavedConversation.Transcript
    let confirm: () -> Void
    var body: some View {
        Form {
            Section {
                LabeledContent("Computer", value: host)
                LabeledContent("Agent", value: item.program.name)
                LabeledContent("Folder", value: transcript.folder)
                LabeledContent("Session", value: transcript.session)
                    .font(.footnote.monospaced())
            }
            Section {
                Button("Resume in new terminal", systemImage: "terminal", action: confirm)
                    .accessibilityIdentifier("confirm-resume")
            } footer: {
                Text(
                    "The agent opens on this computer in its saved folder. If it is already running, switch to its terminal to avoid a second session."
                )
            }
        }
        .sheetTitle("Resume chat")
    }
}
