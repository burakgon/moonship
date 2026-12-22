import SwiftUI

/// The computer cannot be reached, with the one way on: the line over a
/// page's foot or a field. What is written waits.
struct ComputerLine: View {
    let host: Computer
    let id: String
    /// The page waits for the computer itself: it stays in front.
    var stays = false
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let name = fleet.computerName(host)
        let connect = { stays ? fleet.reconnect(host) : fleet.connect(host) }
        switch host.state {
        case .dialing: NetLine(.dialing, text: Text("Connecting to \(name)"))
        case .login:
            NetLine(
                .needsYou, text: Text("Sign-in needed"), actionTitle: Text("Sign In"), actionID: id, action: connect)
        case .verify, .replaced:
            NetLine(
                .needsYou, text: Text(host.statusLabel), actionTitle: Text("Connect"), actionID: id, action: connect)
        // Reached, and looked at again as the app comes back.
        case .online: NetLine(.dialing, text: Text("Connecting to \(name)"))
        case .stopped:
            NetLine(
                .failed, text: Text("\(name) is offline"), actionTitle: Text("Connect"), actionID: id, action: connect)
        default:
            NetLine(
                .offline, text: Text("\(name) is offline"), actionTitle: Text("Connect"), actionID: id, action: connect)
        }
    }
}
