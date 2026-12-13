import Foundation
import Testing

@testable import MoonshipBridge

@Test func savedConversationRejectsMixedFilesAndUntrustedArguments() throws {
    let id = String(repeating: "c", count: 64)
    let session = "203ae38f-2a08-4fa1-bb59-279b556d2353"
    let row: [String: Any] = ["id": id, "title": "Topic", "project": "Observatory", "modified": 1_810_000_000]
    func rows(_ items: [[String: Any]]) throws -> [SavedConversation] {
        try SavedConversation.decodeList(JSONSerialization.data(withJSONObject: items), program: .claude)
    }
    let selected = try #require(rows([row]).first)
    #expect(throws: BridgeFailure.malformed) { _ = try rows([row, row]) }
    #expect(throws: BridgeFailure.malformed) {
        _ = try rows([row.merging(["id": String(repeating: "'", count: 64)]) { $1 }])
    }
    let message = ["role": "assistant", "text": "Response"]
    func page(
        key: String = id, token: String = session, folder: String = "/tmp/Observatory",
        messages: [[String: String]] = [message]
    ) throws -> SavedConversation.Transcript {
        let object: [String: Any] = [
            "key": key, "session": token, "folder": folder, "partial": false, "messages": messages,
        ]
        return try selected.decode(JSONSerialization.data(withJSONObject: object))
    }
    #expect(try page().messages.map(\.text) == ["Response"])
    #expect(throws: BridgeFailure.malformed) { _ = try page(key: String(repeating: "e", count: 64)) }
    for invalid in ["", "--help", session + " more", session + "\u{0}", "/tmp/project", session.uppercased()] {
        #expect(throws: BridgeFailure.malformed) { _ = try page(token: invalid) }
    }
    for invalid in ["", "../Observatory", "/tmp/../Observatory", "/tmp/Other", "/a\nb/Observatory", "//Observatory"] {
        #expect(throws: BridgeFailure.malformed) { _ = try page(folder: invalid) }
    }
    for role in ["system", "tool", "developer", "unknown", ""] {
        #expect(throws: BridgeFailure.malformed) { _ = try page(messages: [["role": role, "text": "Hidden"]]) }
    }
    #expect(throws: BridgeFailure.malformed) { _ = try page(messages: Array(repeating: message, count: 65)) }
    #expect(throws: BridgeFailure.malformed) {
        _ = try page(messages: [["role": "user", "text": String(repeating: "🌙", count: 8200)]])
    }
}
