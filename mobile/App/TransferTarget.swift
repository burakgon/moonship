import Foundation
import MoonshipBridge
import SwiftUI

// The terminal number and even the task id are local to one Keeper.
// Keep a handoff to another network distinct from replacing the computer.
struct ProjectDevice: Hashable {
    let id: UUID
    let installation: Data?
    let keeper: Data?
    let user: String

    @MainActor init(_ host: Computer) {
        id = host.id
        installation = host.profile.installation
        keeper = host.profile.keeper
        user = host.profile.endpoint.user
    }
}

struct TransferTarget: Hashable {
    let device: ProjectDevice
    let host: ObjectIdentifier
    let connection: UUID

    @MainActor init(_ value: Computer) {
        device = ProjectDevice(value)
        host = ObjectIdentifier(value)
        connection = value.connectionID
    }

    @MainActor func resolve(_ fleet: Fleet) -> Computer? {
        guard fleet.started, !fleet.locked, !fleet.finished, !fleet.suspended,
            let current = fleet.computers.first(where: { $0.id == device.id }),
            current.canInteract, current.profile.mode == .moonship,
            self == TransferTarget(current)
        else { return nil }
        return current
    }
}
