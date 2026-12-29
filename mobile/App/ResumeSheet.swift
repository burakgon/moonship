import MoonshipBridge
import SwiftUI

/// The conversations a computer's agents keep, of every agent in one list:
/// those of the project in front first, and under those that what is typed
/// finds by their names the ones it was said in. A press goes on with one,
/// never twice: in the tab that has it, or in a new one in its own folder, as
/// a chat where the computer can show it as one.
struct ResumeSheet: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var query = ""
    @State private var pressed: String?
    @State private var refusal: String?
    /// It has read since it opened.
    @State private var asked = false
    @State private var said = SaidSearch()

    private var shelf: ComputerConversations { host.conversations }
    private var askable: Bool { host.canInteract && host.resumes && host.bridge != nil }

    private struct Asking: Equatable {
        let connection: UUID
        let askable: Bool
    }
    /// What is typed, once the computer can be asked for it.
    private var question: SaidSearch.Question? {
        askable && shelf.rows != nil ? .init(query, connection: host.connectionID) : nil
    }
    /// One is on its way: the others take no press meanwhile.
    private var opening: Bool { host.workspaceOpening != nil }

    var body: some View {
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .searchable(
                text: $query, placement: .navigationBarDrawer(displayMode: .always),
                prompt: Text("Search conversations")
            )
            .literalInput()
            .background { SearchFieldName(id: "resume-search").frame(width: 0, height: 0) }
            .sheetTitle("Resume a Conversation")
            .barSubtitle(fleet.computers.count > 1 ? fleet.computerName(host) : nil, sheet: true)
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
            .task(id: question) {
                guard let question, let bridge = host.bridge else { return }
                await said.look(for: question) { try await bridge.said($0, from: $1) }
            }
            .alert(
                "The conversation was not resumed",
                isPresented: Binding(get: { refusal != nil }, set: { if !$0 { refusal = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: refusal ?? "")
            }
    }

    @ViewBuilder private var content: some View {
        if let rows = shelf.rows {
            list(rows)
        } else if !host.canInteract {
            offline
        } else if let failure = shelf.failure {
            RetryNotice(error: failure) { shelf.read(on: host) }
        } else {
            ProgressView()
        }
    }

    /// The computer cannot be asked, and nothing it told is kept.
    private var offline: some View {
        ContentUnavailableView {
            Label("\(fleet.computerName(host)) is not connected", systemImage: "wifi.slash")
        } description: {
            Text("Its conversations are here again once it is reached.").foregroundStyle(Ink.secondary)
        } actions: {
            if host.state == .dialing {
                ProgressView()
            } else {
                Button("Connect") { fleet.reconnect(host) }.quietWay()
                    .accessibilityIdentifier("resume-connect")
            }
        }
    }

    private func list(_ all: [Conversation]) -> some View {
        let places = ConversationPlaces(host)
        let rows = ResumeRows(all, places: places, query: query)
        let said = said.about(query)
        return List {
            if !rows.here.isEmpty, let front = places.frontName {
                Section {
                    TitleRow(Text(verbatim: front), first: true, close: fleet.sideBar)
                    ForEach(rows.here, id: \.key) { row($0, in: places) }
                }
                .listRowBackground(Color.clear)
            }
            if !rows.others.isEmpty {
                Section {
                    if places.front != nil {
                        TitleRow("Other projects", first: rows.here.isEmpty, close: fleet.sideBar)
                    }
                    ForEach(rows.others, id: \.key) { row($0, in: places) }
                }
                .listRowBackground(Color.clear)
            }
            if !said.found.isEmpty {
                Section {
                    TitleRow("Said in conversations", first: rows.isEmpty, close: fleet.sideBar)
                    ForEach(said.found, id: \.conversation.key) { found in
                        ForEach(found.lines.indices, id: \.self) { row(found.lines[$0], in: found.conversation) }
                    }
                }
                .listRowBackground(Color.clear)
            }
            if !rows.isEmpty || !said.found.isEmpty {
                SaidFoot(said: said, name: fleet.computerName(host))
                    .listRowInsets(.init(top: 14, leading: Measure.margin, bottom: 14, trailing: Measure.margin))
                    .listRowBackground(Color.clear).listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain).clearTop()
        .environment(\.defaultMinListRowHeight, 1)
        // Over the list, not in a row of it: a row cuts what was typed to one line.
        .overlay {
            if all.isEmpty {
                ContentUnavailableView("No conversations to resume here yet", systemImage: "clock.arrow.circlepath")
            } else if rows.isEmpty, said.found.isEmpty {
                if said.question?.asks == true {
                    NothingSaid(said: said, name: fleet.computerName(host))
                } else {
                    ContentUnavailableView.search(text: query)
                }
            }
        }
        .scrollContentBackground(.hidden)
        .scrollDismissesKeyboard(.interactively)
        .refreshable { shelf.read(on: host) }
        .accessibilityIdentifier("resume-list")
    }

    private func row(_ talk: Conversation, in places: ConversationPlaces) -> some View {
        Button {
            press(talk, chat: nil)
        } label: {
            // The dot stays with the agent where the largest text needs two lines.
            ConversationRow(
                talk: talk, detail: AgentName.title(talk.agent) + "\u{A0}· " + places.name(of: talk.folder),
                opening: opening && pressed == talk.key)
        }
        .listRowInsets(.init(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
        // Not disabled, which would dim every row for the moment one takes.
        .allowsHitTesting(!opening)
        .modifier(ResumeInTerminal(talk: talk) { press(talk, chat: false) })
        .accessibilityIdentifier("conversation-" + talk.title)
    }

    /// A message that has what is typed: its line, and under it whose it is.
    private func row(_ line: SaidMessage, in talk: Conversation) -> some View {
        let who = line.you ? String(localized: "You") : AgentName.title(talk.agent)
        return Button {
            press(talk, chat: nil)
        } label: {
            ConversationRow(
                talk: talk, detail: who + "\u{A0}· " + talk.title, opening: opening && pressed == talk.key, said: line)
        }
        .listRowInsets(.init(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
        .allowsHitTesting(!opening)
        .modifier(ResumeInTerminal(talk: talk) { press(talk, chat: false) })
        .accessibilityIdentifier("said-in-" + talk.title)
    }

    private func press(_ talk: Conversation, chat: Bool?) {
        guard !opening else { return }
        pressed = talk.key
        fleet.resume(talk, on: host, chat: chat) { refusal = $0 }
    }
}

/// A conversation to go on with, as a row: its agent's mark, its title and
/// where it belongs, and at its end how long ago it was used, or that it is
/// open or runs elsewhere; a small spinner while it opens.
struct ConversationRow: View {
    let talk: Conversation
    /// Its agent and project, where several stand in one list.
    var detail: String?
    var opening = false
    /// The message it was found by, in place of its title.
    var said: SaidMessage?
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    var body: some View {
        let tall = type.isAccessibilitySize
        HStack(alignment: tall ? .firstTextBaseline : .center, spacing: 12) {
            ListMark(program: talk.agent, size: 18 * min(scale, 1.6)).foregroundStyle(Ink.secondary)
                .frame(width: 24 * min(scale, 1.6))
            VStack(alignment: .leading, spacing: 2) {
                (said.map { Text($0.shown()) } ?? Text(verbatim: talk.title))
                    .lineLimit((tall ? 3 : 1) + (said == nil ? 0 : 1))
                    .foregroundStyle(talk.elsewhere ? Ink.secondary : .primary)
                if let detail {
                    Text(verbatim: detail).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(tall ? 2 : 1).truncationMode(said == nil ? .middle : .tail)
                }
                if let went {
                    Text(verbatim: went).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(tall ? 2 : 1).truncationMode(.middle)
                }
                // At the largest sizes the words take the row's whole width.
                if tall { state }
            }
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
            Spacer(minLength: 6)
            if !tall { state }
        }
        .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(
                verbatim: [said?.line ?? talk.title, detail ?? AgentName.title(talk.agent), went].compactMap(\.self)
                    .joined(separator: ", "))
        )
        .accessibilityValue(spoken)
    }

    /// It goes on elsewhere since: this one is as it was then.
    private var went: String? {
        talk.wentOn.map { went in
            let name = ReviewSource.visible(went.to)
            return went.isComputer ? String(localized: "Continues on \(name)") : String(localized: "Goes on as \(name)")
        }
    }

    @ViewBuilder private var state: some View {
        Group {
            if opening {
                ProgressView().controlSize(.small)
            } else if talk.terminal != nil {
                Text(String(localized: "conversation.open", defaultValue: "Open"))
            } else if talk.running {
                Text("Running")
            } else {
                Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit()
            }
        }
        .font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1).fixedSize()
    }

    private var spoken: Text {
        if talk.terminal != nil { return Text("Open in a tab") }
        if talk.running { return Text("Running outside Moonship") }
        return Text(verbatim: ConversationAge.spoken(used: talk.used))
    }
}

/// What a long press on a conversation offers where a press goes on with it
/// as a chat: the same in a Terminal.
struct ResumeInTerminal: ViewModifier {
    let talk: Conversation
    let resume: () -> Void

    func body(content: Content) -> some View {
        if ResumePress.offersTerminal(talk) {
            content
                .contextMenu {
                    Button("Resume in a Terminal", systemImage: ConversationForm.terminal.symbol, action: resume)
                }
                .accessibilityAction(named: Text("Resume in a Terminal"), resume)
        } else {
            content
        }
    }
}
