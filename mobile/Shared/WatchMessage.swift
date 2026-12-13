import Foundation

/// The watch has no SSH session. It asks the phone for an in-memory view.
/// Tokens identify a single verified Keeper. A reply additionally requires
/// the current turn and its permission level to match the reviewed message.
struct WatchMessage: Codable, Sendable {
    static let version = 1
    static let limit = 48 * 1024
    static let textLimit = 2048
    var protocolVersion = version
    var action: Action
    var target: String?
    var revision: String?
    var body: String?
    var key: UUID?

    enum Action: String, Codable, Sendable { case list, read, respond }

    var valid: Bool {
        guard protocolVersion == Self.version else { return false }
        switch action {
        case .list: return target == nil && revision == nil && body == nil && key == nil
        case .read: return target?.utf8.count == 44 && revision == nil && body == nil && key == nil
        case .respond:
            guard let body, body.utf8.count <= Self.textLimit,
                !body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                !body.contains("\u{0}")
            else { return false }
            return target?.utf8.count == 44 && revision?.utf8.count == 44 && key != nil
        }
    }
}

struct WristActivity: Codable, Sendable, Identifiable, Hashable {
    enum Phase: String, Codable, Sendable {
        case waiting, working, done, failed, idle
        var priority: Int {
            switch self {
            case .waiting: 0
            case .failed: 1
            case .working: 2
            case .done: 3
            case .idle: 4
            }
        }
    }
    let id: String
    let host: String
    let label: String
    let phase: Phase
}

struct WristDetail: Codable, Sendable, Equatable {
    enum Action: String, Codable, Sendable { case ask, clarify, clarifyTask, readOnly }
    let target: String
    let revision: String
    let message: String
    let phase: WristActivity.Phase
    let shortened: Bool
    let action: Action
}

struct WatchResult: Codable, Sendable {
    enum Status: String, Codable, Sendable {
        case ok, off, phone, offline, changed, busy, sent, unknown, unavailable
    }
    let status: Status
    var rows: [WristActivity] = []
    var detail: WristDetail?
    var more = false

    static func status(_ value: Status) -> WatchResult { WatchResult(status: value) }
}

/// No queued delivery, credentials, file paths or cached command output.
enum WatchWire {
    static func encode<T: Encodable>(_ value: T) throws -> Data {
        let encoder = PropertyListEncoder()
        encoder.outputFormat = .binary
        let data = try encoder.encode(value)
        guard data.count <= WatchMessage.limit else { throw CocoaError(.coderInvalidValue) }
        return data
    }

    static func decode<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        guard !data.isEmpty, data.count <= WatchMessage.limit else { throw CocoaError(.coderInvalidValue) }
        return try PropertyListDecoder().decode(type, from: data)
    }

    static func clipped(_ text: String, bytes: Int) -> String {
        guard text.utf8.count > bytes else { return text }
        guard bytes >= 6 else { return "" }
        return String(decoding: text.utf8.prefix(bytes - 6), as: UTF8.self) + "…"
    }
}
