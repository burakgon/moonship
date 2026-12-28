import MoonshipBridge
import SwiftUI

/// The sub-agents of a conversation: those at work now, each with what it does and its
/// stop, those that ended beside them, and the types the agent may hand work to here, the project's, the person's
/// and its own. A type is a file, which opens over this page; a new one is
/// made in the project, where it is known where one goes.
struct ChatAgentsPage: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// The types, as the files they are in say them.
    @State private var told: ChatValue?
    /// The conversation they were told for.
    @State private var toldFor: String?
    /// Why they were not told the last time.
    @State private var problem: String?
    @State private var making = false
    /// Why no new one was made.
    @State private var refused: String?
    /// The new one, once it is there.
    @State private var made: String?
    /// The file that was asked for last from here.
    @State private var opened: String?
    /// The field has a type's name in it, and this page is on its way out.
    @State private var used = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var size
    @PageStack private var stack

    private var files: FilesModel { terminal.files }
    private var chat: String? { feed.hello?.chat }

    var body: some View {
        List {
            // Over the list, in sight where it was pulled down.
            if let problem {
                VStack(alignment: .leading, spacing: 8) {
                    Text(verbatim: problem).foregroundStyle(Ink.failedText)
                        .accessibilityIdentifier("chat-agents-problem")
                    Button("Try Again") { Task { await read() } }
                }
            }
            atWork
            if told != nil || problem == nil {
                Section {
                    if let told {
                        types(SubAgentType.told(told))
                        if told["new"]?.bool != false {
                            new(told["folder"]?.string ?? "")
                        } else if let why = told["why"]?.string, !why.isEmpty {
                            Text(verbatim: ChatWords.sentences(why)).font(.subheadline).foregroundStyle(Ink.secondary)
                                .padding(.vertical, 8).listRowSeparator(.hidden, edges: .bottom)
                                .accessibilityIdentifier("chat-agents-none-made")
                        }
                    } else {
                        HStack(spacing: 10) {
                            ProgressView()
                            Text("Asking \(feed.agentName)").foregroundStyle(Ink.secondary)
                        }
                    }
                } header: {
                    SectionTitle("Types")
                }
            }
        }
        .listStyle(.plain)
        .onDisappear {
            if used { feed.goesOn = true }
            used = false
        }
        .environment(\.defaultMinListRowHeight, 1)
        .refreshable { await read() }
        .task(id: chat) { await read() }
        .task(id: feed.helpersApart) { await feed.bringHelpers() }
        .navigationTitle("Sub-agents")
        .barSubtitle(terminal.called)
        .navigationBarTitleDisplayMode(.inline)
        .accessibilityIdentifier("chat-panel-agents")
    }

    /// Those at work as the chat tells them, or that the agent does not say
    /// which are. Of one that says it, none here is none at work.
    @ViewBuilder private var atWork: some View {
        let helpers = feed.helpers
        if !helpers.isEmpty {
            Section {
                ChatRunningRows(steps: helpers, feed: feed)
            } header: {
                SectionTitle("Working now")
            }
        } else if told?["untold"]?.bool == true {
            Text("\(feed.agentName) does not say which sub-agents work now.").foregroundStyle(Ink.secondary)
                .listRowSeparator(.hidden).accessibilityIdentifier("chat-agents-untold")
        }
    }

    // MARK: Types

    @ViewBuilder private func types(_ all: [SubAgentType]) -> some View {
        if all.isEmpty { Text("No sub-agent types are set up for this folder yet.").foregroundStyle(Ink.secondary) }
        ForEach(SubAgentType.Place.allCases) { place in
            let here = all.filter { $0.place == place }
            if !here.isEmpty {
                Text(place.title).font(.subheadline.weight(.medium)).accessibilityAddTraits(.isHeader)
                    .listRowInsets(.top, 14).listRowInsets(.bottom, 0)
                    .listRowSeparator(.hidden)
                ForEach(here) { type in row(type) }
            }
        }
    }

    private func row(_ type: SubAgentType) -> some View {
        let large = size.isAccessibilitySize
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: Measure.gap) {
                Text(verbatim: type.name).font(.body.weight(.medium)).lineLimit(large ? 3 : 1).truncationMode(.middle)
                Spacer(minLength: 4)
                if !large { ways(type) }
            }
            .frame(minHeight: large ? nil : Measure.target)
            Group {
                if !type.shown.isEmpty {
                    Text(verbatim: type.shown).font(.footnote.monospaced()).lineLimit(large ? 3 : 1)
                        .truncationMode(.middle)
                }
                if let link = type.link {
                    Text(link.isEmpty ? "A link that leads nowhere" : "A link to \(link)").font(.footnote)
                }
                if !type.about.isEmpty { Text(verbatim: type.about).font(.subheadline) }
                let more = [
                    type.model.map { String(localized: "Model: \($0)") },
                    type.tools.map { String(localized: "Tools: \($0)") },
                ].compactMap { $0 }
                if !more.isEmpty { Text(verbatim: more.joined(separator: " · ")).font(.footnote) }
            }
            .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            if let opened, opened == type.path, let issue = files.issue {
                Text(verbatim: issue).font(.footnote).foregroundStyle(Ink.failedText)
                    .accessibilityIdentifier("chat-agent-issue")
            }
            if large { ways(type) }
        }
        .listRowInsets(.top, 0).listRowInsets(.bottom, 12)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-agent-" + type.name)
    }

    /// What a type can do from here. A link out of its folder is not opened,
    /// and what the agent has built in is no file.
    private func ways(_ type: SubAgentType) -> some View {
        HStack(spacing: Measure.gap) {
            if files.opening == Data(type.path.utf8), !type.path.isEmpty { ProgressView().controlSize(.small) }
            if type.opens {
                Button {
                    open(type.path)
                } label: {
                    Text("Open").fixedSize()
                }
                .accessibilityIdentifier("chat-agent-open-" + type.name)
            }
            Button {
                use(type.name)
            } label: {
                Text("Use").fixedSize()
            }
            .accessibilityIdentifier("chat-agent-use-" + type.name)
        }
        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
        .font(.subheadline.weight(.medium)).tint(.primary)
    }

    /// Opens the file over this page, to be read and changed.
    private func open(_ path: String) {
        opened = path
        let route = WorkRoute(.agents, terminal, on: host)
        files.open(
            FolderRow(path: path, kind: .file), from: files.listing((path as NSString).deletingLastPathComponent),
            front: { stack.shows(route) }
        ) { stack.open(WorkRoute($0, terminal, on: host)) }
    }

    /// Names it in the field, before what is written there, to be told what
    /// it shall do.
    private func use(_ name: String) {
        let written = feed.draft.drop(while: \.isWhitespace)
        feed.write(String(localized: "Use the \(name) sub-agent to ") + written)
        // As a page leaves, the keyboard would come up over the field.
        if stack.beside { feed.goesOn = true } else { used = true }
        stack.close()
    }

    // MARK: A new one

    @ViewBuilder private func new(_ folder: String) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            let here = feed.hello.map { $0.folder + "/" } ?? ""
            let shown = !here.isEmpty && folder.hasPrefix(here) ? String(folder.dropFirst(here.count)) : folder
            if let refused {
                Text(verbatim: refused).foregroundStyle(Ink.failedText).accessibilityIdentifier("chat-agents-refused")
            } else if let made {
                Text("Made \(made): press Open beside it to say what it does.")
                    .accessibilityIdentifier("chat-agents-made")
            }
            if !shown.isEmpty {
                Text("A new one is a file in \(shown): its name, when to use it, its tools, then what it is.")
                    .font(.subheadline).foregroundStyle(Ink.secondary)
            }
            Button("New Sub-agent", systemImage: "plus") { Task { await make() } }
                .buttonStyle(.bordered).buttonBorderShape(.capsule).tint(.primary)
                .font(.subheadline.weight(.medium)).disabled(making)
                .accessibilityIdentifier("chat-agents-new")
        }
        .padding(.vertical, 8).listRowSeparator(.hidden, edges: .bottom)
    }

    /// The types over the connection that is there: with none, those told
    /// last stay, and it is said that nothing new came.
    private func read() async {
        // Its hello comes first, and this again with it.
        guard let asked = chat else { return }
        if toldFor != asked { (told, made, refused) = (nil, nil, nil) }
        problem = nil
        do {
            let answer = try await feed.session.request(["do": "look", "at": "agents"], again: false)
            take(answer, of: asked)
        } catch { if chat == asked { problem = why(error) } }
    }

    private func make() async {
        guard !making else { return }
        let asked = chat
        making = true
        defer { making = false }
        (refused, made) = (nil, nil)
        do {
            let answer = try await feed.session.request(["do": "new-agent"], again: false)
            take(answer, of: asked)
            if chat == asked { made = answer["made"]?["name"]?.string }
        } catch { if chat == asked { refused = why(error) } }
    }

    /// An answer that comes once another conversation is here is not its.
    private func take(_ answer: [String: ChatValue], of asked: String?) {
        guard chat == asked, answer["agents"] != nil else { return }
        (told, toldFor) = (.object(answer), asked)
    }

    private func why(_ error: Error) -> String {
        if case ChatFailure.refused(let words) = error { return ChatWords.sentences(words) }
        return String(localized: "\(feed.agentName) did not answer. Try again.")
    }
}

/// A type of sub-agent: what it is for, and the file that says it.
struct SubAgentType: Identifiable, Equatable {
    enum Place: String, CaseIterable, Identifiable {
        case project, user
        case own = "built-in"
        var id: Self { self }
        var title: LocalizedStringKey {
            switch self {
            case .project: "This project"
            case .user: "Yours"
            case .own: "Built in"
            }
        }
    }

    let id: Int
    let name, about, path, shown: String
    let place: Place
    let model, tools: String?
    /// Where it leads, for a link out of the folder it stands in; empty for
    /// one that leads nowhere.
    let link: String?

    var opens: Bool { link == nil && path.hasPrefix("/") }

    static func told(_ answer: ChatValue) -> [SubAgentType] {
        (answer["agents"]?.array ?? []).prefix(300).enumerated().compactMap { at, type in
            guard let name = type["name"]?.string, !name.isEmpty else { return nil }
            func words(_ member: String) -> String { type[member]?.string ?? "" }
            return SubAgentType(
                id: at, name: name, about: words("about"), path: words("path"), shown: words("shown"),
                place: Place(rawValue: words("kind")) ?? .own, model: words("model").nilIfEmpty,
                tools: words("tools").nilIfEmpty, link: type["link"]?.string)
        }
    }
}
