import Foundation

public struct ChromiumPage: Decodable, Identifiable, Equatable, Sendable {
    public let page, terminal: UInt32
    public let title: String
    public let visible, selected, recording, feedback: Bool
    private let url: String
    private enum Key: String, CodingKey {
        case page, terminal, title, url, visible, selected, recording, feedback
    }
    public init(from decoder: Decoder) throws {
        let row = try decoder.container(keyedBy: Key.self)
        // macOS boxes some Objective-C expressions as numeric zero/one.
        // The Linux adapter writes JSON booleans.
        func flag(_ key: Key) throws -> Bool {
            if let value = try? row.decode(Bool.self, forKey: key) { return value }
            let value = try row.decode(UInt8.self, forKey: key)
            guard value <= 1 else { throw BridgeFailure.malformed }
            return value == 1
        }
        page = try row.decode(UInt32.self, forKey: .page)
        terminal = try row.decode(UInt32.self, forKey: .terminal)
        title = try row.decode(String.self, forKey: .title)
        url = try row.decode(String.self, forKey: .url)
        visible = try flag(.visible)
        selected = try flag(.selected)
        recording = try flag(.recording)
        feedback = try flag(.feedback)
    }
    public var id: UInt32 { page }

    fileprivate func matches(_ other: ChromiumPage) -> Bool {
        page == other.page && terminal == other.terminal && url == other.url
    }
    public var host: String { URLComponents(string: url)?.host ?? "" }
}

public struct ChromiumNode: Decodable, Identifiable, Hashable, Sendable {
    public enum State: Sendable, Decodable {
        case on, off, mixed

        public init(from decoder: Decoder) throws {
            let value = try decoder.singleValueContainer()
            if let flag = try? value.decode(Bool.self) {
                self = flag ? .on : .off
                return
            }
            if let flag = try? value.decode(Int.self), flag == 1 || flag == 0 {
                self = flag == 1 ? .on : .off
                return
            }
            switch try value.decode(String.self) {
            case "true": self = .on
            case "false": self = .off
            case "mixed": self = .mixed
            default: throw BridgeFailure.malformed
            }
        }
    }

    public let id, role, name: String
    public let disabled, checked, selected, expanded, pressed, readonly: State?

    private var enabled: Bool {
        guard disabled == nil || disabled == .off else { return false }
        guard id.first == "@", let number = Int32(id.dropFirst()) else { return false }
        return number > 0 && id == "@\(number)"
    }

    public var actionable: Bool {
        enabled && ["button", "link", "checkbox", "menuitem", "radio", "tab", "switch"].contains(role)
    }

    public enum Field: String, Sendable {
        case text = "fill"
        case option = "select"
    }

    public var field: Field? {
        guard enabled, readonly == nil || readonly == .off,
            !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else { return nil }
        switch role {
        case "textbox", "searchbox": return .text
        case "combobox": return .option
        default: return nil
        }
    }

    public static let fieldByteLimit = 2048

    public func accepts(_ text: String) -> Bool {
        guard let field, !text.isEmpty || field == .text, text.utf8.count <= Self.fieldByteLimit else { return false }
        return !text.unicodeScalars.contains { scalar in
            switch scalar.value {
            case 0...31, 127...159, 0x2028, 0x2029: true
            default: false
            }
        }
    }
}

public enum ChromiumAction: Sendable {
    case show, reload, back, forward, stop, devTools, up, down
    case phone, tablet, reset
    case click(ChromiumNode)
    case hover(ChromiumNode)
    case replace(ChromiumNode, String)
    case startRecording

    var arguments: [String] {
        get throws {
            switch self {
            case .show: return ["show"]
            case .reload: return ["reload"]
            case .back: return ["back"]
            case .forward: return ["forward"]
            case .stop: return ["stop"]
            case .devTools: return ["devtools"]
            case .up: return ["scroll", "0", "-480"]
            case .down: return ["scroll", "0", "480"]
            case .phone: return ["viewport", "390", "844"]
            case .tablet: return ["viewport", "820", "1180"]
            case .reset: return ["viewport", "reset"]
            case .click(let node), .hover(let node):
                guard node.actionable else { throw BridgeFailure.malformed }
                if case .hover = self { return ["hover", node.id] }
                return ["click", node.id]
            case .replace(let node, let value):
                guard let field = node.field, node.accepts(value) else { throw BridgeFailure.malformed }
                return [field.rawValue, node.id, value]
            case .startRecording: return ["record", "start"]
            }
        }
    }
}

