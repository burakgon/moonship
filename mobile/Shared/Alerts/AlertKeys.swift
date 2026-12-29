import Foundation
import Security

/// What the app leaves for its extension: the keys that open the boxes, and
/// what the words of an alert depend on.
struct AlertKeys: Codable, Equatable, Sendable {
    struct Computer: Codable, Equatable, Sendable {
        /// The app's own number for it.
        let id: UUID
        /// As the app calls it.
        var name: String
        /// What it knows this phone by: made by chance, for it alone.
        let phone: String
        let key: Data
        /// How many seconds its clock was before the phone's as it last answered.
        var ahead: Double = 0

        init(id: UUID, name: String) {
            self.id = id
            self.name = name
            phone = Data(Self.chance(16)).map { String(format: "%02x", $0) }.joined()
            key = Data(Self.chance(32))
        }

        private static func chance(_ count: Int) -> [UInt8] {
            var system = SystemRandomNumberGenerator()
            return (0..<count).map { _ in UInt8.random(in: .min ... .max, using: &system) }
        }
    }

    var computers = [Computer]()
    /// The phone has several computers: an alert says of which it is.
    var several = false
    /// "Lock Moonship" is on: an alert says nothing.
    var locked = false

    /// The computer whose key opens a box, and what was in it.
    func open(_ box: String) -> (computer: Computer, opened: AlertBox.Opened)? {
        for computer in computers {
            if let opened = AlertBox.open(box, with: computer.key) { return (computer, opened) }
        }
        return nil
    }
}

/// Where they lie: a group of the Keychain that the app and its extension
/// share, read from the first unlock after a start on, and never on another
/// device.
struct AlertKeychain: Sendable {
    /// The group by its whole name, as this build has it; nil where it has none.
    static let group = (Bundle.main.object(forInfoDictionaryKey: "MoonshipAlertsKeychain") as? String)
        .flatMap { $0.isEmpty ? nil : $0 }

    var group = Self.group
    var name = "keys"

    private var query: [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "com.bgnresearch.moonship.mobile.alerts",
            kSecAttrAccount as String: name,
            kSecAttrSynchronizable as String: false,
        ]
        if let group { query[kSecAttrAccessGroup as String] = group }
        return query
    }

    /// They could not be read, as before the first unlock: that is not the same as none.
    struct Closed: Error {}

    func read() throws(Closed) -> AlertKeys? {
        var query = query
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = found as? Data else { throw Closed() }
        return try? JSONDecoder().decode(AlertKeys.self, from: data)
    }

    /// Whether it is kept.
    func save(_ keys: AlertKeys) -> Bool {
        guard let data = try? JSONEncoder().encode(keys) else { return false }
        let values: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        var query = query
        var status = SecItemUpdate(query as CFDictionary, values as CFDictionary)
        if status == errSecItemNotFound {
            query.merge(values) { _, new in new }
            status = SecItemAdd(query as CFDictionary, nil)
        }
        return status == errSecSuccess
    }

    func delete() { SecItemDelete(query as CFDictionary) }
}
