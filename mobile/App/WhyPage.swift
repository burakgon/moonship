import MoonshipBridge
import SwiftUI

/// Why a computer does not connect: what was tried, what answered, and what
/// to look at on the computer. Its foot tries again.
struct WhyPage: View {
    let host: Computer
    @Environment(\.morePages) private var pages

    private var profile: Profile { host.profile }
    private var moonship: Bool { profile.mode == .moonship }
    /// It lets this phone in by its code: also where that has run out, and
    /// nothing else may be used.
    private var coded: Bool {
        profile.directAccess.map { $0.mode == .direct || $0.mode == .automatic && $0.ticket.direct } ?? false
    }

    var body: some View {
        Form {
            Section {
                tried
            } header: {
                CardTitle("What was tried")
            }
            Section {
                answer
                if profile.byItself, ComputerStand(host).unreached {
                    TailnetOffer(hosts: profile.routes.map(\.host))
                }
            } header: {
                CardTitle("What answered")
            }
            Section {
                look
            } header: {
                CardTitle("Look on the computer")
            }
        }
        .accessibilityIdentifier("why-page")
        .pageFoot(cards: true) { ComputerFoot(host: host, again: true) }
        .navigationTitle("Why Can’t I Connect?").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            // One that only another computer leads to has no address to change.
            if profile.byItself {
                PageMenu {
                    Button("Edit Computer…", systemImage: "pencil") { pages?.open(.address(host.id)) }
                        .accessibilityIdentifier("why-edit")
                }
            }
        }
    }

    @ViewBuilder private var tried: some View {
        if profile.byItself {
            address
        } else {
            LabeledContent("Connection", value: host.throughName ?? "").accessibilityIdentifier("why-through")
        }
    }

    @ViewBuilder private var address: some View {
        let endpoint = profile.endpoint
        LabeledContent("Address") {
            Text(verbatim: endpoint.host + (endpoint.port == 22 || endpoint.port == 0 ? "" : ":\(endpoint.port)"))
                .textSelection(.enabled)
        }
        LabeledContent("Connection") {
            if moonship { Text("Directly") } else { Text(verbatim: profile.mode.rawValue) }
        }
        // Where one is written, it alone is tried by the code.
        if let address = profile.activeDirect?.preferred, !address.isEmpty {
            LabeledContent("Address in Details") { Text(verbatim: address).textSelection(.enabled) }
        }
        if !profile.alternate.isEmpty {
            LabeledContent("Backup Address") { Text(verbatim: profile.alternate).textSelection(.enabled) }
        }
        LabeledContent("Account") { Text(verbatim: endpoint.user).textSelection(.enabled) }
        if coded { LabeledContent("Sign-In") { Text("By code") } }
    }

    @ViewBuilder private var answer: some View {
        if host.online {
            Label {
                Text("Connected")
            } icon: {
                Image(systemName: "checkmark.circle").foregroundStyle(Ink.done)
            }
        } else if let loss = host.keeperLoss {
            TimelineView(.periodic(from: loss.since, by: 1)) { tick in
                VStack(alignment: .leading, spacing: 6) {
                    Text("Moonship there lost touch with its background program, and reconnects.")
                    if tick.date.timeIntervalSince(loss.since) > 10 {
                        Text("If this stays, quit Moonship there and open it again: your Terminals keep running.")
                            .foregroundStyle(Ink.secondary)
                    }
                }
            }
        } else if let why = host.why {
            Text(verbatim: why).textSelection(.enabled)
        } else if ComputerStand(host).unreached {
            // Nothing came back at all.
            Text("No answer: the computer was not reached.")
        } else {
            // It was not tried, or is on its way.
            Text(verbatim: ComputerStand(host).words)
        }
    }

    @ViewBuilder private var look: some View {
        if moonship {
            point("Moonship is open, the computer is awake")
        } else {
            point("The computer is awake")
        }
        if !profile.byItself {
            if let hop = host.hop { point("\(hop.profile.name) is connected with it") }
        } else {
            point("The phone and the computer are on one network, or both on Tailscale")
            if moonship && (profile.directAccess != nil || profile.link != nil) {
                point("Settings › Computers and Phones lists this phone")
            }
            if profile.triesSSH { point("On a Mac: Remote Login is on") }
        }
    }

    private func point(_ words: LocalizedStringKey) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Image(systemName: "circle").font(.footnote).foregroundStyle(Ink.tertiary).accessibilityHidden(true)
            Text(words)
        }
        .accessibilityElement(children: .combine)
    }
}

extension Profile {
    /// Whether it is signed in to over SSH, too: not where Direct alone is
    /// used, nor where it is known by its code alone.
    var triesSSH: Bool {
        guard mode == .moonship, let directAccess else { return true }
        return directAccess.mode != .direct && (supportsDirect || !directAccess.ticket.valid)
    }
}
