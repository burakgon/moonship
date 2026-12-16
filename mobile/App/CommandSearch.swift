import MoonshipBridge
import MoonshipLink
import SwiftUI

struct CommandSearch {
    private let query: String
    private let terms: [String]

    init(_ text: String) {
        query = Self.normalize(text.trimmingCharacters(in: .whitespacesAndNewlines))
        terms = query.split(whereSeparator: \.isWhitespace).map(String.init)
    }
    static func normalize(_ text: String) -> String {
        text.folding(
            options: [.diacriticInsensitive, .widthInsensitive, .caseInsensitive],
            locale: Locale(identifier: "en_US_POSIX")
        )
        .replacingOccurrences(of: "ı", with: "i")
    }

    func score(_ title: String, _ extra: String = "") -> Int? {
        guard !terms.isEmpty else { return 0 }
        let label = Self.normalize(title)
        if label == query { return 0 }
        if label.hasPrefix(query) { return 1 }
        if label.contains(query) { return 2 }
        let tokens = label + " " + Self.normalize(extra)
        if terms.allSatisfy({ tokens.contains($0) }) { return 3 }
        return nil
    }

    var isEmpty: Bool { terms.isEmpty }

    func matches(_ profile: Profile, status: String = "") -> Bool {
        guard !isEmpty else { return true }
        // Only the display name, visible account (including a nonstandard
        // port), terminal mode and public status belong in the index.
        let label = Self.normalize(profile.name + " " + profile.accountLabel + " " + profile.mode.rawValue)
        let words = Self.normalize(status).split(separator: " ")
        return terms.allSatisfy { term in label.contains(term) || words.contains { $0 == term } }
    }

    @MainActor func matches(_ host: Computer) -> Bool {
        // Whole status words keep "connected" from matching "disconnected".
        // Never index identity prompts, failure details or hidden routes.
        let state: String =
            switch host.state {
            case .online: "online connected bağlı çevrimiçi"
            case .idle: "offline disconnected bağlantı kesildi çevrimdışı"
            case .dialing: "connecting bağlanıyor"
            case .suspended: "offline çevrimdışı"
            case .verify: "verify identity kimliği doğrula"
            case .login: "sign in giriş yap"
            case .stopped: "stopped durduruldu"
            case .replaced: "review terminals terminalleri incele"
            }
        return matches(host.profile, status: state)
    }

    func matches(_ profile: Profile, localPort: Int, remotePort: Int, context: String = "") -> Bool {
        guard !isEmpty else { return true }
        let label = Self.normalize(
            "\(profile.name) \(profile.accountLabel) 127.0.0.1:\(localPort) \(remotePort) \(context)")
        return terms.allSatisfy { term in
            if let colon = term.firstIndex(of: ":") {
                let number = term[term.index(after: colon)...]
                switch term[..<colon] {
                case "local", "yerel": return String(localPort).hasPrefix(number)
                case "remote", "uzak": return String(remotePort).hasPrefix(number)
                default: break
                }
            }
            return label.contains(term)
        }
    }

    func matches(_ computer: TailComputer) -> Bool {
        isEmpty
            || score(computer.name, [computer.address, computer.system, computer.dns ?? ""].joined(separator: " "))
                != nil
    }

    func matches(_ server: DevelopmentServer, on computer: String) -> Bool {
        isEmpty || score(server.runtime, server.endpoint + " " + computer) != nil
    }

