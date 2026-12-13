import Foundation
import MoonshipBridge

extension Computer {
    func syncShells() {
        guard profile.mode != .moonship else { return }
        layout = shells.sidebar
        let ids = layout.ordered
        for (id, terminal) in terminals where shells.targets[id] == nil {
            terminal.browser.reset()
            terminal.detach()
            terminals[id] = nil
            facts[id] = nil
        }
        for id in ids {
            guard let target = shells.targets[id] else { continue }
            if terminals[id] == nil { terminals[id] = Terminal(id: id, host: self) }
            var status = facts[id] ?? Facts(id: id)
            status.name = target.label.isEmpty && target.program == nil && profile.usesMosh ? "Mosh" : target.title
            status.program = target.program?.title ?? (profile.usesMosh ? "Mosh" : "SSH")
            facts[id] = status
            terminals[id]?.menuName = status.displayName
        }
        if !ids.contains(selected ?? 0) { selected = ids.first }
        profile.remote = shells.resumable
        profile.selected = selected
        changed?()
        reconcile()
    }

    func changeShell(_ request: Request) {
        shells.edit(request)
        syncShells()
    }

    func newShell(_ target: ShellLayout.Target, create: Bool, beside: TerminalID? = nil, side: Side? = nil) {
        guard canInteract, profile.mode != .moonship else { return }
        if let existing = shells.duplicate(target) {
            select(existing)
            if terminals[existing]?.rawPipe == nil { startShell(existing, create: create) }
            return
        }
        guard shells.targets.count < 32 else {
            notice = String(localized: "Close an SSH tab before opening another one.")
            return
        }
        let id = shells.add(target, beside: beside, side: side)
        syncShells()
        if beside != nil { zoomed = false }
        select(id)
        startShell(id, create: create)
    }

    func startShell(_ id: TerminalID, create: Bool) {
        guard canInteract, let session = ssh, let t = terminals[id], let target = shells.targets[id] else { return }
        t.detach()
        t.shellIssue = nil
        facts[id]?.exitStatus = nil
        let roaming = profile.usesMosh
        t.shellReader = Task { [weak self, weak t] in
            do {
                let command = try target.program?.attach(target.session, create: create)
                let columns = t?.grid?.columns ?? 80
                let rows = t?.grid?.rows ?? 24
                let pipe: any TerminalPipe
                if roaming {
                    pipe = try await MoshPipe.open(
                        on: session, command: command, columns: Int(columns), rows: Int(rows))
                } else {
                    pipe = try await session.open(.terminal(command: command, columns: Int(columns), rows: Int(rows)))
                }
                defer { pipe.close() }
                guard let t, !Task.isCancelled, self?.ssh === session else { return }
                t.rawPipe = pipe
                t.roaming?.setBackground(self?.inBackground == true)
                let fresh = Screen(columns, rows)
                fresh.keepHistory()
                var code: Int?
                for try await message in pipe.output {
                    guard !Task.isCancelled, roaming || self?.ssh === session, t.rawPipe === pipe else { return }
                    switch message {
                    case .bytes(let bytes), .stderr(let bytes):
                        if !t.ready {
                            t.bottom()
                            t.live = fresh
                            t.ready = true
                            self?.receivedGrid(id)
                            t.restoreSize()
                        }
                        t.ingest(.output(bytes))
                    case .status(let status): code = status
                    }
                }
                guard !Task.isCancelled, roaming || self?.ssh === session, t.rawPipe === pipe else { return }
                if let code { self?.facts[id]?.exitStatus = Int32(clamping: code) }
                if let code, code != 0 {
                    t.shellIssue = String(localized: "The program exited with code \(code).")
                } else {
                    t.shellIssue =
                        target.program == nil
                        ? String(localized: "This shell ended.") : String(localized: "Session detached.")
                }
            } catch {
                guard !Task.isCancelled, roaming || self?.ssh === session else { return }
                t?.shellIssue = error.localizedDescription
            }
            t?.rawPipe = nil
            t?.shellReader = nil
            t?.ready = false
        }
    }

    func openDefault(in folder: String = "") {
        if profile.mode == .moonship {
            open(.open([], folder))
        } else {
            newShell(.init(program: nil, session: ""), create: true)
        }
    }
}
