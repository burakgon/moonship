import Foundation

/// The folder that the app shares with its extensions: what was shared into Moonship waits there, and what the
/// widgets show lies there. A build that has no right to it has none, and whoever asks says so.
enum SystemGroup {
    static let name = "group.com.bgnresearch.moonship"

    /// Read from the first unlock after a start on, and never copied with the phone.
    static func folder(_ part: String) -> URL? {
        #if DEBUG && targetEnvironment(simulator)
            if UserDefaults.standard.bool(forKey: "MoonshipTestNoGroup") { return nil }
        #endif
        guard let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: name) else {
            return nil
        }
        return made(root.appending(path: part, directoryHint: .isDirectory))
    }

    static func made(_ folder: URL) -> URL? {
        var folder = folder
        do {
            try FileManager.default.createDirectory(
                at: folder, withIntermediateDirectories: true,
                attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            try folder.setResourceValues(values)
            return folder
        } catch { return nil }
    }
}

/// The addresses that the widgets, the Lock Screen and the shared sheet open Moonship by. They lead somewhere and do
/// nothing: whoever opens one from outside gets no more than a press in the app's own list gives.
enum SystemLink: Equatable, Sendable {
    /// The page of new work.
    case begin
    /// A conversation, by the token its notification has.
    case open(String)
    /// What the plans have left.
    case plans

    private static let scheme = "moonship"

    var url: URL {
        var parts = URLComponents()
        parts.scheme = Self.scheme
        switch self {
        case .begin: parts.host = "begin"
        case .plans: parts.host = "plans"
        case .open(let token):
            parts.host = "open"
            // A plus sign would be read as a blank.
            parts.percentEncodedQuery = "at=" + (token.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")
        }
        return parts.url ?? URL(filePath: "/")
    }

    init?(_ url: URL) {
        guard url.scheme?.lowercased() == Self.scheme, let parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        else { return nil }
        switch parts.host?.lowercased() {
        case "begin": self = .begin
        case "plans": self = .plans
        case "open":
            guard let token = parts.queryItems?.first(where: { $0.name == "at" })?.value, !token.isEmpty,
                token.utf8.count <= 200
            else { return nil }
            self = .open(token)
        default: return nil
        }
    }
}
