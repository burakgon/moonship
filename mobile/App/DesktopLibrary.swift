import Foundation
import MoonshipBridge
import OpenScreensCore
import OpenScreensUI

typealias DesktopComputer = OpenScreensCore.Computer

/// An address offered by discovery never carries a login or a trust
/// decision. Only selecting a saved desktop retrieves its own credential.
struct DesktopAddress: Equatable {
    enum Kind: String, CaseIterable {
        case mac, vnc, rdp
        var port: Int { self == .rdp ? 3389 : 5900 }
        var platform: ComputerKind {
            switch self {
            case .mac: .mac
            case .rdp: .windows
            case .vnc: .linux
            }
        }
    }
    var kind = Kind.mac
    var label = ""
    var address = ""
    var port = "5900"
    var username = ""
    var quality = QualityMode.highPerformance
    var sound = true
    var observe = false
    var fit = true
    var directTouch = false
    var clipboard = false

    init() {}

    init(saved desktop: DesktopComputer) {
        kind = desktop.remoteProtocol == .rdp ? .rdp : desktop.kind == .mac ? .mac : .vnc
        label = desktop.name
        address = desktop.host
        port = String(desktop.port)
        username = kind == .vnc ? "" : desktop.username ?? ""
        let settings = desktop.settings
        if kind == .mac { quality = settings.quality }
        sound = settings.remoteAudio
        observe = settings.observeOnly
        fit = settings.resolution == .matchWindow
        directTouch = settings.touchInput == .touch
        clipboard = false
    }

    @MainActor init(host: Computer?) {
        guard let host, host.profile.route == nil else { return }
        label = host.profile.name
        address = host.online && !host.address.isEmpty ? host.address : host.profile.endpoint.host
        username = host.profile.endpoint.user
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { username = "developer" }
        #endif
    }
    mutating func change(to next: Kind) {
        if Int(port) == kind.port || port.isEmpty { port = String(next.port) }
        kind = next
        if next == .vnc {
            sound = false
            username = ""
        }
        if next == .mac { sound = true }
    }
    mutating func accept(_ hint: ComputerHint) {
        let os = hint.system.lowercased()
        let next: Kind =
            os.contains("win") && os != "darwin"
            ? .rdp : ["linux", "freebsd", "openbsd", "netbsd"].contains(os) ? .vnc : .mac
        change(to: next)
        address = hint.address
        label = hint.name
        username = ""
        port = String(hint.port == 22 ? next.port : hint.port)
    }
    var portIsValid: Bool { Profile.connectionPort(port) > 0 }
    var target: DesktopComputer? {
        let input = address.trimmingCharacters(in: .whitespacesAndNewlines)
        let port = Profile.connectionPort(port)
        guard port > 0, Endpoint(host: input, port: port, user: "desktop").valid,
            !input.contains(where: { "\\?#%".contains($0) }),
            !input.unicodeScalars.contains(where: { $0.properties.isBidiControl }),
            !username.unicodeScalars.contains(where: {
                CharacterSet.controlCharacters.contains($0) || $0.properties.isBidiControl
            }),
            username.utf8.count < 256, label.utf8.count < 256
        else { return nil }
        let host = input.hasPrefix("[") && input.hasSuffix("]") ? String(input.dropFirst().dropLast()) : input
        var settings = ConnectionSettings.defaults(for: kind.platform)
        if kind == .mac { settings.quality = quality }
        settings.frameRate = 60
        settings.resolution = fit ? .matchWindow : .remote
        settings.remoteAudio = sound && kind != .vnc
        settings.syncVideoToAudio = false
        settings.touchInput = directTouch ? .touch : .trackpad
        settings.sharedClipboard = clipboard && !observe
        settings.observeOnly = observe
        settings.offerPasswordAtLoginWindow = false
        settings.lockOnDisconnect = false
        settings.curtainOnConnect = false
        let account = username.trimmingCharacters(in: .whitespaces)
        return DesktopComputer(
            name: label.trimmingCharacters(in: .whitespacesAndNewlines),
            host: host, port: port, username: kind == .vnc || account.isEmpty ? nil : account, kind: kind.platform,
            remoteProtocol: kind == .rdp ? .rdp : .vnc, settings: settings)
    }
}

