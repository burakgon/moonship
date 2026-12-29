import CoreSpotlight
import MoonshipBridge
import SwiftUI

/// What another app shared into Moonship (`SystemIntake`), on its way to the field it was meant for.
@MainActor @Observable
final class SharedArrivals {
    static let shared = SharedArrivals()

    /// Moonship was locked as it was shared: now it is asked where it goes.
    private(set) var asks = [SystemIntake]()
    @ObservationIgnored private let folder: URL?
    @ObservationIgnored private let group: SystemGroup
    /// Two windows that come to the front at once take one after the other.
    @ObservationIgnored private let takes = DispatchQueue(label: "moonship.intake", qos: .userInitiated)
    /// Something was left while Moonship was in front.
    private(set) var calls = 0
    /// Those that were taken in this run: one that could not be thrown away is not taken again.
    @ObservationIgnored private var taken = Set<UUID>()
    /// The files of the last one go into their field, one after the other.
    @ObservationIgnored private(set) var reading: Task<Void, Never>?

    init(folder: URL? = SystemIntake.folder(in: .applicationSupportDirectory), group: SystemGroup = .shared) {
        (self.folder, self.group) = (folder, group)
        SystemIntake.hear { [weak self] in self?.calls += 1 }
    }

    /// Looks for what waits, as a window is in front and unlocked. One is gone from the folder only once it stands in
    /// a field, which this phone keeps.
    func look(in fleet: Fleet) async {
        // Written on an alert, whose conversation could not be told.
        if !AlertActs.left.isEmpty {
            let words = AlertActs.left
            AlertActs.left = []
            fleet.keep(ChatWriting.joined(words), for: nil)
        }
        guard let folder else { return }
        await withCheckedContinuation { done in
            takes.async { [group] in
                SystemIntake.receive(into: folder, by: group)
                done.resume()
            }
        }
        // The window that asked has gone from the front meanwhile: the next one finds it in the folder.
        guard !Task.isCancelled else { return }
        for intake in SystemIntake.waiting(in: folder) where !taken.contains(intake.id) {
            if intake.target == .asks {
                if !asks.contains(where: { $0.id == intake.id }) { asks.append(intake) }
            } else {
                put(intake, to: intake.target, in: fleet)
            }
        }
    }

    func choose(_ target: SystemIntake.Target, for intake: SystemIntake, in fleet: Fleet) {
        asks.removeAll { $0.id == intake.id }
        put(intake, to: target, in: fleet)
    }

    /// It is wanted nowhere.
    func drop(_ intake: SystemIntake) {
        asks.removeAll { $0.id == intake.id }
        taken.insert(intake.id)
        if let folder { intake.remove(from: folder) }
    }

    /// Later: it is asked again as Moonship is opened next.
    func later() { asks = [] }

    /// Of the very type that a field takes. A list of others would be made into these only as the app runs, which cannot
    /// be done for what is to be run: it ended the app.
    private static func read(_ name: String, at place: URL) -> () async throws -> Attachment {
        {
            // Apart from the screen: a film is large.
            let bytes = try await Task.detached { try Data(contentsOf: place) }.value
            return Attachment(bytes: bytes, name: name)
        }
    }

    private func put(_ intake: SystemIntake, to target: SystemIntake.Target, in fleet: Fleet) {
        guard let folder else { return }
        taken.insert(intake.id)
        let files = intake.files.enumerated().map { number, name in Self.read(name, at: intake.file(number, in: folder)) }
        let field: FileTarget
        switch target {
        case .chat(let chat, let token) where fleet.stands(chat):
            let feed = fleet.feed(of: chat)
            if let feed {
                _ = feed.add(intake.text)
                field = feed.target()
            } else {
                let writing = ChatWriting.of(chat)
                writing.text = ChatWriting.joined([writing.text, intake.text])
                field = FileTarget(
                    reading: { _ in }, add: { writing.attached.append($0) }, failed: { fleet.notice = $0 })
            }
            Incoming.shared.destination = .notification(token)
        case .chat, .newWork, .asks:
            // What was being written waits, whole, and comes back after this.
            fleet.startDraft.leave()
            fleet.startWorkspace()
            fleet.startDraft.words = intake.text
            field = fleet.startDraft.target()
            if case .chat = target {
                fleet.notice = String(localized: "The conversation it was meant for is not open any more. It stands in New Work.")
            }
        }
        let reads = field.take(files)
        reading = Task {
            await reads.value
            KeptFiles.settle()
            // Once what was read is on this phone's disk, by the order of that queue.
            ChatOutbox.disk.async { intake.remove(from: folder) }
        }
    }
}

extension Fleet {
    private func terminal(of chat: String) -> (host: Computer, id: TerminalID)? {
        for host in computers {
            for talks in [host.layout.chats, host.layout.talks] {
                if let id = talks.first(where: { $0.value == chat })?.key { return (host, id) }
            }
        }
        return nil
    }

