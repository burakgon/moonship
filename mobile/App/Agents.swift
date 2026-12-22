import AVFAudio
import MoonshipBridge
import NaturalLanguage
import SwiftUI

struct ModelChoice: Equatable, Identifiable {
    let id, title, standard: String
    let efforts: [String]

    static func parse(_ data: String) -> [Self] {
        var ids = Set<String>()
        return data.split(separator: "\n").compactMap { row in
            let fields = row.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard fields.count == 4, !fields[0].isEmpty, ids.insert(fields[0]).inserted else { return nil }
            return Self(
                id: fields[0], title: fields[1], standard: fields[2],
                efforts: fields[3].split(separator: ",").map(String.init))
        }
    }

    func setting(provider: String, level: String) -> String {
        guard efforts.contains(level) else { return id }
        return provider == "agy" ? id + "-" + level + "@" + level : id + "@" + level
    }
}

extension Turn {
    var pending: Bool { state == .running || state == .queued || state == .stopping }
    var label: LocalizedStringKey {
        switch state {
        case .running: "Working"
        case .answered: "Answered"
        case .failed: "Failed"
        case .cancelled: "Stopped"
        case .queued: "Queued"
        case .needsInput: "Needs a reply"
        case .paused: "Paused"
        case .clarified: "Clarified"
        case .stopping: "Stopping"
        }
    }
}

/// Keep the idempotency key for the same unsent request, even if the
/// confirmation was lost while switching networks. Never retry on a timer.
@MainActor @Observable
final class AgentDraft {
    struct Message: Equatable, Codable, Sendable {
        let parent: TerminalID
        let program, model, body: String
        let edits: Bool
        let reply: String?
        // Optional so drafts encrypted by earlier versions still decode.
        var separate: Bool?
        var following: String?
    }
    struct Attempt: Codable, Sendable, Equatable {
        let message: Message
        let key: String
    }
    @ObservationIgnored weak var owner: Terminal?
    var text = "" { didSet { owner?.scheduleDraft(.agent) } }
    var files = [AttachmentReference]() { didSet { owner?.scheduleDraft(.agent) } }
    var body: String {
        ([text] + files.map(\.quoted)).filter { !$0.isEmpty }.joined(separator: "\n")
    }

    var fileQuery: String? {
        let start = text.lastIndex(where: \.isWhitespace).map { text.index(after: $0) } ?? text.startIndex
        let token = text[start...]
        guard token.first == "@", !token.dropFirst().contains("@") else { return nil }
        return String(token.dropFirst())
    }

    func mention(_ file: AttachmentReference, replacing query: String) {
        guard let current = fileQuery, current.utf8.elementsEqual(query.utf8) else { return }
        if let index = files.firstIndex(where: { $0.id == file.id }) {
            files[index] = file
        } else {
            files.append(file)
        }
        text.removeLast(query.count + 1)
    }

    func appendScreen(_ output: String) {
        guard !output.isEmpty else { return }
        if !text.isEmpty && !text.hasSuffix("\n") { text += "\n" }
        text += output + "\n"
    }

    var editing = false
    var separate = false
    var provider = ""
    var model = ""
    var effort = ""
    var target: TerminalID?
    var initialized = false
    struct Returned {
        let question: String
        let task: Bool
    }
    var recalled = [TerminalID: Returned]()

    func restore(_ id: TerminalID, answering: Bool) -> Bool {
        guard !answering, target == id, body.isEmpty, let item = recalled.removeValue(forKey: id) else { return false }
        text = item.question
        editing = item.task
        last = nil
        return true
    }
    var sending = false
    private(set) var last: Attempt?
    // Following a turn and answering a clarification on the very same
    // turn have different permissions. Preserve both identity and intent.
    private struct Recipient: Equatable {
        let terminal: TerminalID?
        let program: String
        let question: String?
        let following: String?
    }
    private var destination: Recipient?
    private func recipient(_ receipt: String?, following: String? = nil) -> Recipient {
        Recipient(terminal: target, program: target == nil ? provider : "", question: receipt, following: following)
    }
    func bindQuestion(_ receipt: String?, following: String? = nil) {
        if body.isEmpty {
            destination = nil
        } else if destination == nil {
            destination = recipient(receipt, following: following)
        }
    }
    func hasMoved(from receipt: String?, following: String? = nil) -> Bool {
        guard !body.isEmpty, let destination else { return false }
        return destination != recipient(receipt, following: following)
    }
    func moveHere(_ receipt: String?, following: String? = nil) {
        destination = recipient(receipt, following: following)
        editing = false
        last = nil
    }

    func review(_ draft: SavedDraft) {
        // The editor opens in Ask even when the previous request allowed edits.
        // The user must choose the destination and grant Task again.
        editing = false
        last = draft.attempt?.message.body.utf8.elementsEqual(draft.text.utf8) == true ? draft.attempt : nil
        if let message = last?.message {
            let prior = message.program.hasPrefix("@") ? TerminalID(message.program.dropFirst()) : nil
            destination = Recipient(
                terminal: prior, program: prior == nil ? message.program : "", question: message.reply,
                following: message.following)
        } else {
            destination = nil
        }
        separate = last?.message.separate == true
        files = []
        text = draft.text
    }

    func request(for message: Message, human: Bool = false) -> Request {
        let same = last?.message == message && last?.message.body.utf8.elementsEqual(message.body.utf8) == true
        let key = same ? last?.key ?? UUID().uuidString : UUID().uuidString
        last = Attempt(message: message, key: key)
        owner?.scheduleDraft(.agent, immediate: true)
        if let reply = message.reply {
            if human { return .humanReply(message.parent, reply, message.body, key) }
            return .reply(message.parent, reply, message.body, key)
        }
        if let receipt = message.following {
            return .continueConversation(
                parent: message.parent, receipt: receipt, task: message.edits, text: message.body, key: key)
        }
        if message.separate == true {
            return .askTab(
                parent: message.parent, agent: message.program, model: message.model, task: message.edits,
                text: message.body, key: key)
        }
        return .ask(
            parent: message.parent, agent: message.program, model: message.model,
            task: message.edits, text: message.body, key: key)
    }

    func sent() {
        text = ""
        files = []
        editing = false
        separate = false
        destination = nil
        last = nil
    }
}
