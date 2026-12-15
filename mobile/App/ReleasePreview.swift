import Foundation
import Synchronization

struct ReleasePreview {
    static let byteLimit = 32 * 1024

    static func configuration() -> URLSessionConfiguration {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.httpShouldSetCookies = false
        config.httpCookieAcceptPolicy = .never
        config.urlCredentialStorage = nil
        config.urlCache = nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest = 12
        config.timeoutIntervalForResource = 12
        config.waitsForConnectivity = false
        return config
    }

    static func fetch() async throws -> Self {
        let latest = "https://github.com/burakgon/moonship/releases/latest/download/release-notes.md"
        guard let url = URL(string: latest) else { throw URLError(.badURL) }
        let gate = ReleaseRedirects()
        let session = URLSession(configuration: configuration(), delegate: gate, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (stream, response) = try await session.bytes(from: url)
        guard (response as? HTTPURLResponse)?.statusCode == 200,
            case .asset(let version) = gate.route.withLock({ $0 }),
            response.expectedContentLength <= byteLimit
        else { throw URLError(.badServerResponse) }
        var data = Data()
        for try await byte in stream {
            guard data.count < byteLimit else { throw URLError(.dataLengthExceedsMaximum) }
            data.append(byte)
        }
        return try Self(data, version: version)
    }

    enum Entry: Equatable {
        case heading(String)
        case change(String)
    }

    let version: String
    let date: String
    let entries: [Entry]

    fileprivate static func numeric(_ version: String) -> Bool {
        let parts = version.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count == 3
            && parts.allSatisfy { part in
                guard let value = UInt32(part) else { return false }
                return String(value) == part
            }
    }

    init(_ data: Data, version: String) throws {
        let invalid = URLError(.cannotParseResponse)
        guard data.count <= Self.byteLimit, let text = String(data: data, encoding: .utf8) else { throw invalid }
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        let header = lines[0].components(separatedBy: " · ")
        guard Self.numeric(version), header.count == 2, header[0] == "## " + version,
            let day = header[1].wholeMatch(of: /([0-9]{4})-([0-9]{2})-([0-9]{2})/),
            DateComponents(year: Int(day.1), month: Int(day.2), day: Int(day.3))
                .isValidDate(in: Calendar(identifier: .gregorian))
        else { throw invalid }
        self.version = version
        date = header[1]
        var entries: [Entry] = []
        var hasChange = false
        for line in lines.dropFirst() where !line.isEmpty {
            guard line.utf8.count <= 768, entries.count < 96,
                line.rangeOfCharacter(from: .controlCharacters.union(.newlines)) == nil
            else { throw invalid }
            if line.hasPrefix("### ") {
                let title = line.dropFirst(4).trimmingCharacters(in: .whitespaces)
                guard !title.isEmpty, title.utf8.count <= 100 else { throw invalid }
                entries.append(.heading(title))
            } else if line.hasPrefix("- ") {
                let change = line.dropFirst(2).trimmingCharacters(in: .whitespaces)
                guard !change.isEmpty else { throw invalid }
                hasChange = true
                entries.append(.change(change))
            } else {
                throw invalid
            }
        }
        guard hasChange else { throw invalid }
        self.entries = entries
    }
}

// Only the official "latest" redirect tells us which release to expect.
// The following download must belong to this repository's numeric GitHub ID.
enum ReleaseRoute: Equatable {
    case latest
    case tag(String)
    case asset(String)

    func next(_ url: URL) -> Self? {
        let destination = url.absoluteString
        switch self {
        case .latest:
            let path = #/https://github\.com/burakgon/moonship/releases/download/v([0-9.]+)/release-notes\.md/#
            guard let match = destination.wholeMatch(of: path) else { return nil }
            let version = String(match.1)
            return ReleasePreview.numeric(version) ? .tag(version) : nil
        case .tag(let version):
            let path =
                #/https://release-assets\.githubusercontent\.com/github-production-release-asset/1489206358/[a-zA-Z0-9-]+(?:\?[^#]*)?/#
            return destination.wholeMatch(of: path) == nil ? nil : .asset(version)
        case .asset:
            return nil
        }
    }
}

private final class ReleaseRedirects: NSObject, URLSessionTaskDelegate {
    let route = Mutex(ReleaseRoute.latest)

    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        route.withLock { current in
            guard let url = request.url, let next = current.next(url) else { return nil }
            current = next
            return URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 12)
        }
    }
}
