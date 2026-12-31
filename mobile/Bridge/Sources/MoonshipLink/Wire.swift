import Foundation

/// A new, mutually authenticated QUIC stream begins with a protocol
/// version and exactly one capability. Terminal bytes are the existing
/// Bridge protocol. Control messages are length-prefixed JSON, never
/// shell commands. Media has a separate stream and a binary framing.
public enum LinkChannel: UInt8, Sendable, Codable {
    case terminal = 1
    case latency, directory, displays, video, input, browser, resume, servers, openLink, files, network, through,
        reach
    /// The computer's simulators and emulators, as `moonship bridge devices`
    /// speaks of them: a message each, and the pictures of those that are
    /// watched between them.
    case devices = 17

    private static let prefix = Data("MSDIRECT".utf8) + Data([1])
    public var preface: Data { Self.prefix + Data([rawValue]) }
    public static var length: Int { prefix.count + 1 }

    public static func parse(_ data: Data) throws -> Self {
        guard data.count == length, data.starts(with: prefix),
            let raw = data.last, let value = Self(rawValue: raw)
        else { throw LinkFailure.invalid }
        return value
    }
}

/// Only web URLs can cross the open-link capability. Validate the original
/// text before Foundation has a chance to repair malformed input.
public struct WebAddress: Equatable, Sendable {
    public let url: URL
    public init?(_ text: String) {
        guard !text.isEmpty, text.utf8.count < 8192,
            !text.contains("\\"), !text.contains(where: \.isWhitespace),
            !text.contains("%00"),
            let parts = URLComponents(string: text),
            let unescapedHost = parts.percentEncodedHost?.removingPercentEncoding,
            !unescapedHost.contains(where: \.isWhitespace),
            !unescapedHost.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
            !text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
            let scheme = parts.scheme?.lowercased(), scheme == "http" || scheme == "https",
            text.prefix(scheme.count + 3).lowercased() == scheme + "://",
            parts.user == nil, parts.password == nil, (1...65535).contains(parts.port ?? 80),
            let host = parts.host, !host.isEmpty, !host.contains(where: \.isWhitespace),
            !host.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
            !host.contains(where: { "/\\@?#".contains($0) }),
            let url = parts.url, url.host?.isEmpty == false, url.absoluteString.utf8.count < 8192
        else { return nil }
        self.url = url
    }
}

public enum LinkMessage {
    public static let limit = 1 << 20
    public static func encode<T: Encodable>(_ message: T) throws -> Data {
        let data = try JSONEncoder().encode(message)
        guard !data.isEmpty && data.count <= limit else { throw LinkFailure.overflow }
        var length = UInt32(data.count).bigEndian
        return Swift.withUnsafeBytes(of: &length) { Data($0) } + data
    }
    public static func size(_ header: Data, maximum: Int = limit) throws -> Int {
        guard header.count == 4 else { throw LinkFailure.invalid }
        let count = header.reduce(0) { ($0 << 8) | Int($1) }
        guard (1...max(1, maximum)).contains(count), maximum > 0 else { throw LinkFailure.overflow }
        return count
    }
}
