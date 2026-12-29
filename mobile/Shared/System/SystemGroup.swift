import Foundation
import Security

/// What the app and its extensions hand to each other: a group of the Keychain that they share. A folder for all of
/// them would take an identifier that is registered for the app alone, which a build that somebody else signs, or one
/// signed for any app of a team, cannot have. A file goes in pieces, and only as long as the app has not taken it.
/// Read from the first unlock after a start on, and never on another device.
struct SystemGroup: Sendable {
    static let shared = SystemGroup()

    /// By its whole name, as this build has it. A build that has no right to it can keep nothing, and says so.
    var name = (Bundle.main.object(forInfoDictionaryKey: "MoonshipSystemKeychain") as? String) ?? ""
    var service = "com.bgnresearch.moonship.mobile.system"

    private var place: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccessGroup as String: name,
            kSecAttrSynchronizable as String: false,
        ]
    }

    private func place(of account: String) -> [String: Any] {
        place.merging([kSecAttrAccount as String: account]) { _, new in new }
    }

    /// This build has a right to it.
    var isOpen: Bool {
        let status = SecItemCopyMatching(place as CFDictionary, nil)
        return status == errSecSuccess || status == errSecItemNotFound
    }

    /// Whether it is kept.
    func put(_ data: Data, as account: String) -> Bool {
        let values: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let place = place(of: account)
        var status = SecItemUpdate(place as CFDictionary, values as CFDictionary)
        if status == errSecItemNotFound {
            status = SecItemAdd(place.merging(values) { _, new in new } as CFDictionary, nil)
        }
        return status == errSecSuccess
    }

    func get(_ account: String) -> Data? {
        var found: CFTypeRef?
        let asks = place(of: account).merging([
            kSecReturnData as String: true, kSecMatchLimit as String: kSecMatchLimitOne,
        ]) { _, new in new }
        return SecItemCopyMatching(asks as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    func drop(_ account: String) { SecItemDelete(place(of: account) as CFDictionary) }

    /// All that is in it, by name, with when each was put there first.
    func all() -> [(account: String, made: Date)] {
        var found: CFTypeRef?
        let asks = place.merging([
            kSecReturnAttributes as String: true, kSecMatchLimit as String: kSecMatchLimitAll,
        ]) { _, new in new }
        guard SecItemCopyMatching(asks as CFDictionary, &found) == errSecSuccess else { return [] }
        return (found as? [[String: Any]] ?? []).compactMap { one in
            (one[kSecAttrAccount as String] as? String).map { ($0, one[kSecAttrCreationDate as String] as? Date ?? .distantPast) }
        }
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