    // Match only the sidebar metadata already on this device. No transcript,
    // input buffer or remote request is needed to find a waiting agent.
    @MainActor func score(_ facts: Facts, on host: Computer, title: String? = nil) -> Int? {
        guard !isEmpty else { return 0 }
        let number = String(facts.id)
        for term in terms where term.hasPrefix("#") && term.count > 1 && term.dropFirst().allSatisfy(\.isNumber) {
            guard term.dropFirst() == number else { return nil }
        }
        let status: String
        if !host.online {
            status = "offline disconnected çevrimdışı bağlantı kesildi"
        } else if facts.exitStatus != nil {
            status = "exited stopped sonlandı durdu"
        } else {
            status =
                switch facts.attentionStatus {
                case "blocked": "blocked waiting attention yanıtını bekliyor"
                case "working": "working running çalışıyor"
                case "done": "done finished completed bitti tamamlandı"
                case "error": "error failed attention hata başarısız"
                case "idle": "idle boşta"
                default: facts.status
                }
        }
        let unread = host.layout.unseen.contains(facts.id) ? "unread okunmamış" : ""
        let pinned = host.layout.pins.contains(facts.id) ? "pinned sabitlenmiş" : ""
        let reason: String =
            switch facts.attentionKind {
            case "question": "question reply soru yanıt"
            case "permission": "permission approval izin onay"
            case "auth": "auth sign in giriş"
            default: facts.kind
            }
        // A shared parent like ~/Developer shouldn't match every terminal
        // when looking for "dev". A slash opts into matching the full path.
        let folder = query.contains("/") ? facts.folder : (facts.folder as NSString).lastPathComponent
        let row = host.projects.row(for: facts.id)
        let details = [
            host.profile.name, "#" + number, folder, facts.app, facts.program, facts.message,
            status, host.online && facts.exitStatus == nil && facts.attentionStatus == "blocked" ? reason : "", unread,
            pinned, row?.project ?? "", row?.branch ?? "", title == nil ? "" : facts.displayName,
        ]
        return score(title ?? facts.displayName, details.joined(separator: " "))
    }

    static func next(_ index: Int, by delta: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        if abs(delta) == 1 { return (index + delta + count) % count }
        return min(count - 1, max(0, index + delta))
    }
}

extension WorkspaceKey {
    var paletteSymbol: String {
        switch shortcut {
        case "⌘P": "square.grid.2x2"
        case "⇧⌘A": "waveform.path"
        case "⌥⌘I": "tray"
        case "⇧⌘K": "laptopcomputer"
        case "⌘,": "gearshape"
        case "⌃⌘S": "sidebar.left"
        case "⌘T": "plus.rectangle"
        case "⌘W": "xmark"
        case "⇧⌘E": "square.and.pencil"
        case "⇧⌘B", "⌥⌘B": "globe"
        case "⌘O": "folder"
        case "⇧⌘O": "doc.text.magnifyingglass"
        case "⇧⌘G": "arrow.triangle.branch"
        case "⌘J": "bubble.left.and.bubble.right"
        case "⇧⌘J": "hand.raised"
        case "⌘F": "magnifyingglass"
        case "⌘↑": "arrow.up.to.line"
        case "⌘↓": "arrow.down.to.line"
        case "⌥⇧⌘↑": "chevron.up.2"
        case "⌥⇧⌘↓": "chevron.down.2"
        case "⇧⌘↑": "chevron.up"
        case "⇧⌘↓": "chevron.down"
        case "⇧⌘C": "text.cursor"
        case "⌘D", "⌥⌘D", "⌃⌘D": "rectangle.split.2x1"
        case "⌥⌘←", "⌃⌥⌘←": "arrow.left.square"
        case "⌥⌘→", "⌃⌥⌘→": "arrow.right.square"
        case "⌥⌘↑", "⌃⌥⌘↑": "arrow.up.square"
        case "⌥⌘↓", "⌃⌥⌘↓": "arrow.down.square"
        case "⇧⌘D", "⌥⇧⌘D": "rectangle.split.1x2"
        case "⌘=", "⌘-", "⌘0": "textformat.size"
        case "⌃⌘=": "equal"
        case "⇧⌘↩": "arrow.up.left.and.arrow.down.right"
        case "⌃⌘↑", "⌃⌘↓", "⌃⌘←", "⌃⌘→": "arrow.up.and.down.and.arrow.left.and.right"
        default: "rectangle.stack"
        }
    }