/// Use a separate, device-only Keychain namespace. Neither a shell
/// password nor a terminal key is ever proposed to a display server.
private final class ScreenSecrets: SecretStorage {
    private let lock = NSLock()
    private let key = "desktop.secrets.v1"
    private func read() throws -> [String: Data] {
        try Vault.read([String: Data].self, key) ?? [:]
    }
    func data(account: String) throws -> Data? { try lock.withLock { try read()[account] } }
    func accounts() throws -> [String] { try lock.withLock { Array(try read().keys) } }
    func set(_ data: Data?, account: String) throws {
        try lock.withLock {
            var values = try read()
            guard values[account] != data else { return }
            values[account] = data
            if values.isEmpty { try Vault.delete(key) } else { try Vault.save(values, key) }
        }
    }
}

@Observable @MainActor final class DesktopLibrary {
    static let shared: DesktopLibrary = {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { return DesktopLibrary(memory: true) }
        #endif
        return DesktopLibrary(memory: false)
    }()

    let model: AppModel
    let trusted: KnownHostsStore
    var issue: String?
    var actionError: String?
    var items: [DesktopComputer] { model.library.computers }
    private static let storageKey = "desktop.library.v1"

    init(memory: Bool) {
        let library = LibraryStore(fileURL: nil, backupsDirectory: nil)
        let defaults =
            UserDefaults(suiteName: "com.bgnresearch.moonship.screen" + (memory ? ".sample" : "")) ?? .standard
        let settings = AppSettings(defaults: defaults)
        settings.savesSessionPreviews = false
        settings.syncsWithICloud = false
        settings.showsNearbyComputers = false
        settings.tailscaleEnabled = false
        let storage: any SecretStorage = memory ? InMemorySecretStorage() : ScreenSecrets()
        model = AppModel(library: library, settings: settings, credentials: CredentialStore(storage: storage))
        let file = URL.applicationSupportDirectory.appending(path: "DesktopIdentity/TrustedServers.json")
        trusted = .screenSharingServers(fileURL: memory ? nil : file)
        guard !memory else { return }
        do {
            var root = file.deletingLastPathComponent()
            try FileManager.default.createDirectory(
                at: root, withIntermediateDirectories: true,
                attributes: [.protectionKey: FileProtectionType.complete])
            var attributes = URLResourceValues()
            attributes.isExcludedFromBackup = true
            try root.setResourceValues(attributes)
            if let data = try Vault.read(Data.self, Self.storageKey) {
                _ = library.merge(try LibraryDocument.decode(data))
            }
            library.onChange = { [weak self] doc in
                do { try Vault.save(doc.encoded(), Self.storageKey) } catch { self?.issue = error.localizedDescription }
            }
        } catch { issue = error.localizedDescription }
    }

    func open(_ computer: DesktopComputer, rememberAddress: Bool) -> RemoteSession {
        let known = model.library.computer(computer.id)
        let value = known ?? (rememberAddress ? model.library.add(computer) : computer)
        return RemoteSession(
            computer: value, isSaved: known != nil || rememberAddress,
            library: model.library, credentials: model.credentials, settings: model.settings,
            sshKeys: model.sshKeys, knownHosts: model.knownHosts, trustedServers: trusted, previews: model.previews)
    }

    func hasLogin(for item: DesktopComputer) -> Bool {
        CredentialStore.Kind.allCases.contains { model.credentials.hasPassword(for: item.id, kind: $0) }
    }

    @discardableResult
    func forgetLogin(_ item: DesktopComputer) -> Bool {
        do {
            for kind in CredentialStore.Kind.allCases {
                try model.credentials.setPassword(nil, for: item.id, kind: kind)
            }
            actionError = nil
            return true
        } catch {
            actionError = String(localized: "Couldn’t remove the saved login. Unlock this device and try again.")
            return false
        }
    }

    /// Removing a trust decision must not leave an unattended saved
    /// password ready to send to a future occupant of the same address.
    func forgetIdentity(_ entry: KnownHostsStore.Entry?) throws {
        func canonical(_ text: String) -> String {
            text.trimmingCharacters(in: .whitespaces).lowercased().trimmingCharacters(
                in: CharacterSet(charactersIn: "[]."))
        }
        for item in items {
            if let entry, item.port != entry.port || canonical(item.host) != canonical(entry.host) { continue }
            for kind in CredentialStore.Kind.allCases {
                try model.credentials.setPassword(nil, for: item.id, kind: kind)
            }
        }
        if let entry {
            try trusted.remove(host: entry.host, port: entry.port)
        } else {
            try trusted.removeAll()
        }
    }

    func remove(_ item: DesktopComputer) {
        guard forgetLogin(item) else { return }
        model.library.delete(item.id)
    }
}
