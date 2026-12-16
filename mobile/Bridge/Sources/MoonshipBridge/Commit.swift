import Foundation

public enum CommitIssue: Error, Equatable, Sendable {
    case changed
    case unavailable(String)
    case message, unconfirmed, busy, update
}

/// Only a preview from this Bridge can authorize a write to the index it reviewed.
public struct StagedCommit: Sendable {
    public let branch, head: String
    public let paths: [String]
    public let hooks, signing: Bool
    fileprivate let token: Data
    fileprivate let request: CommitRequest

    public static func accepts(_ message: String) -> Bool {
        message.utf8.count <= 8192 && !message.utf8.contains(0) && !message.allSatisfy(\.isWhitespace)
    }

    func confirm(_ message: String, terminal: TerminalID, folder: String, connection: UUID) throws -> CommitRequest {
        guard terminal == request.terminal, connection == request.connection,
            GitReview.hash(Data(folder.utf8)) == request.folder
        else { throw CommitIssue.changed }
        guard Self.accepts(message) else { throw CommitIssue.message }
        var call = request
        call.confirmation = (token, message)
        return call
    }
}

public struct CommitRequest: Sendable {
    let terminal: TerminalID
    let folder: Data
    let connection: UUID
    fileprivate var confirmation: (Data, String)?
    var readOnly: Bool { confirmation == nil }

    init(_ terminal: TerminalID, folder: String, connection: UUID) throws {
        guard terminal > 0, folder.utf8.first == 47, !folder.utf8.contains(0) else { throw BridgeFailure.malformed }
        self.terminal = terminal
        self.folder = GitReview.hash(Data(folder.utf8))
        self.connection = connection
    }

    func encode(into w: inout Writer) {
        w.tag(57, terminal)
        w.blob(folder)
        if let (token, message) = confirmation {
            w.u32(1)
            w.blob(token)
            w.string(message)
        } else {
            w.u32(0)
        }
    }

    // These strings appear verbatim in a confirmation. Reject invisible
    // separators and directional controls rather than masking the name.
    private func visible(_ text: String) -> Bool {
        !text.allSatisfy(\.isWhitespace) && text.utf8.count <= 4096
            && !text.unicodeScalars.contains {
                $0.properties.generalCategory == .control || (0x2028...0x202e).contains($0.value)
                    || (0x2066...0x2069).contains($0.value)
            }
    }

    private func read(_ bytes: Data, expecting expected: UInt8) throws -> Reader {
        guard bytes.count <= 1 << 20 else { throw BridgeFailure.malformed }
        var r = Reader(bytes)
        let tag = try r.u8()
        if tag == 0 {
            let code = try r.u32()
            let reason = try r.string()
            guard r.available == 0, visible(reason) else { throw BridgeFailure.malformed }
            switch code {
            case 1: throw CommitIssue.changed
            case 2: throw CommitIssue.unavailable(reason)
            case 3: throw CommitIssue.message
            case 4: throw CommitIssue.unconfirmed
            case 5: throw CommitIssue.busy
            default: throw BridgeFailure.malformed
            }
        }
        guard tag == expected else { throw BridgeFailure.malformed }
        return r
    }

    func preview(_ bytes: Data) throws -> StagedCommit {
        var r = try read(bytes, expecting: 1)
        let token = try r.blob()
        let branch = try r.string()
        let head = try r.string()
        let flags = try r.u32()
        let count = try r.u32()
        guard token.count == 32, visible(branch),
            head.isEmpty || ((7...64).contains(head.utf8.count) && head.allSatisfy { $0.isASCII && $0.isHexDigit }),
            flags <= 3, (1...10_000).contains(count)
        else { throw BridgeFailure.malformed }
        var paths = [String]()
        var seen = Set<Data>()
        for _ in 0..<count {
            let path = try r.string()
            let components = path.utf8.split(separator: 47, omittingEmptySubsequences: false)
            guard visible(path), seen.insert(Data(path.utf8)).inserted,
                components.allSatisfy({ !$0.isEmpty && !$0.elementsEqual([46]) && !$0.elementsEqual([46, 46]) })
            else { throw BridgeFailure.malformed }
            paths.append(path)
        }
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return StagedCommit(
            branch: branch, head: head, paths: paths, hooks: flags & 1 != 0, signing: flags & 2 != 0,
            token: token, request: self)
    }

    func confirmed(_ bytes: Data) throws -> String {
        do {
            var r = try read(bytes, expecting: 2)
            let summary = try r.string()
            guard r.available == 0, visible(summary) else { throw CommitIssue.unconfirmed }
            return summary
        } catch let issue as CommitIssue {
            throw issue
        } catch { throw CommitIssue.unconfirmed }
    }
}

extension Bridge {
    public func previewCommit(terminal: TerminalID, in folder: String) async throws -> StagedCommit {
        let call = try CommitRequest(terminal, folder: folder, connection: projectConnection)
        do {
            guard case .commit(let bytes) = try await request(.commit(call)) else { throw BridgeFailure.malformed }
            return try await Self.preview(bytes, using: call)
        } catch BridgeFailure.ended { throw CommitIssue.update }
    }

    @concurrent private static func preview(_ bytes: Data, using call: CommitRequest) async throws -> StagedCommit {
        try call.preview(bytes)
    }

    /// A timeout, cancellation or malformed confirmation can follow a
    /// successful commit. Never replay the message on this or another link.
    public func commit(_ preview: StagedCommit, message: String, terminal: TerminalID, in folder: String) async throws
        -> String
    {
        let call = try preview.confirm(message, terminal: terminal, folder: folder, connection: projectConnection)
        do {
            guard case .commit(let bytes) = try await request(.commit(call)) else { throw CommitIssue.unconfirmed }
            return try call.confirmed(bytes)
        } catch let issue as CommitIssue {
            throw issue
        } catch { throw CommitIssue.unconfirmed }
    }
}
