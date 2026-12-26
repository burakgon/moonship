import SwiftUI

/// Tailscale in the app: one press signs in, and the computers of that
/// network are reached from anywhere. Then who is signed in, how it stands,
/// and the way out.
struct TailnetPage: View {
    /// It opened over the list of that network's computers.
    var fromList = false
    @Environment(Fleet.self) private var fleet
    @State private var asks = false
    @State private var leaving = false
    @State private var untold = false

    private var tailnet: PhoneTailnet { .shared }

    var body: some View {
        let stand = tailnet.stand
        Form {
            if tailnet.signedIn {
                Section {
                    Toggle(isOn: Binding(get: { tailnet.used }, set: { tailnet.use($0) })) {
                        Text("Use Tailscale")
                        StandLine(dot: stand.dot, words: tailnet.words, ink: stand.ink)
                    }
                    .toggleStyle(GreenSwitch()).accessibilityIdentifier("tailscale-use")
                    if tailnet.used { TailnetNeed() }
                }
                Section {
                    if let account = stand.account {
                        LabeledContent("Account") { Text(verbatim: account).textSelection(.enabled) }
                    }
                    if let name = stand.name {
                        LabeledContent("This Phone") { Text(verbatim: name).textSelection(.enabled) }
                    }
                    if let address = stand.address {
                        LabeledContent("Address") { Text(verbatim: address).textSelection(.enabled) }
                    }
                }
                if stand.state == .on, !fromList {
                    Section {
                        Button {
                            fleet.addFromTailnet()
                        } label: {
                            WayRow(name: "Add a Computer from There") {}
                        }
                        .buttonStyle(.plain).accessibilityIdentifier("tailscale-add")
                    }
                }
                Section {
                    Button("Sign Out", role: .destructive) { asks = true }.disabled(leaving)
                        .accessibilityIdentifier("tailscale-sign-out")
                        .askInMiddle(
                            Text("Sign out of Tailscale?"), isPresented: $asks,
                            message: Text(
                                "This phone leaves your network. Computers that it reaches only there are not reached any more."
                            )
                        ) {
                            Button("Sign Out", role: .destructive, action: leave)
                        }
                }
            } else {
                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Reach your computers from anywhere").font(.headline)
                        Text(
                            "Moonship joins your Tailscale network by itself: this phone needs no other app and no VPN. On your computers Tailscale has to run."
                        )
                        .foregroundStyle(Ink.secondary)
                    }
                    .fixedSize(horizontal: false, vertical: true).padding(.vertical, 4)
                    if let failure = tailnet.trouble {
                        Text(verbatim: failure).font(.subheadline).foregroundStyle(Ink.failedText)
                            .accessibilityIdentifier("tailscale-failure")
                    }
                }
            }
        }
        .accessibilityIdentifier("tailscale-page")
        .pageFoot(cards: true) { if !tailnet.signedIn { TailnetSignIn(main: true) } }
        .navigationTitle(Text(verbatim: "Tailscale")).navigationBarTitleDisplayMode(.inline)
        .alert("Signed out on this phone", isPresented: $untold) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Your network could not be told. It lists this phone until you remove it there.")
        }
    }

    private func leave() {
        leaving = true
        Task {
            untold = !(await tailnet.signOut())
            leaving = false
        }
    }
}

/// The one press: it opens Tailscale's page, which closes by itself.
struct TailnetSignIn: View {
    /// The page's own action at its foot, or a button among other words.
    var main = false
    var again = false

    var body: some View {
        let tailnet = PhoneTailnet.shared
        let title: LocalizedStringKey =
            tailnet.signingIn ? "Waiting for Your Sign-In" : again ? "Sign In Again" : "Sign In to Tailscale"
        Group {
            if main {
                MainAction(title, busy: tailnet.signingIn) { tailnet.signIn() }
            } else {
                Button(title) { tailnet.signIn() }.quietWay().disabled(tailnet.signingIn)
            }
        }
        .accessibilityIdentifier("tailscale-sign-in")
    }
}

