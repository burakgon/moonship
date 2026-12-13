import Foundation

/// Only a booted simulator can be selected. Physical devices never enter
/// this list. Never issue a capture on the ambiguous "booted" alias.
public struct RemoteSimulator: Identifiable, Hashable, Sendable {
    public let id: UUID
    public let name, runtime: String
    public let hasHinge: Bool
    public let deviceType: String

    static func parse(_ bytes: Data) throws -> [RemoteSimulator] {
        struct Device: Decodable {
            let udid: UUID
            let name, state: String
            let isAvailable: Bool
            let deviceTypeIdentifier: String?
        }
        struct Result: Decodable { let devices: [String: [Device]] }
        let collection = try JSONDecoder().decode(Result.self, from: bytes)
        var result = [Self]()
        for (key, devices) in collection.devices {
            let parts = key.split(separator: ".").last?.split(separator: "-") ?? []
            let version = parts.dropFirst().prefix { Int($0) != nil }.joined(separator: ".")
            let runtime = [parts.first.map(String.init) ?? "", version].filter { !$0.isEmpty }.joined(separator: " ")
            for device in devices where device.isAvailable && device.state == "Booted" {
                let type = device.deviceTypeIdentifier ?? ""
                result.append(
                    Self(
                        id: device.udid, name: device.name, runtime: runtime,
                        hasHinge: type.localizedCaseInsensitiveContains("duo"), deviceType: type))
            }
        }
        return result.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    public struct Display: Hashable, Identifiable, Sendable {
        public let name: String
        public let active: Bool
        public let displayId: Int
        public let primary: Bool?
        public let currentOrientation: String?
        public let nativeSize: [Int]?
        public var id: Int { displayId }
    }

    func decodeDisplays(_ bytes: Data) throws -> [Display] {
        struct Panel: Decodable {
            let displayId: Int
            let name: String
            let active, primary: Bool?
            let backlightState, currentOrientation: String?
            let nativeSize: [Int]?
        }
        struct Response: Decodable {
            struct Result: Decodable { let displays: [Panel] }
            let result: Result
        }
        let panels = try JSONDecoder().decode(Response.self, from: bytes).result.displays
        guard Set(panels.map(\.displayId)).count == panels.count else { throw BridgeFailure.malformed }
        return try panels.map { item in
            guard (0...65535).contains(item.displayId) else { throw BridgeFailure.malformed }
            // Xcode omits active on single-panel devices (including iPad
            // and Apple Watch). A Duo's cover stays primary even when dark.
            let single = !hasHinge && panels.count == 1 && item.primary == true && item.backlightState == "activeOn"
            return Display(
                name: item.name, active: item.active ?? single, displayId: item.displayId, primary: item.primary,
                currentOrientation: item.currentOrientation, nativeSize: item.nativeSize)
        }
    }

    public func displays(on ssh: SSHSession) async throws -> [Display] {
        let bytes = try await ssh.run(
            "exec xcrun devicectl device info displays --timeout 5 --device " + id.uuidString + " --json-output -",
            limit: 1 << 20, seconds: 7)
        return try decodeDisplays(bytes)
    }

    public func frame(on ssh: SSHSession, display: Int?) async throws -> Data {
        var option = ""
        if let display {
            guard (0...65535).contains(display) else { throw BridgeFailure.malformed }
            option = "--display=" + String(display)
        }
        // simctl screenshot writes a file even for "-". Use a private folder
        // for one frame only and clean it on error, disconnect and success.
        let body = #"""
            set -eu
            umask 077
            dir=$(mktemp -d "${TMPDIR:-/tmp}/moonship-view.XXXXXXXX")
            trap 'rm -f "$dir/frame.jpg"; rmdir "$dir"' EXIT
            trap 'exit 1' HUP INT TERM
            xcrun simctl io \#(id.uuidString) screenshot --type=jpeg --mask=black \#(option) "$dir/frame.jpg" >/dev/null
            cat "$dir/frame.jpg"
            """#
        let bytes = try await ssh.run("exec /bin/sh -c " + Shell.quote(body), limit: 12 << 20, seconds: 10)
        guard bytes.starts(with: [0xff, 0xd8, 0xff]) else { throw BridgeFailure.malformed }
        return bytes
    }
}

extension SSHSession {
    public func simulators() async throws -> [RemoteSimulator] {
        try RemoteSimulator.parse(await run("exec xcrun simctl list devices booted -j", limit: 4 << 20, seconds: 10))
    }
}
