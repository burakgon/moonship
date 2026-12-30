import Foundation
import MoonshipBridge
import MoonshipLink
import Security

enum ConnectionMode: String, Codable, Identifiable, CaseIterable {
    case moonship = "Moonship"
    case shell = "SSH"
    case tmux = "tmux"
    case zellij = "Zellij"
    case herdr = "Herdr"
    var id: String { rawValue }
    var multiplexer: Multiplexer? {
        switch self {
        case .moonship, .shell: nil
        case .tmux: .tmux
        case .zellij: .zellij
        case .herdr: .herdr
        }
    }
}

struct Pairing: Codable, Equatable {
    static let byteLimit = 8192
    var version = 1
    var name: String
    var endpoint: Endpoint
    var alternate: String?

    static func decode(_ data: Data) throws -> Self {
        guard data.count < byteLimit else { throw BridgeFailure.overflow }
        func safeForReview(_ value: String) -> Bool {
            !value.unicodeScalars.contains { scalar in
                scalar.properties.isBidiControl || scalar.properties.generalCategory == .control
                    || scalar.properties.generalCategory == .lineSeparator
                    || scalar.properties.generalCategory == .paragraphSeparator
            }
        }
        guard let p = try? JSONDecoder().decode(Self.self, from: data),
            p.version == 1, p.endpoint.valid, !p.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
            p.name.count < 128, safeForReview(p.name), safeForReview(p.endpoint.host), safeForReview(p.endpoint.user),
            safeForReview(p.alternate ?? ""), (1...12).contains(p.endpoint.fingerprints.count),
            Set(p.endpoint.fingerprints).count == p.endpoint.fingerprints.count,
            p.endpoint.fingerprints.allSatisfy({ value in
                guard value.hasPrefix("SHA256:"), let key = Data(base64Encoded: String(value.dropFirst(7)) + "="),
                    key.count == 32
                else { return false }
                return key.base64EncodedString().dropLast() == value.dropFirst(7)
            })
        else {
            throw BridgeFailure.remote(
                String(localized: "This is not Moonship’s code. Copy it again on the computer."))
        }
        if let other = p.alternate, !other.isEmpty {
            var fallback = p.endpoint
            fallback.host = other
            guard fallback.valid else { throw BridgeFailure.malformed }
        }
        return p
    }
}

enum ConnectionRoute: Codable, Equatable {
    case proxy(NetworkProxy)
    case jump(UUID)
}

struct Profile: Identifiable, Equatable, Codable {
    var id = UUID()
    var name: String
    var endpoint: Endpoint
    var mode = ConnectionMode.moonship
    var automatic = true
    var installation: Data?
    var keeper: Data?
    var selected: TerminalID?
    var alternate: String = ""
    var route: ConnectionRoute?
    var firstSession: String?
    var standby: Bool?
    var direct: DirectAccess?
    /// Where it is found by the road (ADR-0087), as it said itself.
    var link: RoadWay?
    /// A person wants SSH alone for it, where no pairing says so.
    var overSSH: Bool?
    /// The ways to it over other computers of this phone. Without an address
    /// of its own it is reached by these alone.
    var through: [Way]?
    /// What it calls this phone, and what it is still to be told.
    var phone: Acquaintance?
    /// What it is, as a computer said: see ``device``.
    var kind: String?
    /// The account its drafts are kept under on this phone, where that is not
    /// its address's: it was reached through another computer before.
    var draftAccount: String?
    var supportsStandby: Bool { byItself && route == nil && mode == .moonship && activeDirect == nil }
    var usesStandby: Bool { standby == true && supportsStandby }
    var mosh: Bool?
    var usesMosh: Bool { mosh == true && route == nil && mode != .moonship }
    var remote: ShellLayout?
    /// The form a followed conversation opens in: the last one chosen; nil, a chat.
    var talkForm: String?
    var defaultSession: String { firstSession?.isEmpty == false ? firstSession ?? "moonship" : "moonship" }

    // An account can have multiple SSH services on the same host. Use
    // brackets when adding the port to a bare IPv6 address.
    var accountLabel: String {
        let address = endpoint.host
        let user = endpoint.user + "@"
        guard endpoint.port != 22 else { return user + address }
        let host = address.contains(":") && !address.hasPrefix("[") ? "[" + address + "]" : address
        return user + host + ":" + String(endpoint.port)
    }

    var spokenAccount: String {
        var parts = [
            String(localized: "Username"), endpoint.user,
            String(localized: "Hostname or IP address"), endpoint.host,
        ]
        if endpoint.port != 22 { parts += [String(localized: "Port"), String(endpoint.port)] }
        return parts.joined(separator: ", ")
    }

    var key: String { "computer." + id.uuidString }
    var deviceKey: String { "device-key." + id.uuidString }
    var routes: [Endpoint] {
        var other = endpoint
        other.host = alternate
        return other.valid && alternate != endpoint.host ? [endpoint, other] : [endpoint]
    }

    /// It was written down and never reached: no identity is known of it yet,
    /// so none can differ from it.
    var unmet: Bool { installation == nil && direct == nil && endpoint.fingerprints.isEmpty }

    mutating func forgetSession() {
        keeper = nil
        selected = nil
        remote = nil
    }
}

enum Vault {
    private static let service = (Bundle.main.bundleIdentifier ?? "Moonship") + ".ssh"

    private static func query(_ name: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: name,
            kSecAttrSynchronizable as String: false,
        ]
    }

    static func read<T: Decodable>(_ type: T.Type, _ name: String) throws -> T? {
        var q = query(name)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(q as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else { throw keychainError(status) }
        return try JSONDecoder().decode(type, from: data)
    }

    static func save(_ value: some Encodable, _ name: String) throws {
        var q = query(name)
        let values: [String: Any] = [
            kSecValueData as String: try JSONEncoder().encode(value),
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
        var status = SecItemUpdate(q as CFDictionary, values as CFDictionary)
        if status == errSecItemNotFound {
            q.merge(values, uniquingKeysWith: { _, new in new })
            status = SecItemAdd(q as CFDictionary, nil)
        }
        if status != errSecSuccess { throw keychainError(status) }
    }

    static func delete(_ name: String) throws {
        let status = SecItemDelete(query(name) as CFDictionary)
        if status != errSecSuccess && status != errSecItemNotFound { throw keychainError(status) }
    }

    private static func keychainError(_ status: OSStatus) -> Error {
        BridgeFailure.remote(
            (SecCopyErrorMessageString(status, nil) as String?) ?? String(localized: "Keychain unavailable."))
    }
}