public enum ChromiumReport: String, CaseIterable, Sendable {
    case text, picked, console, network, feedback
}

@MainActor
public final class DesktopBrowser {
    private let bridge: Bridge
    private let pipe: SSHPipe
    public private(set) var helper: TerminalID?
    private var requesting = false
    public var connected: Bool { helper != nil && bridge.ready && pipe.active }
    private var pages = [ChromiumPage]()
    private var recording: UInt32?

    private init(_ bridge: Bridge, _ pipe: SSHPipe) {
        self.bridge = bridge
        self.pipe = pipe
    }

    public static func connect(ssh: SSHSession, bridge: Bridge, parent: TerminalID) async throws -> DesktopBrowser {
        guard bridge.ready, parent != 0 else { throw BridgeFailure.disconnected }
        let status = try await ssh.run(DesktopTool.browserStatus.command, limit: 64, seconds: 5)
        guard status == Data("available\n".utf8) else { throw BridgeFailure.incompatible }
        let directory = "/tmp/moonship-page-" + UUID().uuidString
        let pipe = try await ssh.open(.execute(ChromiumTools.launch(directory: directory)))
        let browser = DesktopBrowser(bridge, pipe)
        do {
            _ = try await browser.packet(kind: 82, limit: 0, seconds: 6)
            try Task.checkCancellation()
            let arguments = ChromiumTools.helper(directory: directory)
            guard case .opened(let id) = try await bridge.request(.helper(parent, arguments, "", focus: false)),
                id != 0, id != parent
            else { throw BridgeFailure.malformed }
            browser.helper = id
            let proof = try await browser.packet(kind: 84, limit: 16, seconds: 12)
            guard proof == Data(String(id).utf8), bridge.ready else { throw BridgeFailure.changedKeeper }
            try Task.checkCancellation()
            _ = try? bridge.subscribe(.rename(id, "Chromium · iOS"), single: true) { _ in }
            return browser
        } catch {
            browser.close()
            throw error
        }
    }

    /// The relay exits when iOS is suspended or its connection disappears.
    /// A visible preview need not request page contents to keep it alive.
    public func keepAlive() throws {
        guard connected else { throw BridgeFailure.ended }
        if !requesting { try pipe.writeInput(Data("[\"awake\"]\n".utf8)) }
    }

    public func close() {
        pipe.close()
        if let helper, bridge.ready {
            // If another Helper was opened under this one, preserve both.
            _ = try? bridge.subscribe(.close(helper, []), single: true) { _ in }
        }
        helper = nil
        pages.removeAll()
        recording = nil
    }

