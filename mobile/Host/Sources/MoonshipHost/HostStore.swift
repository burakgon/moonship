import CryptoKit
import Darwin
import Foundation
import MoonshipLink
import Network

/// All access changes require local authorization. A pairing invitation
/// accepts a public key only after confirmation in the foreground window.
struct HostStore: Sendable {
    struct Settings: Codable, Equatable {
        var addresses: [String]
        var port: UInt16
        var advertise: Bool
        var screens = false
        var input = false
        var directory = false
        /// What was chosen for web pages; nil where nobody ever did.
        var web: Bool?
        // Older versions have no enabled field. Preserve their network
        // selection and all explicit permissions during the upgrade.
        var enabled: Bool?
        /// A phone that gets in has a Terminal here, which reaches no less.
        var opensPages: Bool { web != false }
        static let initial = Self(addresses: ["local"], port: 47761, advertise: false, enabled: true)

        func endpoints(on interfaces: [HostInterface], tailscale: String?) -> Set<String> {
            let available = Set(interfaces.map(\.address))
            var requested = Set(addresses)
            if requested.remove("local") != nil {
                requested.formUnion(interfaces.filter(\.privateLAN).map(\.address))
            }
            if requested.remove("tailscale") != nil, let tailscale { requested.insert(tailscale) }
            return enabled == false ? [] : requested.intersection(available)
        }

        func validate() throws {
            guard !addresses.isEmpty && addresses.count <= 12 && Set(addresses).count == addresses.count,
                port >= 1024, !input || screens
            else { throw LinkFailure.invalid }
            for address in addresses {
                guard address == "local" || address == "tailscale" || Self.isUnicast(address) else {
                    throw LinkFailure.invalid
                }
            }
        }

        static func isUnicast(_ host: String) -> Bool {
            guard !host.contains("%"), !host.isEmpty else { return false }
            if let v4 = IPv4Address(host) {
                return v4.rawValue.first != 0 && (v4.rawValue.first ?? 255) < 224
            }
            if let v6 = IPv6Address(host) {
                return v6.rawValue.first != 255 && v6.rawValue.contains(where: { $0 != 0 })
                    && !v6.isIPv4Mapped
            }
            return false
        }
    }
    private struct HostKey: Codable {
        let key: Data
        let certificate: Data
        let expires: Int64
    }
    struct Member: Codable {
        let pin: Data
        let expires: Int64
    }
    let home: URL
    static var standard: HostStore {
        #if DEBUG
            if let dir = fixtureDirectory {
                return .init(home: dir.appending(path: "Direct", directoryHint: .isDirectory))
            }
        #endif
        return .init(
            home: URL.applicationSupportDirectory.appending(path: "Moonship/Direct", directoryHint: .isDirectory))
    }

    #if DEBUG
        static var fixtureDirectory: URL? {
            guard let location = ProcessInfo.processInfo.environment["MS_DIRECT_FIXTURE"],
                location.hasPrefix("/"), !location.contains(".."),
                URL(filePath: location).lastPathComponent.hasPrefix(".moonship-check."),
                ProcessInfo.processInfo.environment["MOONSHIP_RUNTIME_DIR"] == location + "/run"
            else { return nil }
            return URL(filePath: location, directoryHint: .isDirectory)
        }
    #endif