    var keywords: String {
        switch shortcut {
        case "⇧⌘J": "next waiting agent question sıradaki asistan soru"
        case "⌥⌘I": "agent inbox questions tasks replies results ajan gelen kutusu görev yanıt soru"
        case "⌘D": "split pane right bolme sag"
        case "⌃⌘D": "split best fit automatic otomatik böl"
        case "⌥⌘D": "split pane left bolme sol"
        case "⇧⌘D": "split pane down below bolme alt asagi"
        case "⌥⇧⌘D": "split pane up above bolme ust yukari"
        case "⇧⌘B": "browser preview web tarayici"
        case "⌘P": "overview search session switch terminal tabs sekmeler genel bakış oturum"
        case "⌘↑": "scrollback history top start başa geçmiş"
        case "⌘↓": "scrollback bottom end sona canlı"
        case "⇧⌘↑", "⇧⌘↓": "scrollback history page geçmiş sayfa"
        case "⌥⇧⌘↑", "⌥⇧⌘↓": "prompt shell OSC 133 history komut istemi geçmiş"
        case "⇧⌘G": "git diff stage"
        case "⌘O": "sftp file"
        case "⇧⌘O": "open project file quick find line source code edit search dosya proje satır kod düzenle"
        case "⌘,": "preferences font theme appearance renk"
        default: ""
        }
    }
}

@MainActor
struct CommandResult: Identifiable {
    let id: String
    let title: String
    let symbol: String
    let detail: String
    let shortcut: String
    let score: Int
    let action: @MainActor () -> Void
}

