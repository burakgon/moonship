import Foundation
import MoonshipBridge

/// The computers the list is of, and what it has of each.
extension Fleet {
    /// All but those the person disconnected, which are out of the list until
    /// they connect them again. A phone's only one stays: the list is of it.
    var listed: [Computer] {
        let kept = computers.filter { !$0.letGo }
        return kept.isEmpty && computers.count == 1 ? computers : kept
    }

    /// The projects of these computers with all that is in them, each by when
    /// its person last wrote there. Of several each says which it is on, but
    /// for the one the phone is connected with, through which it reaches the
    /// others; that one says it too while it does not answer.
    func drawers(of hosts: [Computer]) -> [ListDrawer] {
        let all = hosts.flatMap(drawers)
        guard hosts.count > 1 else { return all }
        let here = hosts.first { $0.profile.mode == .moonship && $0.profile.byItself }
        return all.naming(here: here.flatMap { $0.silent ? nil : $0.id })
    }

    private func drawers(of host: Computer) -> [ListDrawer] {
        let name = computerName(host)
        guard host.profile.mode == .moonship else { return [shells(of: host, called: name)] }
        if !host.hasList, let kept = KeptLists.of(host.id) { return kept.drawers(on: host.id, called: name) }
        var listing = host.listing
        listing.lost = !host.online
        // Of another computer than the one in front nothing is in front.
        if host !== current { listing.selected = nil }
        return listing.drawers(on: host.id, called: name) { host.putAway($0) }
    }

    /// A computer without Moonship stands by when it was in front last.
    private func shells(of host: Computer, called name: String) -> ListDrawer {
        let key = ListDrawer.key(host.id, "")
        let looked = list.looked(at: key)
        var drawer = ListDrawer(
            id: key, host: host.id, kind: .shells, root: "", name: name, place: name, lost: !host.online, plain: true,
            front: host.selected ?? host.layout.ordered.first, time: Wrote(wrote: 0, looked: looked))
        drawer.age = ListComputer.ago(looked, now: UInt64(max(0, Date.now.timeIntervalSince1970)))
        return drawer
    }

    /// Keeps what each computer told of its list, for when the app begins
    /// again or another window does.
    func keepLists() {
        for host in computers where host.hasTold {
            KeptLists.keep(KeptList(drawers(of: host)), of: host.id)
        }
    }

    /// The drawer of what came in front is open from now on, as if the person
    /// had written there.
    func opensDrawer(of host: Computer) {
        guard let id = host.selected, let drawer = host.drawer(of: id) else { return }
        if host.profile.mode == .moonship { list.open(drawer) } else { list.look(at: drawer) }
    }
}

extension Computer {
    /// It is connected and told its list.
    var hasTold: Bool { online && profile.mode == .moonship && projects.catalog != nil }

    /// Something of its list is known since the app began.
    var hasList: Bool {
        projects.catalog != nil || projects.failure != nil || !projects.rows.isEmpty || !projects.loose.isEmpty
    }

    /// Its list is on its way.
    var bringsList: Bool { profile.mode == .moonship && (online ? projects.awaited : coming) }

    /// The drawer of the list that a Terminal stands in: a Helper's is that of
    /// the one that opened it.
    func drawer(of id: TerminalID) -> String? {
        guard profile.mode == .moonship else { return ListDrawer.key(self.id, "") }
        var (at, seen) = (Optional(id), Set<TerminalID>())
        while let one = at, seen.insert(one).inserted {
            if let row = projects.row(for: one) {
                return ListDrawer.key(self.id, row.workspace?.root ?? row.folder)
            }
            if projects.loose(for: one) != nil { return ListDrawer.key(self.id, "") }
            if let coming = projects.coming.first(where: { $0.terminal == one }) {
                return ListDrawer.key(self.id, coming.folder)
            }
            at = layout.parents[one]
        }
        return nil
    }
}