    /// What is this account's own. Where others could do no more than look at
    /// it, as after a copy without its permissions, it is closed to them: what
    /// they could have written is the only one that is not believed.
    private static func own(_ path: String, _ type: FileAttributeType) throws -> [FileAttributeKey: Any] {
        let info = try FileManager.default.attributesOfItem(atPath: path)
        guard info[.type] as? FileAttributeType == type,
            (info[.ownerAccountID] as? NSNumber)?.uint32Value == geteuid(),
            let mode = (info[.posixPermissions] as? NSNumber)?.intValue, mode & 0o022 == 0
        else { throw LinkFailure.untrusted }
        if mode & 0o077 != 0 {
            try FileManager.default.setAttributes([.posixPermissions: mode & 0o700], ofItemAtPath: path)
        }
        return info
    }
    private func load<T: Decodable>(_ type: T.Type, _ name: String) throws -> T {
        _ = try Self.own(home.path, .typeDirectory)
        let url = home.appending(path: name)
        let info = try Self.own(url.path, .typeRegular)
        guard let fileSize = info[.size] as? NSNumber, fileSize.intValue <= 64 << 10
        else { throw LinkFailure.untrusted }
        return try JSONDecoder().decode(type, from: Data(contentsOf: url))
    }
    /// Whole or not at all, closed to others from its first byte on, and on
    /// the disk itself before anybody hears of it: a phone that was told it is
    /// in asks no more. Only ever under `changes.lock`.
    private func save(_ value: some Encodable, _ name: String) throws {
        let data = try JSONEncoder().encode(value)
        let path = home.appending(path: name).path
        let partial = path + ".partial"
        unlink(partial)
        let file = open(partial, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard file >= 0 else { throw LinkFailure.unavailable }
        let count = data.withUnsafeBytes { Darwin.write(file, $0.baseAddress, $0.count) }
        let written = count == data.count && Self.flush(file)
        Darwin.close(file)
        guard written, Darwin.rename(partial, path) == 0 else {
            unlink(partial)
            throw LinkFailure.unavailable
        }
        // The name is the folder's own to flush.
        let folder = open(home.path, O_RDONLY | O_CLOEXEC)
        guard folder >= 0 else { return }
        _ = Self.flush(folder)
        Darwin.close(folder)
    }
    private static func flush(_ file: Int32) -> Bool { fcntl(file, F_FULLFSYNC) == 0 || fsync(file) == 0 }
    private func locked<T>(_ block: () throws -> T) throws -> T {
        let file = open(home.appending(path: "changes.lock").path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard file >= 0 else { throw LinkFailure.unavailable }
        defer { Darwin.close(file) }
        guard flock(file, LOCK_EX) == 0 else { throw LinkFailure.unavailable }
        return try block()
    }

    /// Only a genuinely new installation receives the defaults. A damaged
    /// or inaccessible settings file must never turn sharing back on.
    func prepare() throws -> Settings {
        let path = home.appending(path: "settings.json").path
        var attributes = stat()
        if lstat(path, &attributes) != 0 && errno == ENOENT {
            try configure(.initial, ifAbsent: true)
        }
        return try settings()
    }

    /// For what Moonship had macOS ask the person so far.
    func asked() -> Set<HostAccess> { (try? load(Set<HostAccess>.self, "asked.json")) ?? [] }

    func asks(for access: HostAccess) throws {
        try locked { try save(asked().union([access]), "asked.json") }
    }

    func setEnabled(_ enabled: Bool) throws {
        try locked {
            var current = try settings()
            current.enabled = enabled
            try save(current, "settings.json")
        }
    }

    /// A person turns it on. What was kept and cannot be read any more is begun
    /// anew by that, with nothing allowed but to come in: by itself it never
    /// turns on again.
    func turnOn() throws {
        if (try? settings()) == nil { try configure(.initial) }
        try setEnabled(true)
    }

    func configure(_ settings: Settings, ifAbsent: Bool = false, replacing expected: Settings? = nil) throws {
        try settings.validate()
        guard geteuid() != 0 else { throw LinkFailure.rejected }
        try FileManager.default.createDirectory(
            at: home, withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700])
        let attributes = try FileManager.default.attributesOfItem(atPath: home.path)
        guard attributes[.type] as? FileAttributeType == .typeDirectory,
            (attributes[.ownerAccountID] as? NSNumber)?.uint32Value == geteuid()
        else { throw LinkFailure.untrusted }
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: home.path)
        try locked {
            if let expected, try self.settings() != expected { throw LinkFailure.rejected }
            if ifAbsent {
                var attributes = stat()
                guard lstat(home.appending(path: "settings.json").path, &attributes) != 0,
                    errno == ENOENT
                else { return }
                // A partially deleted configuration is not a clean install.
                for name in ["host.json", "members.json"] {
                    guard lstat(home.appending(path: name).path, &attributes) != 0,
                        errno == ENOENT
                    else { throw LinkFailure.untrusted }
                }
            }
            if !FileManager.default.fileExists(atPath: home.appending(path: "host.json").path) {
                let secret = P256.Signing.PrivateKey()
                let end = Date().addingTimeInterval(86400 * 365 * 3)
                let cert = try Issuer.certificate(for: secret.publicKey, signedBy: secret, expires: end, server: true)
                _ = try DeviceIdentity(certificate: cert, key: secret)
                try save(
                    HostKey(
                        key: secret.rawRepresentation, certificate: cert,
                        expires: Int64(end.timeIntervalSince1970)), "host.json")
            }
            if !FileManager.default.fileExists(atPath: home.appending(path: "members.json").path) {
                try save([Member](), "members.json")
            }
            try save(settings, "settings.json")
        }
    }
    func settings() throws -> Settings {
        let value = try load(Settings.self, "settings.json")
        try value.validate()
        return value
    }
    func identity() throws -> DeviceIdentity {
        let host = try load(HostKey.self, "host.json")
        guard host.expires > Int64(Date().timeIntervalSince1970) else { throw LinkFailure.expired }
        return try DeviceIdentity(
            certificate: host.certificate, key: P256.Signing.PrivateKey(rawRepresentation: host.key))
    }
    func allowed(_ pin: Data) -> Bool {
        guard pin.count == 32, let members = try? members() else { return false }
        return members.contains(where: { $0.pin == pin })
    }
    func members() throws -> [Member] {
        let now = Int64(Date().timeIntervalSince1970)
        return try load([Member].self, "members.json").filter { $0.expires > now }
    }
    func grant(_ publicKey: Data, pending: Bool = false) throws -> LinkGrant {
        let publicKey = try P256.Signing.PublicKey(x963Representation: publicKey)
        return try locked {
            let settings = try settings()
            guard settings.enabled != false else { throw LinkFailure.rejected }
            let host = try load(HostKey.self, "host.json")
            let privateKey = try P256.Signing.PrivateKey(rawRepresentation: host.key)
            let expiry = min(Int64(Date().timeIntervalSince1970) + 90 * 86400, host.expires)
            guard expiry > Int64(Date().timeIntervalSince1970) else { throw LinkFailure.expired }
            var entries = try members()
            guard entries.count < 32 else { throw LinkFailure.overflow }
            let certificate = try Issuer.certificate(
                for: publicKey, signedBy: privateKey,
                expires: Date(timeIntervalSince1970: TimeInterval(expiry)))
            let client = Data(SHA256.hash(data: certificate))
            if !pending {
                entries.append(Member(pin: client, expires: expiry))
                try save(entries, "members.json")
            }
            return LinkGrant(
                certificate: certificate, server: Data(SHA256.hash(data: host.certificate)), port: settings.port,
                expires: expiry)
        }
    }
    /// Commit only after the phone has proved possession of the private
    /// key, received the certificate and verified that they correspond.
    func accept(_ grant: LinkGrant) throws {
        try locked {
            let settings = try settings()
            guard settings.enabled != false, settings.port == grant.port, try identity().pin == grant.server,
                grant.expires > Int64(Date().timeIntervalSince1970)
            else { throw LinkFailure.rejected }
            var entries = try members()
            guard entries.count < 32 else { throw LinkFailure.overflow }
            let pin = Data(SHA256.hash(data: grant.certificate))
            guard !entries.contains(where: { $0.pin == pin }) else { throw LinkFailure.rejected }
            entries.append(Member(pin: pin, expires: grant.expires))
            try save(entries, "members.json")
        }
    }

    func revoke(_ pin: Data?) throws {
        try locked {
            try save(try members().filter { pin != nil && $0.pin != pin }, "members.json")
        }
    }
}