    /// The conversation is on a computer here, or may be on one that did not answer yet.
    func stands(_ chat: String) -> Bool { terminal(of: chat) != nil || computers.contains { !$0.online } }

    /// Whoever shows it already.
    func feed(of chat: String) -> ChatFeed? {
        terminal(of: chat).flatMap { $0.host.terminals[$0.id]?.openChat }.flatMap { $0.writing.chat == chat ? $0 : nil }
    }

    /// An address of the app was opened, by a widget, by the phone's search or by another app: it leads somewhere,
    /// or fills a page. It never does anything.
    static func open(_ url: URL) {
        do {
            if let link = try StartLink(url) { return Incoming.shared.destination = .link(link) }
        } catch {
            return Incoming.shared.destination = .refused(StartLink.says(error))
        }
        switch SystemLink(url) {
        case .begin: Incoming.shared.destination = .newWork
        case .plans: Incoming.shared.destination = .plans
        case .open(let token): Incoming.shared.destination = .notification(token)
        case nil: break
        }
    }

    /// What was said to a conversation outside of the app, and agreed to there: it goes once, as from its field.
    func send(_ words: String, to terminal: Terminal) {
        guard let chat = terminal.conversation, terminal.facts.exitStatus == nil else {
            return keep(words, for: terminal.conversation)
        }
        terminal.goOnWithChat()
        let feed = terminal.chatFeed()
        Task {
            // Whether a card asks is known once it has told: then what is said waits behind that.
            for _ in 0..<50 where !feed.ready && !feed.ended { try? await Task.sleep(for: .milliseconds(100)) }
            guard !feed.ready || terminal.chatTakesWords else { return keep(words, for: chat) }
            feed.send(words, after: !feed.ready || feed.asked != nil, chat: chat)
        }
    }

    /// Words that reached nobody stand where they were meant for, or on the clipboard of nobody: never lost.
    func keep(_ words: String, for chat: String?) {
        if let chat {
            if let feed = feed(of: chat) {
                _ = feed.add(words)
            } else {
                let writing = ChatWriting.of(chat)
                writing.text = ChatWriting.joined([writing.text, words])
            }
            notice = String(localized: "It was not sent. Your words stand in the field of the conversation.")
        } else {
            startDraft.leave()
            startWorkspace()
            startDraft.words = words
            notice = String(localized: "It was not sent. Your words stand in New Work.")
        }
    }
}

/// Follows what comes from outside while a window is in front, and asks where something shared goes.
struct FollowsArrivals: ViewModifier {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase
    private let arrivals = SharedArrivals.shared

    func body(content: Content) -> some View {
        let open = fleet.acceptsNavigation && phase == .active
        content
            .task(id: open ? arrivals.calls : nil) { if open { await arrivals.look(in: fleet) } }
            .sheet(
                item: Binding(
                    get: { open && fleet.panel == nil ? arrivals.asks.first : nil },
                    set: { if $0 == nil, fleet.acceptsNavigation { arrivals.later() } })
            ) { SharedWhere(intake: $0, fleet: fleet) }
            .modifier(LinkFills(fleet: fleet))
    }
}

/// "Where Does This Go?", as the sheet in another app asks it, where that could name nothing.
private struct SharedWhere: View {
    let intake: SystemIntake
    let fleet: Fleet
    @State private var sought = ""
    private let arrivals = SharedArrivals.shared

    var body: some View {
        let rows = SystemRoster.of(fleet, isLocked: false).rows.filter {
            $0.chat != nil && (sought.isEmpty || ($0.title + " " + $0.place).localizedStandardContains(sought))
        }
        NavigationStack {
            List {
                Section {
                    if !intake.text.isEmpty { Text(verbatim: intake.text).lineLimit(4) }
                    ForEach(Array(intake.files.enumerated()), id: \.offset) { _, name in
                        Label(name, systemImage: FieldFiles.symbol(name)).lineLimit(1).truncationMode(.middle)
                    }
                } footer: {
                    Text("It waits there as a draft. Nothing is sent.", tableName: "System")
                }
                Section {
                    Button("New Work", systemImage: "square.and.pencil") {
                        arrivals.choose(.newWork, for: intake, in: fleet)
                    }
                }
                Section {
                    ForEach(rows) { row in
                        Button {
                            arrivals.choose(.chat(row.chat ?? "", token: row.id), for: intake, in: fleet)
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: row.title)
                                Text(verbatim: row.place).font(.subheadline).foregroundStyle(Ink.secondary)
                            }
                        }
                    }
                } header: {
                    Text("Conversations", tableName: "System")
                }
            }
            .searchable(text: $sought, prompt: Text("Find a conversation", tableName: "System"))
            .navigationTitle(Text("Where Does This Go?", tableName: "System")).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Not Now") { arrivals.later() } }
                ToolbarItem(placement: .destructiveAction) {
                    Button("Delete", role: .destructive) { arrivals.drop(intake) }
                }
            }
        }
    }
}
