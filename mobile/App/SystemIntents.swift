import AppIntents
import SwiftUI

/// A conversation as Shortcuts, Siri and the phone's search name it. While Moonship is locked there is none.
struct ConversationEntity: AppEntity {
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Conversation")
    static let defaultQuery = ConversationQuery()

    /// The token its notification leads by.
    let id: String
    let title: String
    let place: String

    var displayRepresentation: DisplayRepresentation { .init(title: "\(title)", subtitle: "\(place)") }

    init(_ row: SystemRoster.Row) { (id, title, place) = (row.id, row.title, row.place) }
}

struct ConversationQuery: EntityStringQuery {
    @MainActor private var all: [ConversationEntity] {
        SystemNow.roster.map { $0.isLocked ? [] : $0.rows.map(ConversationEntity.init) } ?? []
    }

    func entities(for ids: [String]) async throws -> [ConversationEntity] { await all.filter { ids.contains($0.id) } }
    func entities(matching string: String) async throws -> [ConversationEntity] {
        await all.filter { ($0.title + " " + $0.place).localizedStandardContains(string) }
    }
    func suggestedEntities() async throws -> [ConversationEntity] { await Array(all.prefix(20)) }
}

/// What is known without opening Moonship: what it told last, with the time of that.
@MainActor enum SystemNow {
    static var roster: SystemRoster? { SystemTeller.shared.told ?? .read(in: SystemGroup.folder(SystemRoster.folder)) }

    /// What waits, in a sentence or two that can be spoken.
    static func says(_ roster: SystemRoster?, now: Date = .now, bundle: Bundle = .main) -> String {
        guard let roster else { return String(localized: "Open Moonship once, then I know your agents.", table: "System", bundle: bundle) }
        let waiting = roster.rows(.waiting, .failed)
        let old = roster.isOld(now) ? [SystemWords.asOf(roster.at, now: now, bundle: bundle) + "."] : []
        guard !waiting.isEmpty else {
            let working = roster.rows(.working).count
            let says = String(localized: "No agent waits for you.", table: "System", bundle: bundle)
            return (old + [says] + (working > 0 ? [SystemWords.working(working, bundle: bundle) + "."] : [])).joined(separator: " ")
        }
        let names = roster.isLocked ? [] : waiting.prefix(3).map { row in
            row.line.isEmpty ? row.title + "." : row.title + ": " + row.line
        }
        return (old + [SystemWords.waiting(waiting.count, bundle: bundle) + "."] + names).joined(separator: " ")
    }
}

struct BeginWork: AppIntent {
    static let title: LocalizedStringResource = "Begin New Work"
    static let description = IntentDescription("Opens the page of new work. Nothing is started by itself.")
    static let supportedModes: IntentModes = .foreground

    @Parameter(title: "Words", description: "What the work is about") var words: String?

    static var parameterSummary: some ParameterSummary { Summary("Begin new work with \(\.$words)") }

    @MainActor func perform() async throws -> some IntentResult {
        if let words, !words.allSatisfy(\.isWhitespace) {
            Incoming.shared.destination = .link(StartLink(words: words), byLink: false)
        } else {
            Incoming.shared.destination = .newWork
        }
        return .result()
    }
}

struct OpenConversation: OpenIntent {
    static let title: LocalizedStringResource = "Open Conversation"
    static let supportedModes: IntentModes = .foreground

    @Parameter(title: "Conversation") var target: ConversationEntity

    @MainActor func perform() async throws -> some IntentResult {
        Incoming.shared.destination = .notification(target.id)
        return .result()
    }
}

/// Says something to a conversation. It asks first, with the words and to whom; then Moonship opens there and sends it.
struct SayToConversation: AppIntent {
    static let title: LocalizedStringResource = "Send a Message"
    static let description = IntentDescription("Sends your words to a conversation, after you confirm them.")
    static let supportedModes: IntentModes = [.background, .foreground(.dynamic)]

    @Parameter(title: "Conversation") var target: ConversationEntity
    @Parameter(title: "Message", requestValueDialog: "What do you want to say?") var words: String

    static var parameterSummary: some ParameterSummary { Summary("Send \(\.$words) to \(\.$target)") }

    @MainActor func perform() async throws -> some IntentResult {
        guard !words.allSatisfy(\.isWhitespace) else { throw $words.needsValueError("What do you want to say?") }
        try await requestConfirmation(
            actionName: .send, dialog: IntentDialog("Send “\(words)” to \(target.title)?"))
        let chat = SystemNow.roster?.rows.first { $0.id == target.id }?.chat
        try await continueInForeground(alwaysConfirm: false)
        Incoming.shared.destination = .say(words, token: target.id, chat: chat, id: UUID())
        return .result()
    }
}

struct WhatWaits: AppIntent {
    static let title: LocalizedStringResource = "What Waits for Me"
    static let description = IntentDescription("Tells which agents wait for you, and as of when.")

    @MainActor func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let says = SystemNow.says(SystemNow.roster)
        return .result(value: says, dialog: IntentDialog(stringLiteral: says))
    }
}

struct MoonshipShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: BeginWork(), phrases: ["Begin new work in \(.applicationName)", "New work in \(.applicationName)"],
            shortTitle: "New Work", systemImageName: "square.and.pencil")
        AppShortcut(
            intent: WhatWaits(), phrases: ["What waits in \(.applicationName)", "Who waits for me in \(.applicationName)"],
            shortTitle: "What Waits for Me", systemImageName: "hand.raised")
        AppShortcut(
            intent: OpenConversation(),
            phrases: ["Open \(\.$target) in \(.applicationName)", "Open a conversation in \(.applicationName)"],
            shortTitle: "Open Conversation", systemImageName: "bubble.left")
        AppShortcut(
            intent: SayToConversation(), phrases: ["Send a message in \(.applicationName)"],
            shortTitle: "Send a Message", systemImageName: "paperplane")
    }
}
