import AppKit
import CoreImage.CIFilterBuiltins
import MoonshipLink
import SwiftUI

struct DirectWindow: View {
    var console: HostConsole

    var body: some View {
        if let pairing = console.pairing {
            PairPhone(console: console, pairing: pairing)
        } else {
            HostSettings(console: console)
        }
    }
}

private struct PairPhone: View {
    var console: HostConsole
    var pairing: HostPairing
    @State private var image: CGImage?
    @State private var copied = false
    private var artwork: LinkInvitation? {
        if case .scan(let invitation) = pairing.phase { return invitation }
        return nil
    }

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 16) {
                    switch pairing.phase {
                    case .idle, .preparing, .authorizing:
                        ProgressView().padding(.top, 100)
                        if pairing.phase == .authorizing { Text("Connecting…") } else { Text("Preparing your code…") }
                    case .scan(let invitation):
                        Text("Connect phone").font(.title.bold())
                        Text("In Moonship on your phone, choose Scan pairing code.")
                            .foregroundStyle(.secondary)
                        if let image {
                            Image(decorative: image, scale: 1).interpolation(.none)
                                .resizable().aspectRatio(1, contentMode: .fit)
                                .padding(22).background(.white, in: RoundedRectangle(cornerRadius: 16))
                                .frame(width: 292, height: 292)
                                .overlay(RoundedRectangle(cornerRadius: 16).stroke(.quaternary))
                                .accessibilityLabel("Scan pairing code")
                        } else {
                            ProgressView().frame(width: 292, height: 292)
                        }
                        if console.networks.count > 1 {
                            Picker(
                                "Connect over",
                                selection: Binding(
                                    get: { invitation.host }, set: { console.beginPairing(on: $0) })
                            ) {
                                ForEach(console.networks, id: \.self) { host in
                                    Text(verbatim: console.networkName(host) + "   ·   " + host).tag(host)
                                }
                            }.fixedSize().accessibilityIdentifier("direct-network")
                        } else {
                            Text(verbatim: console.networkName(invitation.host) + "   ·   " + invitation.host)
                        }
                        if let alternate = invitation.alternate {
                            Text("Backup address · \(alternate)").foregroundStyle(.secondary)
                        }
                        Label {
                            Text(
                                timerInterval: Date(
                                    timeIntervalSince1970: TimeInterval(invitation.expires) - 120)...Date(
                                        timeIntervalSince1970: TimeInterval(invitation.expires)), countsDown: true
                            )
                            .monospacedDigit().frame(width: 42)
                        } icon: {
                            Image(systemName: "timer")
                        }.foregroundStyle(.secondary)
                        Text("You’ll confirm a matching code here before allowing terminal access.")
                            .foregroundStyle(.secondary).frame(maxWidth: 340)
                    case .confirm(let code):
                        Image(systemName: "lock.shield").symbolRenderingMode(.hierarchical)
                            .font(.system(size: 60)).foregroundStyle(.tint).padding(.top, 48)
                        Text("Do these codes match?").font(.title.bold())
                        Text(verbatim: code.prefix(3) + " " + code.suffix(3))
                            .font(.system(size: 44, weight: .semibold, design: .rounded)).monospacedDigit()
                            .accessibilityIdentifier("pair-code").padding(.vertical, 12)
                        Text("Only approve if you see this code on your own phone.")
                            .font(.headline).frame(maxWidth: 340)
                        Text(
                            "This device can open terminals as you for up to 90 days. You can revoke access at any time."
                        )
                        .foregroundStyle(.secondary).frame(maxWidth: 342)
                        Button("Allow terminal access") { pairing.approve(code: code) }
                            .buttonStyle(.borderedProminent).controlSize(.large).padding(.top, 8)
                            .accessibilityIdentifier("approve-pairing")
                    case .paired:
                        Image(systemName: "checkmark.circle.fill").font(.system(size: 62))
                            .foregroundStyle(.green).padding(.top, 112)
                        Text("Phone connected").font(.title.bold())
                        Text("Direct is ready. You can close this window.")
                            .foregroundStyle(.secondary)
                    case .failed, .expired:
                        Image(systemName: "qrcode").font(.system(size: 56)).padding(.top, 92)
                        if pairing.phase == .expired {
                            Text("This code has expired").font(.title.bold())
                        } else {
                            Text("Couldn’t pair this device").font(.title.bold())
                        }
                        Text("Check that both devices are on the same network and scan a fresh code.")
                            .foregroundStyle(.secondary).frame(maxWidth: 312)
                        Button("New code") { console.beginPairing(on: console.preferredNetwork) }
                            .controlSize(.large).buttonStyle(.borderedProminent)
                    }
                }
                .frame(maxWidth: .infinity).padding(24).multilineTextAlignment(.center)
            }
            Divider()
            HStack {
                if case .scan(let invitation) = pairing.phase {
                    Button(copied ? "Copied" : "Copy code") {
                        guard let data = try? invitation.encoded else { return }
                        let board = NSPasteboard.general
                        board.clearContents()
                        copied = board.setString(String(decoding: data, as: UTF8.self), forType: .string)
                    }
                    Button("New code") { console.beginPairing(on: console.preferredNetwork) }
                }
                Spacer()
                Button(pairing.phase == .paired ? "Done" : "Cancel") {
                    console.endPairing()
                    console.refresh()
                }.keyboardShortcut(.cancelAction)
            }.padding(14)
        }
        .frame(minWidth: 438, minHeight: 472)
        .onChange(of: artwork, initial: true) {
            image = nil
            copied = false
            guard let invitation = artwork, let data = try? invitation.encoded else { return }
            let filter = CIFilter.qrCodeGenerator()
            filter.message = data
            filter.correctionLevel = "M"
            guard let output = filter.outputImage else { return }
            image = CIContext().createCGImage(output, from: output.extent)
        }
    }
}
