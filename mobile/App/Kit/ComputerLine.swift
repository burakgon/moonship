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
        NetLine(host, name: fleet.computerName(host), id: id) {
            if stays { fleet.reconnect(host) } else { fleet.connect(host) }
        }
    }
}

extension NetLine {
    /// How a computer that is not reached stands, and the way on from there:
    /// in the same words wherever it is said. Where several computers are
    /// listed they name the one they are about (`named`); elsewhere the page
    /// has. What stopped one is told by its own page, which the way on opens.
    /// One that is reached is looked at again, as the app comes back.
    @MainActor init(
        _ host: Computer, name: String, named: Bool = false, id: String, connect: @escaping () -> Void
    ) {
        let need = ComputerStand(host).need
        let (state, text): (State, Text) =
            switch need {
            case .nothing: (.dialing, Text("Connecting to \(name)"))
            case .connect: (.offline, Text("\(name) is not connected"))
            case .signIn: (.needsYou, named ? Text("\(name) needs a sign-in") : Text("Sign-in needed"))
            case .verify: (.needsYou, named ? Text("\(name) is not verified") : Text("Not verified"))
            case .review: (.needsYou, named ? Text("Moonship restarted on \(name)") : Text("Moonship restarted"))
            }
        self.init(state, text: text, actionTitle: need.title.map { Text($0) }, actionID: id, action: connect)
    }
}
