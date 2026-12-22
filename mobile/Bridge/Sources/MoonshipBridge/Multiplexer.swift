import Foundation

public enum Multiplexer: String, CaseIterable, Codable, Sendable, Identifiable {
    case tmux, zellij, herdr
    public var id: String { rawValue }
    public var title: String { self == .tmux ? rawValue : rawValue.capitalized }
    public static func valid(_ name: String) -> Bool {
        !name.isEmpty && name.utf8.count <= 128 && name.first != "-" && name.first != "="
            && !name.contains(where: { "/:\\.".contains($0) })
            && !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }

    // SSH uses the login shell even for exec requests. Put the actual
    // program inside sh so POSIX quoting also works for a fish login.
    private func tool(_ line: String) -> String {
        let path = #"export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin""#
        return "exec /bin/sh -c " + Shell.quote(path + "\n" + line)
    }

    public func attach(_ name: String, create: Bool) throws -> String {
        guard Self.valid(name) else { throw BridgeFailure.remote(String(localized: "Choose a valid session name.")) }
        let target = Shell.quote(name)
        switch self {
        case .tmux:
            let start = create ? "new-session -A -s " + target : "attach-session -t " + Shell.quote("=" + name)
            return tool("exec tmux -u " + start)
        case .zellij: return tool("exec zellij attach " + (create ? "--create " : "") + target)
        case .herdr: return tool("exec herdr " + (create ? "--session " : "session attach ") + target)
        }
    }

    public var list: String {
        // A computer without the program answers in these words, and they
        // are read as why there is nothing to list.
        let missing = Shell.quote(String(localized: "\(title) is not installed on the computer."))
        let there = "command -v \(rawValue) >/dev/null || { printf '%s\\n' \(missing) >&2; exit 127; }\n"
        return switch self {
        case .tmux: tool(there + "tmux -u list-sessions -F '#{session_name}' 2>/dev/null || :")
        case .zellij: tool(there + "zellij list-sessions --short --no-formatting 2>/dev/null || :")
        case .herdr: tool(there + "exec herdr session list --json")
        }
    }

    public func sessions(from data: Data) throws -> [String] {
        let names: [String]
        if self == .herdr {
            let json = try JSONSerialization.jsonObject(with: data)
            let elements = (json as? [String: Any])?["sessions"] ?? json
            guard let items = elements as? [Any] else { throw BridgeFailure.malformed }
            names = items.compactMap { value in
                if let name = value as? String { return name }
                let record = value as? [String: Any]
                return (record?["name"] ?? record?["session"]) as? String
            }
        } else {
            guard let text = String(data: data, encoding: .utf8) else { throw BridgeFailure.malformed }
            names = text.split(whereSeparator: \.isNewline).map(String.init)
        }
        return Set(names.filter(Self.valid)).sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    public struct Tab: Identifiable, Equatable, Sendable {
        public let id: String
        public let index: Int
        public let title: String
        public let active: Bool
    }

    public func tabs(_ name: String) throws -> String {
        guard Self.valid(name) else { throw BridgeFailure.malformed }
        switch self {
        case .tmux:
            return tool(
                "exec tmux -u list-windows -t " + Shell.quote("=" + name)
                    + " -F '#{window_id}:#{window_index}:#{window_active}:#{window_name}'")
        case .zellij:
            return tool("exec zellij --session " + Shell.quote(name) + " action list-tabs --state --json")
        case .herdr: return tool("exec herdr --session " + Shell.quote(name) + " tab list")
        }
    }

    public func tabs(from data: Data) throws -> [Tab] {
        let tabs = try decodeTabs(data)
        guard Set(tabs.map(\.id)).count == tabs.count else { throw BridgeFailure.malformed }
        return tabs
    }

    private func decodeTabs(_ data: Data) throws -> [Tab] {
        switch self {
        case .tmux:
            let text = String(decoding: data, as: UTF8.self)
            return try text.split(whereSeparator: \.isNewline).map { line in
                let fields = line.split(separator: ":", maxSplits: 3, omittingEmptySubsequences: false)
                guard fields.count == 4, fields[0].first == "@", let id = UInt(fields[0].dropFirst()),
                    let index = Int(fields[1])
                else { throw BridgeFailure.malformed }
                return Tab(id: String(id), index: index, title: String(fields[3]), active: fields[2] == "1")
            }
        case .zellij:
            let json = try JSONSerialization.jsonObject(with: data)
            let elements = (json as? [String: Any])?["tabs"] ?? json
            guard let items = elements as? [[String: Any]] else { throw BridgeFailure.malformed }
            return try items.enumerated().map { i, item in
                guard let title = item["name"] as? String else { throw BridgeFailure.malformed }
                let position = item["position"] as? Int ?? i
                guard position >= 0, position < Int.max else { throw BridgeFailure.malformed }
                let index = position + 1
                return Tab(
                    id: String(item["tab_id"] as? Int ?? item["id"] as? Int ?? index), index: index, title: title,
                    active: (item["active"] ?? item["is_active"]) as? Bool ?? false)
            }
        case .herdr:
            struct Response: Decodable {
                struct Result: Decodable {
                    struct Item: Decodable {
                        let tabId, label: String
                        let number: Int
                        let focused: Bool
                    }
                    let tabs: [Item]
                }
                let result: Result
            }
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            guard let response = try? decoder.decode(Response.self, from: data) else {
                throw BridgeFailure.malformed
            }
            // Tab numbers can change. Only a qualified workspace/tab ID is
            // safe to focus after another client has reordered the tabs.
            return try response.result.tabs.map { item in
                guard Self.validHerdrTab(item.tabId) else {
                    throw BridgeFailure.malformed
                }
                return Tab(id: item.tabId, index: item.number, title: item.label, active: item.focused)
            }
        }
    }

    private static func validHerdrTab(_ id: String) -> Bool {
        id.utf8.count <= 64 && id.wholeMatch(of: /w[0-9]+:t[0-9]+/) != nil
    }

    public func select(_ tab: Tab?, in name: String) throws -> String {
        guard Self.valid(name) else { throw BridgeFailure.malformed }
        switch self {
        case .tmux:
            if let tab, UInt(tab.id) == nil { throw BridgeFailure.malformed }
            let session = Shell.quote("=" + name + ":")
            return tool(
                "exec tmux -u "
                    + (tab.map { "select-window -t " + session + "@\($0.id)" } ?? "new-window -t " + session))
        case .zellij:
            let action = tab.map { "go-to-tab \($0.index)" } ?? "new-tab"
            return tool("exec zellij --session " + Shell.quote(name) + " action " + action)
        case .herdr:
            if let tab, !Self.validHerdrTab(tab.id) { throw BridgeFailure.malformed }
            let action = tab.map { "focus " + Shell.quote($0.id) } ?? "create --focus"
            return tool("exec herdr --session " + Shell.quote(name) + " tab " + action)
        }
    }
}

extension SSHSession {
    public func sessions(_ program: Multiplexer) async throws -> [String] {
        try program.sessions(from: await run(program.list, limit: 256 << 10, seconds: 6))
    }

    public func tabs(_ program: Multiplexer, in name: String) async throws -> [Multiplexer.Tab] {
        try program.tabs(from: await run(program.tabs(name), limit: 256 << 10, seconds: 6))
    }

    public func select(_ tab: Multiplexer.Tab?, program: Multiplexer, in name: String) async throws {
        _ = try await run(program.select(tab, in: name), limit: 16 << 10, seconds: 6)
    }

    public func waitUntilClosed() async {
        let (stream, completion) = AsyncStream<Void>.makeStream()
        onClose { completion.finish() }
        for await _ in stream {}
    }
}
