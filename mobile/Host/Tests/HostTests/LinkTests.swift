import CryptoKit
import Foundation
import MoonshipLink
import Testing

@testable import MoonshipHost

struct Fixture {
    let store: HostStore
    let key = P256.Signing.PrivateKey()
    let grant: LinkGrant
    let ticket: LinkTicket

    init() throws {
        store = HostStore(home: URL.temporaryDirectory.appending(path: UUID().uuidString))
        try store.configure(.init(addresses: ["127.0.0.1"], port: 47761, advertise: false))
        grant = try store.grant(key.publicKey.x963Representation)
        ticket = try LinkTicket(grant: grant, key: key)
    }
    func clean() { try? FileManager.default.removeItem(at: store.home) }
    func listener() throws -> LinkListener {
        try LinkListener(store: store, address: "127.0.0.1", port: 0) { channel, connection, pin in
            guard channel == .latency else { return }
            try await connection.confirm()
            while true {
                let data = try await connection.receive()
                try await connection.send(data)
            }
        }
    }
}
@Suite(.serialized)
struct LinkTests {
    @Test func openingABrowserIsSeparateFromPreviewAndRequiresAWebAddress() throws {
        let legacy = try JSONDecoder().decode(
            HostStore.Settings.self,
            from: Data(
                #"{"addresses":["127.0.0.1"],"port":47761,"advertise":false,"screens":false,"input":false,"directory":true,"web":true}"#
                    .utf8))
        #expect(legacy.web == true && legacy.links != true)
        for value in [
            "file:///tmp/page", "javascript:alert('x')", "data:text/plain,x", "moonship://command",
            "//example.org/x", "http:example.org", "https://", "https://user@example.org",
            "https://user:password@example.org", "https://host:0/", "https://host:65536",
            "http://a\\@b", "https://host/\r\nnext", "https://a b", "https://%2fetc/",
            "https://%00/", "ftp://example.org/", "https://host/" + String(repeating: "a", count: 8200),
        ] { #expect(WebAddress(value) == nil, "\(value.prefix(60))") }
        for value in ["http://[::1]:4321/ok", "HTTPS://example.org/page?q=1&x=a%2Fb#go", "https://example.org/日本"] {
            #expect(WebAddress(value) != nil)
        }
    }

    @Test @MainActor func oneConfirmedLinkOpensOnlyOnceEvenWithAnExtraMessage() async throws {
        @MainActor final class Receiver { var addresses = [URL]() }
        let spy = Receiver()
        let fixture = try Fixture()
        defer { fixture.clean() }
        let listener = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .openLink else { throw LinkFailure.rejected }
            try await WebApps.launch(stream) { url in
                spy.addresses.append(url)
                return true
            }
        }
        defer { listener.stop() }
        let port = try await listener.start()
        func connect() async throws -> DirectStream {
            try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .openLink, port: port)
        }
        let bad = try await connect()
        defer { bad.close() }
        try await bad.send(LinkMessage.encode("file:///tmp/skip"))
        await #expect(throws: (any Error).self) { try await bad.read(count: 1) }
        #expect(spy.addresses.isEmpty)
        let valid = try await connect()
        defer { valid.close() }
        #expect(spy.addresses.isEmpty)
        let address = "https://example.org/story?q=123&lang=tr#note"
        try await valid.send(LinkMessage.encode(address) + LinkMessage.encode(address))
        let confirmed = try await valid.read(count: 1)
        #expect(confirmed == Data([1]))
        #expect(spy.addresses.map(\.absoluteString) == [address])
    }

    @Test func onlyAnAuthenticatedPathCanUseTheReplyWindow() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let listener = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .terminal else { return }
            try await Task.sleep(for: .milliseconds(350))
            try await stream.confirm()
            _ = try await stream.read(count: 1)
        }
        defer { listener.stop() }
        let port = try await listener.start()
        await #expect(throws: LinkFailure.timeout) {
            try await DirectStream.dial(
                "127.0.0.1", ticket: fixture.ticket, channel: .terminal,
                port: port, timeout: .milliseconds(220))
        }
        let client = try await DirectStream.dial(
            "127.0.0.1", ticket: fixture.ticket, channel: .terminal,
            port: port, timeout: .milliseconds(220), minimumReplyTime: .milliseconds(700))
        defer { client.close() }
        #expect(client.peerPin == fixture.grant.server)
    }

    @Test(arguments: [false, true])
    func terminalAndResumeUseTheNegotiatedOutputFormat(blocks: Bool) async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let echo = Data([0x1b, 0x5b, 0x41])
        let screen = Data(String(repeating: "Dönüş ✓\n", count: 2500).utf8)
        let listener = try LinkListener(
            store: fixture.store, address: "127.0.0.1", port: 0, terminalBlocks: blocks
        ) { channel, connection, _ in
            guard channel == .terminal || channel == .resume else { throw LinkFailure.invalid }
            try await connection.confirm()
            guard try await connection.read(count: echo.count) == echo else { throw LinkFailure.invalid }
            let header = try connection.terminalOutput(echo)
            let body = try connection.terminalOutput(screen)
            #expect(blocks ? body.count < screen.count / 4 : body == screen)
            // Divide a header, then combine consecutive blocks in one send.
            try await connection.send(header.prefix(2))
            try await connection.send(header.dropFirst(2) + body)
            _ = try await connection.receive()
        }
        defer { listener.stop() }
        let port = try await listener.start()
        for channel: LinkChannel in [.terminal, .resume] {
            let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: channel, port: port)
            defer { stream.close() }
            #expect(stream.terminalReadLimit == (blocks ? 32 << 10 : 128 << 10))
            let bytes = try await stream.limited(to: .seconds(3)) {
                try await stream.send(echo)
                var data = Data()
                while data.count < echo.count + screen.count {
                    data.append(try await stream.receiveTerminalOutput())
                }
                return data
            }
            #expect(bytes == echo + screen)
        }
    }

    @Test func mutualAuthenticationAndRoundTrip() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let listener = try fixture.listener()
        defer { listener.stop() }
        let port = try await listener.start()
        let stream = try await DirectStream.dial("127.0.0.1", ticket: fixture.ticket, channel: .latency, port: port)
        defer { stream.close() }
        #expect(stream.peerPin == fixture.grant.server)
        let data = Data((0..<(192 << 10)).map { UInt8(truncatingIfNeeded: $0) })
        try await stream.send(data)
        let echo = try await stream.limited(to: .seconds(2)) { try await stream.read(count: data.count) }
        #expect(data == echo)
    }

    @Test func onePortAcceptsBothSelectedLoopbackAddresses() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let v4 = try fixture.listener()
        defer { v4.stop() }
        let port = try await v4.start()
        let v6 = try LinkListener(store: fixture.store, address: "::1", port: port) { channel, stream, _ in
            guard channel == .latency else { return }
            try await stream.confirm()
            try await stream.reply(stream.read(count: 8))
        }
        defer { v6.stop() }
        let otherPort = try await v6.start()
        #expect(port == otherPort)
        for address in ["127.0.0.1", "::1"] {
            let stream = try await DirectStream.dial(address, ticket: fixture.ticket, channel: .latency, port: port)
            defer { stream.close() }
            let bytes = Data("TESTPATH".utf8)
            try await stream.send(bytes)
            let echo = try await stream.limited(to: .seconds(2)) { try await stream.read(count: 8) }
            #expect(echo == bytes)
        }
    }
    @Test func revokedOrMismatchedIdentityCannotTalk() async throws {
        let first = try Fixture()
        defer { first.clean() }
        let other = try Fixture()
        defer { other.clean() }
        let listener = try first.listener()
        defer { listener.stop() }
        let port = try await listener.start()
        #expect(throws: (any Error).self) { try LinkTicket(grant: first.grant, key: other.key) }
        let joined = try await DirectStream.dial("127.0.0.1", ticket: first.ticket, channel: .latency, port: port)
        defer { joined.close() }
        try first.store.revoke(first.ticket.identity.pin)
        listener.revalidate()
        await #expect(throws: (any Error).self) {
            try await joined.limited(to: .seconds(1)) { try await joined.receive() }
        }
        for ticket in [first.ticket, other.ticket] {
            await #expect(throws: (any Error).self) {
                try await DirectStream.dial(
                    "127.0.0.1", ticket: ticket, channel: .latency, port: port, timeout: .milliseconds(750))
            }
        }
    }

    /// The phone tells a key that was revoked from a computer that is not
    /// there, or is another one by now.
    @Test func aRefusedKeyIsToldFromSilence() async throws {
        let first = try Fixture()
        defer { first.clean() }
        let other = try Fixture()
        defer { other.clean() }
        let listener = try first.listener()
        let port = try await listener.start()
        func failure(_ ticket: LinkTicket) async -> (any Error)? {
            do {
                let stream = try await DirectStream.dial(
                    "127.0.0.1", ticket: ticket, channel: .latency, port: port, timeout: .seconds(2))
                stream.close()
                return nil
            } catch { return error }
        }
        #expect(await failure(first.ticket) == nil)
        try first.store.revoke(first.ticket.identity.pin)
        listener.revalidate()
        for _ in 0..<3 { #expect(LinkFailure.refusesKey(try #require(await failure(first.ticket)))) }
        #expect(!LinkFailure.refusesKey(try #require(await failure(other.ticket))))
        listener.stop()
        try await Task.sleep(for: .milliseconds(200))
        #expect(!LinkFailure.refusesKey(try #require(await failure(first.ticket))))
    }
}