extension Fleet {
    func results(_ search: String) -> [CommandResult] {
        guard !locked, started, notice == nil, current?.notice == nil, case .commands = panel else { return [] }
        let query = CommandSearch(search)
        var items = [CommandResult]()
        func item(
            _ id: String, _ title: String, _ symbol: String, _ keywords: String = "", detail: String = "",
            shortcut: String = "",
            action: @escaping @MainActor () -> Void
        ) {
            guard let score = query.score(title, keywords + " " + detail + " " + shortcut) else { return }
            items.append(
                .init(
                    id: id, title: title, symbol: symbol, detail: detail, shortcut: shortcut, score: score,
                    action: action))
        }

        let keys = workspaceKeys(forPalette: true)
        func key(_ binding: WorkspaceKey) {
            item(
                "binding-" + binding.shortcut, binding.title, binding.paletteSymbol, binding.keywords,
                shortcut: binding.shortcut, action: binding.action)
        }
        let first = ["⌘P", "⇧⌘A"]
        for binding in keys where first.contains(binding.shortcut) { key(binding) }
        if canStartWorkspace {
            item(
                "new-workspace", String(localized: "New workspace"), "plus",
                "start task branch project agent yeni iş görev dal proje ajan başlat"
            ) { self.startWorkspace() }
        }
        if let host = current, host.canInteract {
            item(
                "forward", String(localized: "Port forwarding"), "point.3.connected.trianglepath.dotted",
                "ssh tunnel tünel"
            ) {
                self.panel = .forwards(host.id)
            }
            item(
                "usage", String(localized: "Agent usage"), "chart.bar.xaxis",
                "codex claude token limits quota kota jeton"
            ) {
                self.panel = .usage(host.id)
            }
            item(
                "saved-chats", String(localized: "Saved chats"), "clock.arrow.circlepath",
                "codex claude opencode pi conversations resume messages geçmiş sohbet konuşmalar"
            ) {
                self.panel = .savedChats(host.id)
            }
            if host.profile.mode == .moonship {
                item(
                    "board", String(localized: "Workspace board"), "rectangle.split.3x1",
                    "kanban board projects workspaces projeler çalışma alanı pano"
                ) { self.panel = .board(host.id) }
                item(
                    "github", String(localized: "GitHub tasks"), "checklist",
                    "issues pull requests pr gh görevler"
                ) { self.panel = .githubTasks(host.id) }
                item(
                    "bots", String(localized: "Bots"), "cpu",
                    "bot agents ask tasks schedules automation ajanlar zamanlama"
                ) { self.panel = .bots(host.id) }
                item("project-add", String(localized: "Add project"), "folder.badge.plus", "folder klasör") {
                    self.panel = .addProject(host.id)
                }
                if let terminal = host.selectedTerminal {
                    item(
                        "agent-tab", String(localized: "New agent tab"), "plus.bubble",
                        "interactive agent tab tools mcp claude codex opencode pi ajan araçları yeni sekme"
                    ) {
                        self.panel = .agentTab(host.id, terminal.id)
                    }
                }
                item(
                    "agent-setup", String(localized: "Set up agents"), "puzzlepiece.extension",
                    "skill setup hooks integration assistant asistan"
                ) {
                    self.panel = .agentSetup(host.id)
                }
                item("run", String(localized: "Run a program"), "play", "start process command") {
                    self.panel = .open(host.id)
                }
            }
        }
        let candidates = computers.filter(\.canInspectServices)
        if !candidates.isEmpty {
            item(
                "servers", String(localized: "Find development servers"), "server.rack",
                "open development server localhost vite python node preview sunucu web"
            ) {
                self.panel = .servers(candidates.filter { $0.canInspectServices }.map(\.id))
            }
        }
        if computers.contains(where: \.hasForwardedPorts) {
            item(
                "forwarded-ports", String(localized: "Forwarded ports"), "point.3.connected.trianglepath.dotted",
                "manage close port forward tunnel tunnels browser previews yönlendirme tünel portları kapat tarayıcı önizleme"
            ) {
                self.panel = .forwardedPorts
            }
        }
        if let host = current, let terminal = currentTerminal {
            let id = terminal.id
            item("select-grid", String(localized: "Select visible text"), "text.cursor", "select all seç ekran") {
                terminal.selectVisibleText()
            }
            item(
                "remote-desktop", String(localized: "Remote desktop"), "display",
                "openscreens mac rdp vnc uzak masaüstü ekran"
            ) { self.panel = .desktop(host.id) }
            item("copy-id", String(localized: "Copy terminal ID"), "number", "block kimlik") {
                UIPasteboard.general.string = String(id)
            }
            item("history", String(localized: "History"), "clock", "scrollback") { self.panel = .history(host.id, id) }
            if host.canInteract {
                item("rename", String(localized: "Rename"), "pencil") { self.panel = .rename(host.id, id) }
                let pinned = host.layout.pins.contains(id)
                item(
                    "pin", pinned ? String(localized: "Unpin") : String(localized: "Pin"), pinned ? "pin.slash" : "pin"
                ) {
                    host.perform(.pin(id, !pinned))
                }
                if host.layout.rows.contains(where: { $0.ids.count > 1 && $0.ids.contains(id) }) {
                    item("tab", String(localized: "Make tab"), "rectangle.portrait.on.rectangle.portrait") {
                        host.perform(.tab(id, 0))
                    }
                }
                if host.profile.mode == .moonship {
                    if host.profile.route == nil {
                        item(
                            "live-screens", String(localized: "Live screens"), "rectangle.on.rectangle",
                            "mac remote control simulator ekran tarayıcı"
                        ) {
                            self.panel = .live(host.id, nil)
                        }
                    }
                    item(
                        "desktop-tabs", String(localized: "Desktop tabs"), "display",
                        "chromium browser masaüstü tarayıcı"
                    ) {
                        self.panel = .desktopTabs(host.id, id)
                    }
                }
                item("simulators", String(localized: "Simulators"), "iphone", "ios android emulator preview tablet duo")
                {
                    self.panel = .simulators(host.id)
                }
            }
            if terminal.canType {
                item(
                    "keyboard",
                    terminal.keyboard ? String(localized: "Hide keyboard") : String(localized: "Show keyboard"),
                    "keyboard"
                ) {
                    terminal.keyboard.toggle()
                }
                item("draw", String(localized: "Draw shortcut"), "scribble", "gesture") { terminal.drawing = true }
                if showsDetail, !terminal.drawing, !terminal.isFinding {
                    for value in Preferences.shared.shortcuts where value.valid {
                        let key =
                            value.conflicts(in: Preferences.shared.shortcuts) ? "" : value.digit.map(Shortcut.key) ?? ""
                        item(
                            "macro-" + value.id.uuidString, value.label, "keyboard", "shortcut keys snippet kısayol",
                            detail: String(localized: "Review shortcut"), shortcut: key
                        ) {
                            self.trigger(value, on: terminal, fromKey: false)
                        }
                    }
                }
            }
            for instruction in Browser.Instruction.available(in: terminal.browser) {
                item("browser-" + instruction.rawValue, instruction.title, instruction.symbol, instruction.keywords) {
                    terminal.browser.instruction = instruction
                    self.panel = .browser(host.id)
                }
            }
        }
        for binding in keys where !first.contains(binding.shortcut) { key(binding) }
        item(
            "key-bar", String(localized: "Key bar"), "keyboard.badge.ellipsis",
            "navigation arrow pad keyboard joystick tuş klavye"
        ) {
            self.panel = .keyBar
        }
        item("shortcuts", String(localized: "Custom shortcuts"), "keyboard", "keys snippets") {
            self.panel = .shortcuts
        }
        item("new-host", String(localized: "Add computer"), "plus") { self.panel = .computer(nil) }
        item(
            "discovery", String(localized: "Find computers"), "dot.radiowaves.left.and.right",
            "local network bonjour tailscale nearby discover bilgisayar bul yerel ağ"
        ) { self.panel = .discover }
        item("pair", String(localized: "Scan pairing code"), "qrcode.viewfinder", "qr code pair scan connect eşle tara")
        { self.panel = .pairing }
        item(
            "diagnostics", String(localized: "Diagnostics"), "chart.xyaxis.line",
            "debug version report latency speed ping"
        ) { self.panel = .diagnostics }
        item("version", String(localized: "Copy version"), "doc.on.doc") {
            UIPasteboard.general.string = Diagnostics.version
        }
        let preferences = Preferences.shared
        let options = ["System"] + preferences.themes.map(\.name)
        for (index, name) in options.enumerated() where name != preferences.choice {
            let label = name == "System" ? String(localized: "System") : name
            let extra =
                index == 2
                ? "light day white açık gündüz" : index == 0 ? "automatic follow sistem" : "dark night black koyu gece"
            item(
                "theme-\(index)", String(localized: "Use theme • \(label)"), "paintpalette",
                "appearance theme renk tema " + extra
            ) {
                preferences.choice = name
            }
        }
        for host in computers {
            for id in host.layout.ordered {
                let facts = host.facts[id] ?? Facts(id: id)
                let detail = host.profile.name + " · #" + String(id)
                let title = mailbox.title(on: host, for: facts)
                if let target = host.terminals[id], let score = query.score(facts, on: host, title: title) {
                    let connection = host.connectionID
                    let online = host.online
                    let context = [detail, host.online ? facts.subtitle : String(localized: "Offline")]
                        .joined(separator: " · ")
                    items.append(
                        .init(
                            id: "terminal-\(host.id)-\(connection)-\(id)", title: title,
                            symbol: facts.glyph, detail: context, shortcut: "", score: score
                        ) {
                            guard self.started, !self.finished, !self.locked, !self.suspended,
                                self.computers.contains(where: { $0 === host }),
                                host.connectionID == connection, host.online == online, host.terminals[id] === target
                            else { return }
                            self.select(host, id)
                        })
                }
                for page in host.terminals[id]?.browser.pages ?? [] {
                    item(
                        "page-\(page.id)", page.label, "globe", "browser web tarayıcı " + (page.displayURL?.host ?? ""),
                        detail: detail
                    ) {
                        self.showPage(page, in: host, terminal: id)
                    }
                }
            }
        }
        return search.isEmpty ? items : items.sorted { $0.score < $1.score }
    }
}
