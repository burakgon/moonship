import Foundation
import UIKit

/// The small service between the computers and this phone. The phone asks it
/// for one thing alone: an address to give to its computers in the place of
/// the token that Apple knows it by.
struct AlertRelay: Equatable, Sendable {
    struct Address: Codable, Equatable, Sendable {
        /// The token it stands for.
        let token: String
        let address: String
        /// The second it ends, by the service's clock.
        let until: Int64
        let asked: Date
    }

    enum Failure: Error, Equatable {
        /// No answer, or none that reads.
        case silent
        /// To be asked again after so many seconds.
        case busy(Double)
    }

    /// As the computers are told it.
    let place: String
    /// Which of Apple's two services knows the tokens of this build.
    let service: String

    /// This build's; nil where it was made without one, and then the app
    /// offers no alerts while it is closed.
    static let own: AlertRelay? = {
        #if DEBUG && targetEnvironment(simulator)
            if let place = UserDefaults.standard.string(forKey: "MoonshipTestAlerts") {
                return AlertRelay(place, push: "development")
            }
        #endif
        func said(_ name: String) -> String { Bundle.main.object(forInfoDictionaryKey: name) as? String ?? "" }
        return AlertRelay(said("MoonshipAlertsRelay"), push: said("MoonshipPush"))
    }()

    /// `place`: over https, with no path; over http only this device itself.
    init?(_ place: String, push: String) {
        guard let services = ["development": "apple-test", "production": "apple"][push],
            let parts = URLComponents(string: place), let host = parts.host, !host.isEmpty, parts.path.isEmpty,
            parts.query == nil, parts.fragment == nil, parts.user == nil,
            parts.scheme == "https"
                || parts.scheme == "http" && ["127.0.0.1", "localhost", "[::1]", "::1"].contains(host)
        else { return nil }
        self.place = place
        service = services
    }

    func address(for token: String, now: Date = .now) async throws(Failure) -> Address {
        struct Answer: Decodable {
            let answer: String
            let address: String?
            let until, after: Double?
        }
        guard let url = URL(string: place + "/v1/address"),
            let body = try? JSONEncoder().encode(["for": service, "token": token]),
            let said = await Self.post(body, to: url),
            let answer = try? JSONDecoder().decode(Answer.self, from: said)
        else { throw .silent }
        if answer.answer == "slow down" { throw .busy(min(max(answer.after ?? 60, 1), 3600)) }
        guard answer.answer == "address", let address = answer.address, (16...6000).contains(address.utf8.count),
            address.utf8.allSatisfy({ Self.letters.contains($0) }), let until = answer.until,
            until > now.timeIntervalSince1970, until < 1e12
        else { throw .silent }
        return Address(token: token, address: address, until: Int64(until), asked: now)
    }

    private static let letters = Set("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".utf8)

    /// What it answers, 64 KiB at most. Nothing is kept of the exchange, and
    /// nothing said of the phone but what is asked.
    private static func post(_ body: Data, to url: URL) async -> Data? {
        let ways = URLSessionConfiguration.ephemeral
        ways.urlCache = nil
        ways.httpShouldSetCookies = false
        ways.timeoutIntervalForRequest = 20
        ways.timeoutIntervalForResource = 20
        ways.httpAdditionalHeaders = ["User-Agent": "Moonship", "Accept-Language": "en"]
        let session = URLSession(configuration: ways)
        defer { session.finishTasksAndInvalidate() }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = body
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        do {
            let (bytes, answer) = try await session.bytes(for: request, delegate: StaysThere())
            guard (answer as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            var data = Data()
            for try await byte in bytes {
                data.append(byte)
                guard data.count <= 64 << 10 else { return nil }
            }
            return data
        } catch { return nil }
    }

    /// It never sends the phone on to another place.
    private final class StaysThere: NSObject, URLSessionTaskDelegate {
        func urlSession(
            _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
            newRequest request: URLRequest
        ) async -> URLRequest? { nil }
    }
}

/// What Apple knows this app on this phone by. The system may give another
/// at any time, so it is asked for anew each time the app is opened.
@MainActor
final class PushToken {
    static let shared = PushToken()
    private var waiting = [CheckedContinuation<String, any Error>]()

    func ask() async throws -> String {
        #if DEBUG && targetEnvironment(simulator)
            // A made-up one: no test asks Apple for anything.
            if UserDefaults.standard.string(forKey: "MoonshipTestAlerts") != nil {
                return String(repeating: "5a", count: 32)
            }
        #endif
        // Without a network the system answers once there is one.
        let limit = Task {
            try await Task.sleep(for: .seconds(20))
            failed()
        }
        defer { limit.cancel() }
        return try await withCheckedThrowingContinuation { asked in
            waiting.append(asked)
            UIApplication.shared.registerForRemoteNotifications()
        }
    }

    func came(_ token: Data) {
        let words = token.map { String(format: "%02x", $0) }.joined()
        for one in take() { one.resume(returning: words) }
    }

    func failed() { for one in take() { one.resume(throwing: AlertRelay.Failure.silent) } }

    private func take() -> [CheckedContinuation<String, any Error>] {
        defer { waiting = [] }
        return waiting
    }
}
