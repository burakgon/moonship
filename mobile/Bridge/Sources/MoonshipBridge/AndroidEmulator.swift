import Foundation

/// AVDs on a computer with Android SDK platform-tools. A USB serial,
/// arbitrary network endpoint or the default device can never be a target.
public struct AndroidEmulator: Identifiable, Hashable, Sendable {
    public let id: String
    public let model: String
    let transport: UInt64

    private static let path = #"""
        set -eu
        export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/Library/Android/sdk/platform-tools:$HOME/Android/Sdk/platform-tools"
        if [ -n "${ANDROID_HOME:-}" ]; then export PATH="$PATH:$ANDROID_HOME/platform-tools"; fi

        """#

    static func parse(_ data: Data) -> [Self] {
        var found = Set<String>()
        var devices = [Self]()
        for line in String(decoding: data, as: UTF8.self).split(whereSeparator: \.isNewline) {
            let fields = line.split(whereSeparator: \.isWhitespace)
            guard fields.count >= 3, fields[1] == "device", fields[0].hasPrefix("emulator-"),
                let port = UInt16(fields[0].dropFirst(9)), port >= 1024,
                String(fields[0]) == "emulator-" + String(port),
                let field = fields.first(where: { $0.hasPrefix("transport_id:") }),
                let transport = UInt64(field.dropFirst(13)), transport > 0,
                found.insert(String(fields[0])).inserted
            else { continue }
            let model = fields.first(where: { $0.hasPrefix("model:") }).map { String($0.dropFirst(6).prefix(64)) }
            devices.append(Self(id: String(fields[0]), model: model ?? "Android", transport: transport))
        }
        return devices
    }

    /// This is deliberately a separate action. Running adb can start its
    /// local server, so opening the Apple simulator list must not invoke it.
    public static func running(on ssh: SSHSession) async throws -> [Self] {
        let script =
            path + #"""
                command -v adb >/dev/null || exit 127
                devices=$(adb devices -l)
                printf '%s\n' "$devices" | awk '$1 ~ /^emulator-[0-9]+$/ && $2 == "device"'
                """#
        return parse(try await ssh.run("exec /bin/sh -c " + Shell.quote(script), limit: 65536, seconds: 12))
    }

    public struct Frame: Sendable {
        public let image: Data
        fileprivate let serial: String
        fileprivate let state: String
        fileprivate let width, height: Int

        init(serial: String, bytes: Data) throws {
            guard let end = bytes.prefix(80).firstIndex(of: 10) else { throw BridgeFailure.malformed }
            let signal = String(decoding: bytes[..<end], as: UTF8.self)
            let fields = signal.split(separator: ":")
            guard fields.count == 2, UUID(uuidString: String(fields[0])) != nil,
                ["0", "1", "2", "3"].contains(String(fields[1]))
            else { throw BridgeFailure.malformed }
            let png = Data(bytes.dropFirst(bytes.distance(from: bytes.startIndex, to: end) + 1))
            guard png.count >= 24,
                png.starts(with: [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82])
            else { throw BridgeFailure.malformed }
            func dimension(_ range: Range<Int>) -> Int {
                png[range].reduce(0) { $0 * 256 + Int($1) }
            }
            width = dimension(16..<20)
            height = dimension(20..<24)
            guard (1...16384).contains(width), (1...16384).contains(height), width * height <= 32_000_000
            else { throw BridgeFailure.overflow }
            image = png
            self.serial = serial
            state = signal
        }

        public func sameDisplay(as other: Self) -> Bool {
            serial == other.serial && state == other.state && width == other.width && height == other.height
        }
    }

    // Pin each invocation to the transport as well as the serial. A reboot
    // can reuse both. A new boot or rotation invalidates the last picture.
    private var inspection: String {
        Self.path + #"""
            avd() { adb -t \#(transport) "$@"; }
            [ "$(avd get-serialno)" = \#(Shell.quote(id)) ] || exit 1
            [ "$(avd shell getprop ro.kernel.qemu)" = 1 ] || exit 1
            boot=$(avd shell cat /proc/sys/kernel/random/boot_id)
            orientation=$(avd shell dumpsys display | awk -F= '/^[[:space:]]*mCurrentOrientation=[0-3]$/{print $2; exit}')
            state="$boot:$orientation"

            """#
    }

    public func frame(on ssh: SSHSession) async throws -> Frame {
        let script =
            inspection + #"""
                printf '%s\n' "$state"
                avd exec-out screencap -p
                """#
        let bytes = try await ssh.run("exec /bin/sh -c " + Shell.quote(script), limit: 16 << 20, seconds: 12)
        return try Frame(serial: id, bytes: bytes)
    }

    func command(_ action: SimulatorAction, frame: Frame) throws -> String {
        guard frame.serial == id else { throw BridgeFailure.malformed }
        let input = try action.androidInput(width: frame.width, height: frame.height)
        let script =
            inspection + #"""
                [ "$state" = \#(Shell.quote(frame.state)) ] || { echo "Display changed" >&2; exit 1; }
                avd \#(input)
                """#
        return "exec /bin/sh -c " + Shell.quote(script)
    }

    public func send(_ action: SimulatorAction, frame: Frame, on ssh: SSHSession) async throws {
        try Task.checkCancellation()
        _ = try await ssh.run(command(action, frame: frame), limit: 8192, seconds: 8)
    }
}
