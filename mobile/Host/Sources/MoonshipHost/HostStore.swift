import CryptoKit
import Darwin
import Foundation
import MoonshipLink
import Network

/// All configuration changes are local actions. There is no network
/// request for enrolling a key, picking a listener or changing access.
struct HostStore: Sendable {
    struct Settings: Codable, Equatable {
        var addresses: [String]
        var port: UInt16
        var advertise: Bool
        var screens = false
        var input = false
        var directory = false
        var web: Bool?
        var links: Bool?
        func validate() throws {
            guard !addresses.isEmpty && addresses.count <= 12 && Set(addresses).count == addresses.count,
                port >= 1024, !input || screens
            else { throw LinkFailure.invalid }
            for address in addresses {
                guard address == "tailscale" || Self.isUnicast(address) else { throw LinkFailure.invalid }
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

    private func load<T: Decodable>(_ type: T.Type, _ name: String) throws -> T {
        let directory = try FileManager.default.attributesOfItem(atPath: home.path)
        guard directory[.type] as? FileAttributeType == .typeDirectory,
            (directory[.ownerAccountID] as? NSNumber)?.uint32Value == geteuid(),
            let access = directory[.posixPermissions] as? NSNumber, access.intValue & 0o077 == 0
        else { throw LinkFailure.untrusted }
        let url = home.appending(path: name)
        let info = try FileManager.default.attributesOfItem(atPath: url.path)
        guard info[.type] as? FileAttributeType == .typeRegular,
            let fileSize = info[.size] as? NSNumber, fileSize.intValue <= 64 << 10,
            let mode = info[.posixPermissions] as? NSNumber, mode.intValue & 0o077 == 0,
            (info[.ownerAccountID] as? NSNumber)?.uint32Value == geteuid()
        else { throw LinkFailure.untrusted }
        return try JSONDecoder().decode(type, from: Data(contentsOf: url))
    }
    private func save(_ value: some Encodable, _ name: String) throws {
        let file = home.appending(path: name)
        try JSONEncoder().encode(value).write(to: file, options: [.atomic])
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }
    private func locked<T>(_ block: () throws -> T) throws -> T {
        let file = open(home.appending(path: "changes.lock").path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard file >= 0 else { throw LinkFailure.unavailable }
        defer { Darwin.close(file) }
        guard flock(file, LOCK_EX) == 0 else { throw LinkFailure.unavailable }
        return try block()
    }

    func configure(_ settings: Settings) throws {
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
    func grant(_ publicKey: Data) throws -> LinkGrant {
        let publicKey = try P256.Signing.PublicKey(x963Representation: publicKey)
        return try locked {
            let settings = try settings()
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
            entries.append(Member(pin: client, expires: expiry))
            try save(entries, "members.json")
            return LinkGrant(
                certificate: certificate, server: Data(SHA256.hash(data: host.certificate)), port: settings.port,
                expires: expiry)
        }
    }
    func revoke(_ pin: Data?) throws {
        try locked {
            try save(try members().filter { pin != nil && $0.pin != pin }, "members.json")
        }
    }
}
