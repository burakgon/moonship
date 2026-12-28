import Foundation
import Synchronization

@testable import MoonshipBridge

/// The files of a scripted computer, by their paths, read and written over SFTP as the
/// app does. A folder is there where a file is in it.
final class ScriptedFiles: FileSession {
    let account = SSHSession.Account(user: "ada", fingerprint: "SHA256:test")
    var active: Bool { true }
    private let home: String
    private let all = Mutex([String: Data]())
    /// The next ones do not go: why not.
    let refuses = Mutex<String?>(nil)
    /// How often something of a file was read.
    let reads = Mutex(0)

    init(home: String, _ files: [String: Data] = [:]) {
        self.home = home
        all.withLock { $0 = files }
    }

    subscript(_ path: String) -> Data? { all.withLock { $0[path] } }
    func put(_ path: String, _ bytes: Data) { all.withLock { $0[path] = bytes } }

    func openFilePipe() async throws -> any FilePipe { Pipe(self) }

    private final class Pipe: FilePipe {
        let output: AsyncThrowingStream<SSHOutput, Error>
        private let told: AsyncThrowingStream<SSHOutput, Error>.Continuation
        private let files: ScriptedFiles

        init(_ files: ScriptedFiles) {
            self.files = files
            (output, told) = AsyncThrowingStream.makeStream()
        }

        func close() { told.finish() }

        /// One request, whole, as the app sends them.
        func send(_ packet: Data) async throws {
            let kind = packet[packet.startIndex + 4]
            var asked = SSHFields(data: Data(packet.dropFirst(5)))
            if kind == 1 { return say(2, Self.number(3)) }
            let id = Self.number(try asked.number())
            func status(_ code: UInt32, _ why: String = "") {
                say(101, id + Self.number(code) + Self.field(why) + Self.field(""))
            }
            if let why = files.refuses.withLock({ $0 }), kind != 16 { return status(4, why) }
            switch kind {
            case 16:
                let path = try asked.words()
                say(
                    104,
                    id + Self.number(1) + Self.field(path == "." ? files.home : path) + Self.field("") + Self.number(0))
            case 3:
                let path = try asked.words()
                let makes = try asked.number() & 8 != 0
                guard makes || files[path] != nil else { return status(2, "No such file") }
                if makes { files.all.withLock { $0[path] = Data() } }
                say(102, id + Self.field(path))
            case 7:
                guard let bytes = files[try asked.words()] else { return status(2, "No such file") }
                // Its size, and that it is a file.
                let size = Self.number(0) + Self.number(UInt32(bytes.count))
                say(105, id + Self.number(5) + size + Self.number(0o100644))
            case 5:
                files.reads.withLock { $0 += 1 }
                let bytes = files[try asked.words()] ?? Data()
                _ = try asked.number()
                let from = Int(try asked.number())
                let count = Int(try asked.number())
                guard from < bytes.count else { return status(1) }
                let part = bytes.dropFirst(from).prefix(count)
                say(103, id + Self.number(UInt32(part.count)) + part)
            case 6:
                let path = try asked.words()
                _ = try asked.number()
                let from = Int(try asked.number())
                let part = try asked.field()
                files.all.withLock { $0[path] = ($0[path] ?? Data()).prefix(from) + part }
                status(0)
            case 18:
                let (old, new) = (try asked.words(), try asked.words())
                files.all.withLock { $0[new] = $0.removeValue(forKey: old) }
                status(0)
            case 13:
                let path = try asked.words()
                files.all.withLock { $0[path] = nil }
                status(0)
            default: status(0)
            }
        }

        private func say(_ kind: UInt8, _ body: Data) {
            told.yield(.bytes(Self.number(UInt32(body.count + 1)) + Data([kind]) + body))
        }

        private static func number(_ value: UInt32) -> Data { withUnsafeBytes(of: value.bigEndian) { Data($0) } }
        private static func field(_ words: String) -> Data { number(UInt32(words.utf8.count)) + Data(words.utf8) }
    }
}

extension SSHFields {
    fileprivate mutating func words() throws -> String { String(decoding: try field(), as: UTF8.self) }
}
