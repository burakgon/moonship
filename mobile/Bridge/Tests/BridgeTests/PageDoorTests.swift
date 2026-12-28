import Foundation
import MoonshipLink
import Network
import Synchronization
import Testing

@testable import MoonshipBridge

/// The door for pages that leads from this phone itself, and to named places alone.
@MainActor struct PageDoorTests {
    /// A server on this loopback that says one word, and counts who comes.
    private final class Server: Sendable {
        let listener: NWListener
        let came = Mutex(0)

        init() throws {
            let settings = NWParameters.tcp
            settings.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .any)
            listener = try NWListener(using: settings)
            listener.newConnectionHandler = { [weak self] wire in
                self?.came.withLock { $0 += 1 }
                wire.start(queue: .global())
                wire.receive(minimumIncompleteLength: 1, maximumLength: 4096) { _, _, _, _ in
                    let answer = Data("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nhere".utf8)
                    wire.send(content: answer, contentContext: .finalMessage, completion: .contentProcessed { _ in wire.cancel() })
                }
            }
        }

        func start() async throws -> UInt16 {
            listener.start(queue: .global())
            for _ in 0..<200 {
                if let port = listener.port?.rawValue, port > 0 { return port }
                try await Task.sleep(for: .milliseconds(10))
            }
            throw CocoaError(.featureUnsupported)
        }
    }

    @Test func itLeadsToItsPlacesAndToNoOther() async throws {
        let (server, other) = (try Server(), try Server())
        let (port, far) = (try await server.start(), try await other.start())
        let place = try FarPlace("pages.localhost", port)
        let road = PageRoad(seed: UUID(), way: { .here([place]) })
        let settings = URLSessionConfiguration.ephemeral
        settings.proxyConfigurations = [try await road.door().proxy]
        let pages = URLSession(configuration: settings)
        defer {
            pages.invalidateAndCancel()
            road.close()
            server.listener.cancel()
            other.listener.cancel()
        }
        func load(_ url: String) async throws -> String {
            String(decoding: try await pages.data(from: try #require(URL(string: url))).0, as: UTF8.self)
        }
        #expect(try await load("http://pages.localhost:\(port)/a") == "here")
        // Another name for the same address, and another port of the same name: nobody comes there.
        for (name, at) in [("other.localhost", port), ("pages.localhost", far), ("pages.localhost.", far)] {
            await #expect(throws: (any Error).self) { try await load("http://\(name):\(at)/") }
            #expect(road.trouble(name, at) == .refused, "\(name) \(at)")
        }
        #expect(server.came.withLock { $0 } == 1 && other.came.withLock { $0 } == 0)
        // Who does not know its words is not even asked where to.
        let door = try await road.door().port
        var stranger = ProxyConfiguration(
            socksv5Proxy: .hostPort(host: .ipv4(.loopback), port: try #require(.init(rawValue: door))))
        stranger.applyCredential(username: "somebody", password: "else")
        stranger.allowFailover = false
        let asks = URLSessionConfiguration.ephemeral
        asks.proxyConfigurations = [stranger]
        let strange = URLSession(configuration: asks)
        defer { strange.invalidateAndCancel() }
        let url = try #require(URL(string: "http://pages.localhost:\(port)/a"))
        await #expect(throws: (any Error).self) { try await strange.data(from: url) }
        #expect(server.came.withLock { $0 } == 1)
    }
}
