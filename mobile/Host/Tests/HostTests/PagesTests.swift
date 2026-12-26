import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import Testing

@testable import MoonshipHost

/// The pages of this Mac's browser on a phone: what they load goes out from
/// here, by the whole way that a phone has, to a small server of the test's.
@MainActor @Suite(.serialized)
struct PagesTests {
    /// Answers every request with its own first line, once. Of "/unsaid" it
    /// does not tell how long the answer is: that ends with the connection.
    private final class Site: Sendable {
        let listener: NWListener
        init() throws {
            let parameters = NWParameters.tcp
            parameters.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .any)
            listener = try NWListener(using: parameters)
        }
        func start() async throws -> UInt16 {
            listener.newConnectionHandler = { wire in
                wire.start(queue: .global())
                wire.receive(minimumIncompleteLength: 1, maximumLength: 65536) { bytes, _, _, _ in
                    let line = String(decoding: bytes ?? Data(), as: UTF8.self).prefix { $0 != "\r\n" }
                    let length = line.contains("/unsaid") ? "" : "Content-Length: \(line.utf8.count)\r\n"
                    let head = "HTTP/1.1 200 OK\r\n\(length)Connection: close\r\n\r\n"
                    wire.send(
                        content: Data((head + line).utf8), contentContext: .finalMessage, isComplete: true,
                        completion: .contentProcessed { _ in })
                }
            }
            listener.start(queue: .global())
            for _ in 0..<200 {
                if let port = listener.port?.rawValue, port > 0 { return port }
                try await Task.sleep(for: .milliseconds(10))
            }
            throw LinkFailure.timeout
        }
    }

    /// This Mac's side, and a phone's way to it.
    private func serve(_ fixture: Fixture) async throws -> (LinkListener, LinkTicket) {
        let listener = try LinkListener(store: fixture.store, address: "127.0.0.1", port: 0) { channel, stream, _ in
            guard channel == .reach else { throw LinkFailure.rejected }
            try await WebApps.reach(stream)
        }
        let port = try await listener.start()
        let grant = LinkGrant(
            certificate: fixture.grant.certificate, server: fixture.grant.server, port: port,
            expires: fixture.grant.expires)
        return (listener, try LinkTicket(grant: grant, key: fixture.key))
    }

    private func road(_ ticket: LinkTicket, reaches: Bool = true) -> PageRoad {
        PageRoad(seed: UUID(), way: { .itself(.direct(host: "127.0.0.1", ticket: ticket)) }, reaches: { reaches })
    }

    /// As a web view asks: by the door, with every name left to the Mac.
    private func read(_ address: String, by road: PageRoad) async throws -> String {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.proxyConfigurations = [try await road.door().proxy]
        configuration.timeoutIntervalForRequest = 15
        let session = URLSession(configuration: configuration)
        defer { session.invalidateAndCancel() }
        let (bytes, _) = try await session.data(from: #require(URL(string: address)))
        return String(decoding: bytes, as: UTF8.self)
    }

    @Test func aPageComesFromThisMacByNameAndByPort() async throws {
        let (fixture, site) = (try Fixture(), try Site())
        defer { fixture.clean() }
        let port = try await site.start()
        let (listener, ticket) = try await serve(fixture)
        defer { listener.stop() }
        let road = road(ticket)
        defer { road.close() }
        // By the door, under a name that this Mac takes for itself.
        #expect(try await read("http://pages.localhost:\(port)/week", by: road) == "GET /week HTTP/1.1")
        #expect(road.trouble("pages.localhost", port) == nil)
        // By a port of the phone, which has another number: this one is taken here.
        let near = try await road.port(OwnPort(port))
        #expect(near != port && road.own(near) == OwnPort(port))
        let (bytes, _) = try await URLSession.shared.data(from: #require(URL(string: "http://127.0.0.1:\(near)/plan")))
        #expect(String(decoding: bytes, as: UTF8.self) == "GET /plan HTTP/1.1")
        await #expect(throws: (any Error).self) { try await road.port(OwnPort(port), exactly: true) }
        // One that ends with its connection is not waited for any longer.
        let begun = ContinuousClock.now
        #expect(try await read("http://pages.localhost:\(port)/unsaid", by: road) == "GET /unsaid HTTP/1.1")
        #expect(begun.duration(to: .now) < .seconds(4))
        // Many at once: none is lost behind another.
        try await withThrowingTaskGroup(of: Bool.self) { group in
            for number in 0..<80 {
                group.addTask {
                    let url = URL(string: "http://127.0.0.1:\(near)/\(number)")!
                    return try await URLSession.shared.data(from: url).0 == Data("GET /\(number) HTTP/1.1".utf8)
                }
            }
            for try await right in group { #expect(right) }
        }
    }

    @Test func itIsKnownWhyAPageDidNotCome() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let (listener, ticket) = try await serve(fixture)
        defer { listener.stop() }
        let road = road(ticket)
        defer { road.close() }
        // Nobody is at the port, and nobody has the name.
        let site = try Site()
        let port = try await site.start()
        site.listener.cancel()
        await #expect(throws: (any Error).self) { try await read("http://pages.localhost:\(port)/", by: road) }
        #expect(road.trouble("pages.localhost", port) == .silent)
        await #expect(throws: (any Error).self) { try await read("http://nowhere.invalid/", by: road) }
        #expect(road.trouble("nowhere.invalid", 80) == .unknown)
        // An older Moonship leads to its own servers and to no other place.
        let older = self.road(ticket, reaches: false)
        defer { older.close() }
        await #expect(throws: (any Error).self) { try await read("http://nowhere.invalid/", by: older) }
        #expect(older.trouble("nowhere.invalid", 80) == .older)
    }

    /// Another app of the phone finds the door, and does not have its words.
    @Test func theDoorOpensToItsOwnPagesOnly() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let (listener, ticket) = try await serve(fixture)
        defer { listener.stop() }
        let road = road(ticket)
        defer { road.close() }
        let door = try await road.door().port
        for (hello, answers) in [
            ([5, 1, 0], [[5, 0xFF]]),
            ([5, 1, 2, 1, 1, 65, 1, 66], [[5, 2], [1, 1]]),
        ] as [([UInt8], [[UInt8]])] {
            let wire = NWConnection(host: .ipv4(.loopback), port: .init(rawValue: door)!, using: .tcp)
            defer { wire.cancel() }
            wire.start(queue: .global())
            wire.send(content: Data(hello), completion: .contentProcessed { _ in })
            let said = await withCheckedContinuation { (done: CheckedContinuation<Data, Never>) in
                let count = answers.joined().count
                wire.receive(minimumIncompleteLength: count, maximumLength: count) { bytes, _, _, _ in
                    done.resume(returning: bytes ?? Data())
                }
            }
            #expect([UInt8](said) == Array(answers.joined()))
            let more = await withCheckedContinuation { (done: CheckedContinuation<Data?, Never>) in
                wire.receive(minimumIncompleteLength: 1, maximumLength: 1) { bytes, _, _, _ in
                    done.resume(returning: bytes)
                }
            }
            #expect(more == nil)
        }
    }
}
