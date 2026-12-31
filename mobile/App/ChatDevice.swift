import MoonshipBridge
import MoonshipLink
import SwiftUI

/// The simulator or emulator that a step of an agent's works with: by
/// `moonship device`, by Xcode's own `simctl`, by `adb`, or in a test that
/// runs on one.
struct DeviceCommand: Equatable {
    /// As the step names it: by its name, its id or an emulator's number.
    /// None where that is left open.
    var name: String?

    private static let tool = "moonship_device_"
    /// Nobody looks at a device by these.
    private static let apart: Set = [
        "list", "kinds", "help", "delete", "runtime", "runtimes", "pair", "devices", "version", "start-server", "kill-server",
        "connect", "disconnect",
    ]
    /// What `simctl` and `moonship device` do to the device that comes next.
    private static let begins: Set = ["start", "stop", "restart", "erase", "create", "rename"]

    /// What each of them is called by, or has in its line.
    private static let signs = ["simctl", "adb", "device", "emulator", "xcodebuild"]

    /// The last one of a step; none where it did something else.
    init?(_ step: ChatItem) {
        guard step.kind == "step" else { return nil }
        let line = step["what"]?.string ?? ""
        for said in [line, step["title"]?.string ?? ""] {
            guard let at = said.range(of: Self.tool) else { continue }
            guard !Self.apart.contains(String(said[at.upperBound...].prefix { $0.isLetter || $0 == "_" })) else { continue }
            return
        }
        // Most lines have nothing of it, and a long turn has many.
        guard step["verb"]?.string == "run", Self.signs.contains(where: line.contains) else { return nil }
        for words in BrowserCommand.parts(line).reversed() {
            guard let found = Self.read(words[...]) else { continue }
            name = found.name
            return
        }
        return nil
    }

    private init(name: String?) { self.name = name }

    private static func read(_ words: ArraySlice<String>) -> DeviceCommand? {
        guard let program = words.first.map(BrowserCommand.name) else { return nil }
        let rest = words.dropFirst()
        /// What comes after an option.
        func after(_ option: String, in rest: ArraySlice<String>) -> String? {
            rest.firstIndex(of: option).flatMap { rest.index(after: $0) < rest.endIndex ? rest[$0 + 1] : nil }
        }
        switch program {
        case "xcrun": return read(rest)
        case "moonship":
            // One of another computer is not on this one's list.
            guard rest.first == "device", let what = rest.dropFirst().first, !apart.contains(what) else { return nil }
            let told = rest.dropFirst(2)
            if begins.contains(what), let own = told.first, !own.hasPrefix("-") {
                return DeviceCommand(name: what == "rename" ? told.dropFirst().first ?? own : own)
            }
            return DeviceCommand(name: after("--on", in: rest))
        case "simctl":
            guard let what = rest.first, !apart.contains(what) else { return nil }
            let device = rest.dropFirst().first { !$0.hasPrefix("-") }
            return DeviceCommand(name: device == "booted" ? nil : device)
        case "adb":
            let serial = after("-s", in: rest)
            let what = rest.first { !$0.hasPrefix("-") && $0 != serial }
            guard let what, !apart.contains(what) else { return nil }
            return DeviceCommand(name: serial)
        case "emulator":
            let named = after("-avd", in: rest) ?? rest.first { $0.hasPrefix("@") }.map { String($0.dropFirst()) }
            return named.map { DeviceCommand(name: $0) }
        case "xcodebuild":
            guard rest.contains(where: { $0.hasPrefix("test") }), let place = after("-destination", in: rest),
                place.contains("Simulator")
            else { return nil }
            let told = place.split(separator: ",").map { $0.split(separator: "=", maxSplits: 1).map(String.init) }
            return DeviceCommand(name: (told.first { $0.first == "id" } ?? told.first { $0.first == "name" })?.last)
        default: return nil
        }
    }

    /// What a person calls it, where the step has more than its number.
    var called: String? {
        guard let name, UUID(uuidString: name) == nil, !name.hasPrefix("emulator-") else { return nil }
        return name.hasPrefix("avd:") ? String(name.dropFirst(4)) : name
    }
}

/// Opens the device that a step worked with, live, on this phone.
struct ChatStepDevice: View {
    let step: ChatItem
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if let command = DeviceCommand(step) {
            Group {
                if host.hasDevices {
                    Button {
                        fleet.panel = .devices(host.id, command.name)
                    } label: {
                        Label {
                            (command.called.map { Text("Show \($0)") } ?? Text("Show the Device")).lineLimit(1)
                        } icon: {
                            Image(systemName: "iphone")
                        }
                        .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Brand.blue).frame(minHeight: 36)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("chat-step-device-" + step.id)
                } else {
                    Color.clear.frame(height: 0)
                }
            }
            .task { await host.lookForDevices() }
        }
    }
}
