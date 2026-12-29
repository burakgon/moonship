import Foundation

/// A film or a sound that a conversation has (0.54): a file that an answer names, that a message went with, or that a
/// turn made. A player asks for it a stretch at a time, from where it is.
public struct ChatMedia: Sendable, Equatable, Identifiable {
    public enum Play: String, Sendable { case film, sound }

    /// The item that tells of it, and which of its files it is.
    public let item: String
    public let n: Int
    public let file, name, type: String
    public let play: Play
    public let bytes: Int
    /// How long it is, in milliseconds, and how large a film is; none where its file does not say.
    public let ms: Int?
    public let width, height: Double?
    /// How the words of an answer write it.
    public let written: String?

    public var id: String { item + "/" + String(n) }

    init?(_ value: ChatValue, at place: Int, of item: String) {
        guard let play = value["play"]?.string.flatMap(Play.init), let file = value["file"]?.string, !file.isEmpty,
            let type = value["type"]?.string, let bytes = value["bytes"]?.int, bytes > 0
        else { return nil }
        (self.item, self.play, self.file, self.type, self.bytes) = (item, play, file, type, bytes)
        n = value["n"]?.int ?? place
        name = value["name"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? file.split(separator: "/").last.map(String.init) ?? file
        ms = value["ms"]?.int.flatMap { $0 > 0 ? $0 : nil }
        let size = (value["w"]?.number ?? 0, value["h"]?.number ?? 0)
        (width, height) = size.0 >= 1 && size.1 >= 1 ? (size.0, size.1) : (nil, nil)
        written = value["as"]?.string
    }

    static func list(_ value: ChatValue?, of item: String) -> [ChatMedia] {
        (value?.array ?? []).prefix(20).enumerated().compactMap { ChatMedia($1, at: $0, of: item) }
    }
}

extension ChatItem {
    /// What plays of an answer or a message.
    public var media: [ChatMedia] { ChatMedia.list(self["media"], of: id) }
    /// Of a turn: what its steps made and its answer does not name.
    public var ranMedia: [ChatMedia] { ChatMedia.list(self["ran"]?["media"], of: id) }
}

/// A stretch of such a file.
public struct ChatMediaPart: Sendable {
    public let data: Data
    /// How large the whole is, and where this begins.
    public let bytes, from: Int
    /// Another than before: the file was written anew, and what came of it is of the old one.
    public let stamp: String
}

extension ChatSession {
    /// A stretch of what `item` tells of as number `n`, from `from` on. The same `key` is what `drop` gives it up by.
    public func media(_ one: ChatMedia, from: Int, most: Int, key: String = UUID().uuidString) async throws -> ChatMediaPart {
        let told = try await request(
            ["do": "media", "id": one.item, "n": one.n, "from": from, "most": most], key: key)
        guard let data = told["data"]?.string.flatMap({ Data(base64Encoded: $0) }), let bytes = told["bytes"]?.int, bytes >= 0 else {
            throw ChatFailure.malformed
        }
        return ChatMediaPart(data: data, bytes: bytes, from: told["from"]?.int ?? from, stamp: told["stamp"]?.string ?? "")
    }

    /// A picture of a film.
    public func still(of one: ChatMedia) async throws -> Data {
        let told = try await request(["do": "media", "id": one.item, "n": one.n, "still": true], again: false)
        guard let data = told["data"]?.string.flatMap({ Data(base64Encoded: $0) }), !data.isEmpty else { throw ChatFailure.malformed }
        return data
    }
}
