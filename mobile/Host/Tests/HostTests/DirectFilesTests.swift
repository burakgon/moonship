import Foundation
import MoonshipBridge
import MoonshipLink
import Testing

@testable import MoonshipHost

@Suite(.serialized)
struct DirectFilesTests {
    @Test(arguments: [false, true])
    func terminalNegotiatesSupportWithoutAnExtraRequest(workspace: Bool) async throws {
        let f = try Fixture()
        defer { f.clean() }
        let listener = try LinkListener(store: f.store, address: "127.0.0.1", port: 0, workspace: workspace) {
            channel, stream, _ in
            guard channel == .terminal else { throw LinkFailure.invalid }
            try await stream.confirm()
            _ = try await stream.receive(maximum: 1)
        }
        defer { listener.stop() }
        let port = try await listener.start()
        let pipe = try await DirectPipe.connect(to: "127.0.0.1", ticket: f.ticket, port: port)
        defer { pipe.close() }
        #expect(pipe.offersFileAccess == workspace)
    }

    @Test func editUploadAndCancelWithoutAnSSHLogin() async throws {
        let f = try Fixture()
        defer { f.clean() }
        let home = f.store.home.appending(path: "work", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        let relay = TerminalRelay(executable: home, environment: [:], directory: home)
        let listener = try LinkListener(store: f.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .files else { throw LinkFailure.invalid }
            try await relay.files(stream)
        }
        defer { listener.stop() }
        let port = try await listener.start()
        func login(_ installation: UInt8) throws -> DirectFileSession {
            try DirectFileSession(
                host: "127.0.0.1", user: "alex", ticket: f.ticket,
                installation: Data(repeating: installation, count: 16),
                port: port)
        }
        let session = try login(32)
        defer { session.close() }
        let (root, files) = try await session.files(in: "")
        // macOS may report /private/var and /var for the same directory.
        let expected = try FileManager.default.attributesOfItem(atPath: home.path)
        let actual = try FileManager.default.attributesOfItem(atPath: root)
        try #require(expected[.systemNumber] as? UInt64 == actual[.systemNumber] as? UInt64)
        let inode = try #require(expected[.systemFileNumber] as? UInt64)
        try #require(actual[.systemFileNumber] as? UInt64 == inode)
        try #require(files.isEmpty)
        let folder = try await session.makeFolder("Ay 🌙", in: root)
        let original = Data("old\n".utf8)
        let path = try await session.upload(original, name: "notes.txt", folder: folder)
        let item = try await session.revision(of: path)
        #expect(item.bytes == original && item.matches(session))
        let different = try login(99)
        #expect(!item.matches(different))
        await #expect(throws: BridgeFailure.changedDevice) { try await different.replace(item, with: Data()) }
        different.close()
        let fresh = Data("new\n".utf8)
        try await session.replace(item, with: fresh)
        await #expect(throws: FileEditIssue.changed) { try await session.replace(item, with: original) }
        #expect(try await session.download(path) == fresh)
        let bytes = Data((0..<1_048_577).map { UInt8(truncatingIfNeeded: $0) })
        let upload = try await session.upload(bytes, name: "photo.png")
        #expect(upload.hasPrefix(root + "/.moonship-uploads/"))
        #expect(try await session.download(upload) == bytes)
        let pending = try await session.openFilePipe()
        session.close()
        #expect(!session.active)
        await #expect(throws: (any Error).self) { try await pending.send(Data([0])) }
        await #expect(throws: BridgeFailure.disconnected) { try await session.files(in: root) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder) == ["notes.txt"])
    }
}