    /// One request at a time. Losing a response ends this session.
    /// Never retry navigation or input after a timeout.
    private func packet(kind: UInt8, limit: Int, seconds: Int64) async throws -> Data {
        let timer = pipe.expire(after: seconds)
        defer { timer.cancel() }
        var buffer = Data()
        var stderr = Data()
        var size: Int?
        for try await event in pipe.output {
            try Task.checkCancellation()
            switch event {
            case .bytes(let data):
                guard buffer.count + data.count <= max(limit, 8192) + 5 else { throw BridgeFailure.overflow }
                buffer.append(data)
                if buffer.count >= 5, size == nil {
                    guard buffer[0] == kind || buffer[0] == 69 else { throw BridgeFailure.malformed }
                    let count = buffer[1...4].reduce(0) { $0 << 8 | Int($1) }
                    guard count <= (buffer[0] == 69 ? 8192 : limit) else { throw BridgeFailure.overflow }
                    size = count
                }
                if let size, buffer.count >= size + 5 {
                    guard buffer.count == size + 5 else { throw BridgeFailure.malformed }
                    let data = Data(buffer.dropFirst(5))
                    if buffer[0] == 69 {
                        throw BridgeFailure.remote(
                            String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines))
                    }
                    return data
                }
            case .stderr(let bytes):
                stderr.append(bytes.prefix(max(0, 1024 - stderr.count)))
            case .status: break
            }
        }
        if !stderr.isEmpty { throw BridgeFailure.remote(String(decoding: stderr, as: UTF8.self)) }
        throw BridgeFailure.ended
    }

    private func run(_ args: [String], page: ChromiumPage? = nil, limit: Int = 4 << 20) async throws -> Data {
        guard connected else { throw BridgeFailure.disconnected }
        guard !requesting else {
            throw BridgeFailure.remote(String(localized: "Wait for the current page action to finish."))
        }
        var command = args
        if let page {
            guard pages.contains(where: { page.matches($0) }) else {
                throw BridgeFailure.remote(String(localized: "Refresh the desktop tabs first."))
            }
            command.insert(String(page.id), at: 1)
        }
        try Task.checkCancellation()
        requesting = true
        defer { requesting = false }
        do {
            var request = try JSONEncoder().encode(command)
            request.append(10)
            try await pipe.send(request)
            return try await packet(kind: 68, limit: limit, seconds: 48)
        } catch BridgeFailure.remote(let message) where pipe.active {
            throw BridgeFailure.remote(message)
        } catch {
            close()
            throw error
        }
    }

    public func list() async throws -> [ChromiumPage] {
        let data = try await run(["list"])
        let rows = try JSONDecoder().decode([ChromiumPage].self, from: data)
        guard !rows.contains(where: { $0.id == 0 || $0.terminal == 0 }), Set(rows.map(\.id)).count == rows.count
        else { throw BridgeFailure.malformed }
        pages = rows
        return rows
    }

    public func capture(_ page: ChromiumPage, full: Bool = false) async throws -> Data {
        let data = try await run([full ? "fullpage" : "screenshot"], page: page, limit: 32 << 20)
        guard data.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]) else { throw BridgeFailure.malformed }
        return data
    }

    public func inspect(_ page: ChromiumPage, _ report: ChromiumReport) async throws -> Data {
        let bytes = try await run([report.rawValue], page: page)
        // Chromium wraps rendered text in a JSON string. Preserve line
        // breaks, quoted filenames and slashes when displaying or copying it.
        if report == .text, let text = try? JSONDecoder().decode(String.self, from: bytes) {
            return Data(text.utf8)
        }
        return bytes
    }

    public func snapshot(_ page: ChromiumPage) async throws -> [ChromiumNode] {
        let data = try await run(["snapshot"], page: page)
        return try JSONDecoder().decode([ChromiumNode].self, from: data)
    }

    public func perform(_ action: ChromiumAction, on page: ChromiumPage) async throws {
        let command = try action.arguments
        // The desktop user or an agent can navigate between frames.
        // Reject stale operations before submitting the action once.
        let changed = BridgeFailure.remote(
            String(localized: "This tab changed on the computer. Refresh and try again."))
        guard let current = try await list().first(where: { page.matches($0) }) else { throw changed }
        switch action {
        case .click(let node), .hover(let node), .replace(let node, _):
            // Name, role, read-only state and checked state can change
            // even on the same page with the same node number.
            guard try await snapshot(current).contains(node) else { throw changed }
        case .startRecording:
            guard current.visible, !current.recording, recording == nil else { throw changed }
        default: break
        }
        _ = try await run(command, page: page)
        if case .startRecording = action { recording = page.id }
    }

    public func stopRecording(_ page: ChromiumPage) async throws -> Data {
        guard recording == page.id else { throw BridgeFailure.malformed }
        defer { recording = nil }
        let data = try await run(["record", "stop"], page: page, limit: 32 << 20)
        guard data.count > 8, data[4..<8] == Data("ftyp".utf8) else { throw BridgeFailure.malformed }
        return data
    }
}
