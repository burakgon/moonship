import Foundation

/// A requested local session. A list item holds a display name, preview
/// and opaque file identity. It grants no capability to write to a shell.
public struct SavedConversation: Hashable, Sendable, Identifiable {
    public enum Program: String, CaseIterable, Sendable {
        case codex, claude, opencode, pi
        public var name: String {
            switch self {
            case .codex: "Codex"
            case .claude: "Claude Code"
            case .opencode: "OpenCode"
            case .pi: "Pi"
            }
        }

        fileprivate func accepts(_ id: String) -> Bool {
            if self == .opencode {
                let body = id.utf8.dropFirst(4)
                return id.hasPrefix("ses_") && body.count == 26
                    && body.prefix(12).allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
                    && body.suffix(14).allSatisfy {
                        (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0)
                    }
            }
            return UUID(uuidString: id)?.uuidString.lowercased() == id
        }

        fileprivate func resume(_ id: String) -> [String] {
            switch self {
            case .codex: ["codex", "resume", id]
            case .claude: ["claude", "--resume", id]
            case .pi, .opencode: [rawValue, "--session", id]
            }
        }
    }

    private struct Row: Decodable {
        let id, project, title: String
        let modified: Int
    }

    public struct Message: Decodable, Sendable, Equatable {
        public enum Role: String, Decodable, Sendable { case user, assistant }
        public let role: Role
        public let text: String
    }

    public struct Transcript: Decodable, Sendable, Equatable {
        fileprivate let key: String
        public let session, folder: String
        public let partial: Bool
        public let messages: [Message]

        fileprivate var valid: Bool {
            let path = folder.split(separator: "/", omittingEmptySubsequences: false)
            return folder.hasPrefix("/") && folder.utf8.count <= 4096
                && !folder.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
                && !folder.contains("//") && !path.contains(".") && !path.contains("..")
                && messages.count <= 64
                && messages.allSatisfy { !$0.text.isEmpty && $0.text.utf8.count <= 32768 && !$0.text.utf8.contains(0) }
                && messages.reduce(0) { $0 + $1.text.utf8.count } <= 192 << 10
        }
    }

    public let id, title, project: String
    public let program: Program
    public let modified: Date

    private static var unavailable: BridgeFailure {
        .remote(String(localized: "Couldn’t read this conversation. Check Python 3 and refresh the list."))
    }

    private enum Action: String { case list, read, follow, verify }
    private static func command(_ program: Program, _ key: String, _ action: Action) -> String {
        let script = program == .opencode ? ConversationReader.openCode : ConversationReader.script
        return "exec python3 -I -S -c " + Shell.quote(script) + " "
            + program.rawValue + " " + Shell.quote(key) + " " + action.rawValue + " 2>/dev/null"
    }

    static func decodeList(_ data: Data, program: Program) throws -> [Self] {
        guard data.count <= 32768, let rows = try? JSONDecoder().decode([Row].self, from: data), rows.count <= 12,
            Set(rows.map(\.id)).count == rows.count
        else { throw BridgeFailure.malformed }
        return try rows.map { row in
            guard row.id.utf8.count == 64,
                row.id.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }),
                (1_577_836_800...4_102_444_800).contains(row.modified),
                !row.project.isEmpty, row.project.utf8.count <= 640, row.title.utf8.count <= 560,
                !row.project.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
                !row.title.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
            else { throw BridgeFailure.malformed }
            return Self(
                id: row.id, title: row.title, project: row.project, program: program,
                modified: Date(timeIntervalSince1970: TimeInterval(row.modified)))
        }
    }

    public static func recent(_ program: Program, on ssh: SSHSession) async throws -> [Self] {
        do {
            let data = try await ssh.run(command(program, "", .list), limit: 32768, seconds: 10)
            try Task.checkCancellation()
            return try decodeList(data, program: program)
        } catch BridgeFailure.remote { throw unavailable }
    }

    func decode(_ data: Data) throws -> Transcript {
        guard data.count <= 512 << 10,
            let value = try? JSONDecoder().decode(Transcript.self, from: data), value.key == id,
            value.valid, program.accepts(value.session),
            (value.folder.split(separator: "/").last.map { String($0.unicodeScalars.prefix(160)) } ?? "/") == project
        else { throw BridgeFailure.malformed }
        return value
    }

    /// A single cancellable SSH channel owns one open file. Only a change to
    /// visible text produces a new snapshot. The remote reader stops on EOF.
    public func read(
        on ssh: SSHSession, follow: Bool = false,
        update: @MainActor @Sendable (Transcript) -> Void
    ) async throws {
        let pipe = try await ssh.open(.execute(Self.command(program, id, follow ? .follow : .read)))
        let first = pipe.expire(after: 12)
        let limit = pipe.expire(after: 320)
        defer {
            first.cancel()
            limit.cancel()
            pipe.close()
        }
        try await withTaskCancellationHandler {
            var line = Data()
            var received = false
            var status: Int?
            for try await event in pipe.output {
                try Task.checkCancellation()
                switch event {
                case .bytes(let bytes):
                    var rest = bytes[...]
                    while !rest.isEmpty {
                        let stop = rest.firstIndex(of: 10) ?? rest.endIndex
                        guard rest[..<stop].count <= (512 << 10) - line.count else { throw BridgeFailure.overflow }
                        line.append(contentsOf: rest[..<stop])
                        if stop == rest.endIndex { break }
                        let page = try decode(line)
                        guard follow || !received else { throw BridgeFailure.malformed }
                        first.cancel()
                        received = true
                        await update(page)
                        line.removeAll(keepingCapacity: true)
                        rest = rest[rest.index(after: stop)...]
                    }
                case .status(let value): status = value
                case .stderr: break
                }
            }
            try Task.checkCancellation()
            guard status == 0, received, line.isEmpty else { throw Self.unavailable }
        } onCancel: {
            pipe.close()
        }
    }

    /// Never copy an executable, argument list or resume command from a log.
    /// Revalidate the selected file after confirmation and return the fixed
    /// argv accepted by Moonship's desktop resume policy.
    public func resumeRequest(for transcript: Transcript, on ssh: SSHSession) async throws -> Request {
        guard transcript.key == id, transcript.valid, program.accepts(transcript.session) else {
            throw BridgeFailure.malformed
        }
        let result: Data
        do {
            result = try await ssh.run(Self.command(program, id, .verify), limit: 8192, seconds: 10)
        } catch BridgeFailure.remote { throw Self.unavailable }
        try Task.checkCancellation()
        guard let facts = try? JSONDecoder().decode([String].self, from: result),
            facts == [id, transcript.session, transcript.folder]
        else { throw Self.unavailable }
        return .open(program.resume(transcript.session), transcript.folder)
    }
}