/// What a person has to do before the network lets the phone reach anything:
/// nothing at all, most of the time.
struct TailnetNeed: View {
    @State private var copied = false

    var body: some View {
        let tailnet = PhoneTailnet.shared
        switch tailnet.stand.state {
        case .approval:
            words(Text("Somebody who runs this network has to let this phone in. It connects by itself then."))
        case .locked:
            words(
                Text(
                    "This network takes a new device only with a signature. Run this on a computer that may sign, and this phone connects by itself:"
                ))
            if let command = tailnet.stand.command {
                Text(verbatim: command).font(.footnote.monospaced()).textSelection(.enabled)
                    .accessibilityIdentifier("tailscale-command")
                Button(copied ? "Copied" : "Copy Command", systemImage: copied ? "checkmark" : "doc.on.doc") {
                    UIPasteboard.general.string = command
                    copied = true
                }
                .task(id: copied) {
                    guard copied, (try? await Task.sleep(for: .seconds(2))) != nil else { return }
                    copied = false
                }
            }
        case .expired:
            words(Text("Your sign-in has run out."))
            TailnetSignIn(again: true)
            if let why = tailnet.trouble { words(Text(verbatim: why)) }
        case .failed:
            if let why = tailnet.trouble { words(Text(verbatim: why)) }
            Button("Try Again") { tailnet.signIn() }.accessibilityIdentifier("tailscale-again")
        case .off, .starting, .signIn, .on: EmptyView()
        }
    }

    private func words(_ words: Text) -> some View {
        words.font(.subheadline).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// Where a computer is not reached that has an address in a Tailscale
/// network: what the phone needs to be in it. Nothing where it is there.
struct TailnetOffer: View {
    let hosts: [String]

    var body: some View {
        let tailnet = PhoneTailnet.shared
        if tailnet.stand.state != .on, hosts.contains(where: PhoneTailnet.leads) {
            if !tailnet.signedIn {
                Text("It is in a Tailscale network, and this phone is not.")
                    .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                TailnetSignIn()
                if let failure = tailnet.trouble {
                    Text(verbatim: failure).font(.subheadline).foregroundStyle(Ink.failedText)
                }
            } else {
                TailnetAway()
            }
        }
    }
}

/// Signed in, and yet not in the network: what brings the phone there.
struct TailnetAway: View {
    var body: some View {
        let tailnet = PhoneTailnet.shared
        if tailnet.used {
            TailnetNeed()
        } else {
            Text("Tailscale is switched off here.")
                .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            Button("Use Tailscale") { tailnet.use(true) }.quietWay()
        }
    }
}

extension PhoneTailnet {
    /// How it stands, beside its name.
    var words: String {
        if signingIn { return String(localized: "Waiting for your sign-in") }
        guard signedIn else { return String(localized: "Not signed in") }
        guard used else { return String(localized: "Off") }
        return switch stand.state {
        case .on: String(localized: "On")
        case .off, .starting, .signIn: String(localized: "Connecting")
        case .approval: String(localized: "Waiting for approval")
        case .locked: String(localized: "Waiting for a signature")
        case .expired: String(localized: "Sign in again")
        case .failed: String(localized: "Not connected")
        }
    }

    /// Why it did not begin, for a person to read.
    var trouble: String? {
        if let failure { return failure }
        guard stand.state == .failed else { return nil }
        let words = String(localized: "Tailscale could not be reached.")
        return stand.why.map { words + " " + $0 } ?? words
    }
}

extension PhoneTailnet.Stand {
    /// It waits for a person.
    fileprivate var asks: Bool { [.approval, .locked, .expired].contains(state) }
    var dot: Color { state == .on ? Ink.done : asks ? Ink.waiting : Ink.tertiary }
    var ink: Color { asks ? Ink.waitingText : Ink.secondary }
}

extension Fleet {
    /// The list of that network, to choose a computer from.
    func addFromTailnet() {
        adding.tailscale = true
        panel = .add(.nearby)
    }
}
