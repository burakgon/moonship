import Foundation

/// All of a conversation goes on on another computer, with its code (0.52): a Moonship is asked for it
/// that has the way to both.
public struct CarryOrder: Encodable, Equatable, Sendable {
    public struct From: Encodable, Equatable, Sendable {
        /// The computer's name with the one that is asked; empty for that one itself.
        public let on: String
        public let terminal: TerminalID
    }
    public struct To: Encodable, Equatable, Sendable {
        public let on: String
        /// The account it goes on through there: that computer chooses where it is nil.
        public let profile: String?
    }

    public let from: From
    public let to: To
    /// The files with a key in them that the person said go along.
    public var `private`: [String]?
    /// "continue" is said there at once.
    public var go: Bool?

    public init(from: String, terminal: TerminalID, to: String, profile: String?) {
        self.from = From(on: from, terminal: terminal)
        self.to = To(on: to, profile: profile)
    }

    var text: String {
        get throws { String(decoding: try JSONEncoder().encode(self), as: UTF8.self) }
    }

    /// What is pressed once is one, however often it is asked.
    public static var key: String { UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased() }
}

/// What would go, and where to, before anything does.
public struct CarryLook: ProjectResponse, Equatable {
    public struct Code: Decodable, Equatable, Sendable {
        public struct File: Decodable, Equatable, Sendable { public let path: String }
        public let name: String
        public let branch: String?
        public let commits, changed: Int?
        public let `private`: [File]?
    }
    public struct Place: Decodable, Equatable, Sendable {
        /// "in" a project there, or "made" for it.
        public let how: String
        public let folder: String
    }

    let version: Int
    public let size: Double?
    /// What runs in the background here, and stays.
    public let behind: [String]?
    public let code: Code?
    public let place: Place?
    /// It cannot go.
    public let why: String?

    /// One that cannot go, for `why`.
    public static func cannot(_ why: String) -> Self {
        Self(version: 1, size: nil, behind: nil, code: nil, place: nil, why: why)
    }

    func validate() throws {}
}

private struct CarryBegun: ProjectResponse {
    let version: Int
    func validate() throws {}
}

extension Bridge {
    public func looked(_ order: CarryOrder) async throws -> CarryLook {
        try await project("carry-look", args: [order.text])
    }

    /// Answers once the conversation says that it is on its way. It is never asked again by itself.
    public func carry(_ order: CarryOrder, key: String) async throws {
        let _: CarryBegun = try await project("carry", args: [key, order.text])
    }

    /// Goes on with a conversation that is named by its agent and its id alone.
    public func resume(agent: String, id: String, chat: Bool) async throws -> TerminalID {
        let result: ProjectLaunch = try await project("resume", args: [agent, id] + (chat ? ["chat"] : []))
        return result.terminal
    }
}
