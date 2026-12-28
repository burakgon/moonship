import SwiftUI

/// The computer cannot be reached, with the one way on: the line over a
/// page's foot or a field. What is written waits.
struct ComputerLine: View {
    let host: Computer
    let id: String
    /// The page waits for the computer itself: it stays in front.
    var stays = false
    /// Said under it, smaller.
    var note: Text?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        NetLine(host, name: fleet.computerName(host), note: note, id: id) {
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
        _ host: Computer, name: String, named: Bool = false, note: Text? = nil, id: String,
        connect: @escaping () -> Void
    ) {
        let stand = ComputerStand(host)
        // What is asked for one that waits for another is asked by that one.
        let between = stand.waits ? host.waitsFor?.profile.name : nil
        let (named, asks) = (named || between != nil, between ?? name)
        let (state, text): (State, Text) =
            switch stand.need {
            case .nothing where host.updating: (.dialing, Text("Updating Moonship on \(name)…"))
            case .nothing: (.dialing, Text("Connecting to \(name)"))
            case .connect: (.offline, Text("\(name) is not connected"))
            case .signIn: (.needsYou, named ? Text("\(asks) needs a sign-in") : Text("Sign-in needed"))
            case .again: (.needsYou, Text("\(asks) no longer knows this phone"))
            case .look: (.needsYou, Text("Another computer answers at \((host.waitsFor ?? host).otherAt ?? asks)"))
            case .verify: (.needsYou, named ? Text("Is \(asks) your computer?") : Text("Is this your computer?"))
            case .review: (.needsYou, named ? Text("Moonship restarted on \(asks)") : Text("Moonship restarted"))
            }
        self.init(
            state, text: text, note: note, actionTitle: stand.need.title.map { Text($0) }, actionID: id, action: connect)
    }
}
