import Foundation
import MoonshipLink
import Network
import Testing

@testable import MoonshipHost

/// What carries the road, as this process sees it: a program of this account
/// that says whom it speaks for.
private struct Hand {
    let socket: NWConnection
    let queue = DispatchQueue(label: "hand")

    init(_ path: String, key: Data, _ channel: LinkChannel, _ opening: Data = Data()) {
        socket = NWConnection(to: .unix(path: path), using: .tcp)
        socket.start(queue: queue)
        socket.send(content: key + channel.preface + opening, completion: .idempotent)
    }

    func read(_ count: Int) async throws -> Data {
        try await withThrowingTaskGroup(of: Data.self) { group in
            group.addTask {
                try await withCheckedThrowingContinuation { done in
                    socket.receive(minimumIncompleteLength: count, maximumLength: count) { bytes, _, _, error in
                        if let bytes, bytes.count == count {
                            done.resume(returning: bytes)
                        } else {
                            done.resume(throwing: error ?? NWError.posix(.ECONNRESET))
                        }
                    }
                }
            }
            group.addTask {
                try await Task.sleep(for: .seconds(4))
                socket.cancel()
                throw LinkFailure.timeout
            }
            defer { group.cancelAll() }
            return try #require(try await group.next())
        }
    }

    func message<T: Decodable>(_ type: T.Type) async throws -> T {
        let size = try LinkMessage.size(try await read(4))
        return try JSONDecoder().decode(type, from: try await read(size))
    }
}

@Suite(.serialized)
struct RoadTests {
    private let key = Data((0..<32).map { UInt8($0) })

    @Test(.enabled(if: HostStore.fixtureDirectory != nil))
    func whatTheRoadHandsOnIsTheScreensAloneAndOnlyWhileAPhoneMaySeeThem() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let first = try fixture.store.settings()
        var settings = first
        settings.screens = true
        try fixture.store.configure(settings, replacing: first)
        // A socket's name has room for a hundred characters.
        let path = "/tmp/ms-road-\(UInt32.random(in: .min ... .max))"
        // One that was left there by a Moonship that was ended by force.
        FileManager.default.createFile(atPath: path, contents: Data("old".utf8))
        let runtime = HostRuntime(store: fixture.store, road: path)
        try await runtime.synchronize()
        let made = try FileManager.default.attributesOfItem(atPath: path)
        #expect(made[.posixPermissions] as? Int == 0o600)

        let displays = Hand(path, key: key, .displays)
        #expect(try await displays.read(1) == Data([1]))
        #expect(try await displays.message(ScreenCatalog.self).sources.isEmpty == false)
        for other in [LinkChannel.terminal, .files, .latency, .network, .input] {
            #expect(try await Hand(path, key: key, other).read(1) == Data([0]), "\(other)")
        }
        let request = VideoRequest(source: "sample-web", quality: .lowData, idleSignals: true, viewer: UUID())
        let video = Hand(path, key: key, .video, try LinkMessage.encode(request))
        #expect(try await video.read(1) == Data([1]))
        #expect(try await video.message(VideoHeader.self).width > 0)

        // Switched off, one that is watched ends too, and none begins.
        var off = settings
        off.screens = false
        try fixture.store.configure(off, replacing: settings)
        try await runtime.synchronize()
        #expect(try await Hand(path, key: key, .displays).read(1) == Data([0]))
        await #expect(throws: (any Error).self) { while true { _ = try await video.read(4096) } }

        await runtime.stop()
        #expect(!FileManager.default.fileExists(atPath: path))
    }

    @Test @MainActor func theWindowSaysOnceWhereTheRoadHandsOn() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let console = HostConsole(preview: fixture.store, interfaces: [], installation: Data(count: 16))
        let interface = DirectInterface(console)
        #expect(interface.answer(Data(#"{"do":"road","at":"/tmp/ms-road"}"#.utf8)) != nil)
        for wrong in [#"{"do":"road"}"#, #"{"do":"road","at":"here"}"#, #"{"do":"road","at":"/\#(String(repeating: "a", count: 104))"}"#] {
            #expect(interface.answer(Data(wrong.utf8)) == nil)
        }
    }
}
