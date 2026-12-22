import Foundation
import MoonshipBridge
import SwiftUI

/// Scene restoration contains no connection details or commands. Never
/// interpret a terminal number against another incarnation of the Keeper.
struct WorkspaceTarget: Codable, Hashable {
    let window: UUID
    let computer: UUID
    let terminal: TerminalID
    let token: String

    init?(_ profile: Profile, _ id: TerminalID) {
        guard profile.mode == .moonship, let token = Destination.token(profile: profile, id: id) else { return nil }
        window = UUID()
        computer = profile.id
        terminal = id
        self.token = token
    }

    func resolves(_ profile: Profile) -> Bool {
        profile.mode == .moonship && profile.id == computer
            && Destination.token(profile: profile, id: terminal) == token
    }
}

/// Publish profile edits synchronously between scenes. Only the Keychain
/// write is debounced. Each scene owns its own connections, screens, drafts,
/// focused terminal and presentations. A dismissed scene cannot save a
/// stale list over a host removal in another window.
@MainActor @Observable
final class ProfileWindows {
    static let shared = ProfileWindows()
    private let windows = NSHashTable<Fleet>.weakObjects()
    private var membership = 0

    func attach(_ fleet: Fleet) {
        windows.add(fleet)
        membership &+= 1
    }

    func detach(_ fleet: Fleet) {
        windows.remove(fleet)
        membership &+= 1
    }

    private var scenes: [Fleet] {
        _ = membership
        return windows.allObjects.filter { !$0.finished && $0.started }
    }
    var active: Fleet? { scenes.first }
    /// The other windows that are open now.
    func others(than fleet: Fleet) -> [Fleet] { scenes.filter { $0 !== fleet } }
    var navigable: [Fleet] { scenes.filter(\.acceptsNavigation) }
    var foreground: Fleet? { scenes.first { !$0.locked && !$0.suspended } }
    func leads(_ fleet: Fleet) -> Bool {
        let candidates = scenes
        guard candidates.contains(where: { $0 === fleet }) else { return true }
        return (candidates.first { !$0.suspended && !$0.locked } ?? candidates.first) === fleet
    }

    func liveHosts(for fleet: Fleet) -> [Computer] {
        let sources = scenes
        guard sources.contains(where: { $0 === fleet }) else { return fleet.computers.filter(\.online) }
        var byID = [UUID: Computer]()
        for window in sources {
            for host in window.computers where host.online {
                if let previous = byID[host.id] {
                    if previous.inBackground != host.inBackground {
                        if host.inBackground { continue }
                    } else if (previous.connectedAt ?? .distantPast) >= (host.connectedAt ?? .distantPast) {
                        continue
                    }
                }
                byID[host.id] = host
            }
        }
        return Array(byID.values)
    }

    func publish(_ fleet: Fleet) {
        guard windows.contains(fleet), !fleet.finished else { return }
        for other in windows.allObjects where other !== fleet && other.started && !other.finished {
            other.synchronize(fleet.computers.map(\.profile))
        }
    }

    func isViewing(_ host: UUID, _ id: TerminalID) -> Bool {
        windows.allObjects.contains {
            !$0.finished && !$0.locked && !$0.suspended && $0.showsDetail && $0.current?.id == host
                && $0.current?.selected == id
        }
    }
}

extension Fleet {
    func synchronize(_ profiles: [Profile]) {
        let remaining = Set(profiles.map(\.id))
        let removed = computers.filter { !remaining.contains($0.id) }
        for host in removed { host.disconnect() }
        if !removed.isEmpty {
            computers.removeAll { !remaining.contains($0.id) }
            for host in removed {
                morePlace.leave(host.id)
                keepWords(of: host)
            }
            panel = nil
        }
        for profile in profiles {
            guard let host = computers.first(where: { $0.id == profile.id }) else {
                let host = add(profile)
                if !profile.automatic, profile.activeDirect == nil { host.state = .login }
                continue
            }
            guard host.profile != profile else { continue }
            let previous = host.profile
            let differentSession =
                previous.mode != profile.mode || previous.firstSession != profile.firstSession
                || previous.endpoint.user != profile.endpoint.user
                || (previous.keeper != nil && previous.keeper != profile.keeper)
                || (previous.installation != nil && previous.installation != profile.installation)
            let changedRoute =
                previous.endpoint != profile.endpoint || previous.route != profile.route
                || (!previous.alternate.isEmpty && previous.alternate != profile.alternate)
                || previous.direct != profile.direct
                || previous.usesMosh != profile.usesMosh
            if differentSession || changedRoute {
                panel = nil
                host.disconnect()
                if differentSession { host.clearWorkspace() }
            }
            host.profile = profile
            if previous.usesStandby != profile.usesStandby { host.reconcile() }
        }
        for host in computers {
            if case .jump(let id) = host.profile.route, removed.contains(where: { $0.id == id }) {
                host.disconnect()
                host.state = .stopped(String(localized: "Select a verified SSH jump host."))
            }
        }
        if current == nil {
            focused = nil
            // The person stays in the place they are in.
            let place = homeTab
            if let first = computers.first { show(first) }
            compactColumn = .sidebar
            homeTab = place
        }
    }
}

extension Computer {
    func clearWorkspace() {
        for terminal in terminals.values {
            terminal.browser.reset()
            terminal.detach()
            terminal.openChat?.end()
        }
        shells = ShellLayout()
        terminals = [:]
        facts = [:]
        layout = Sidebar()
        projects.forget()
        selected = nil
        zoomed = false
        fullScreen = false
        providers = []
    }
}
