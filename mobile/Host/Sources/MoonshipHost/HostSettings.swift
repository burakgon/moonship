import AppKit
import SwiftUI

struct HostSettings: View {
    @Bindable var console: HostConsole
    @State private var remove: HostStore.Member?
    @State private var more = false

    private func address(_ value: String, _ name: String, _ symbol: String) -> some View {
        Toggle(isOn: Binding(get: { console.addresses.contains(value) }, set: { console.set(value, $0) })) {
            HStack(spacing: 10) {
                Image(systemName: symbol).font(.title3).frame(width: 24).foregroundStyle(Color.accentColor)
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: name)
                    if value != "tailscale" {
                        Text(verbatim: value).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                }
            }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                Image(nsImage: NSApplication.shared.applicationIconImage).resizable().frame(width: 60, height: 60)
                VStack(alignment: .leading, spacing: 5) {
                    Text(verbatim: "Moonship Direct").font(.title2.weight(.semibold))
                    HStack(spacing: 6) {
                        Circle().fill(
                            console.running ? (console.partial ? Color.orange : .green) : Color.secondary
                        )
                        .frame(width: 8, height: 8)
                        if console.running {
                            if console.bound.isEmpty {
                                Text("Waiting for a selected network")
                            } else if console.partial {
                                Text("Some networks are unavailable")
                            } else {
                                Text("Sharing with paired devices")
                            }
                        } else {
                            Text("Off")
                        }
                    }.font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                if console.running {
                    Button("Stop", role: .destructive) { console.stop() }
                        .controlSize(.large).accessibilityIdentifier("host-stop")
                } else {
                    Button("Start") { console.start() }.buttonStyle(.borderedProminent)
                        .disabled(!console.canStart).controlSize(.large).accessibilityIdentifier("host-start")
                }
            }.padding(.horizontal, 18).padding(.vertical, 12)
            Divider()
            Form {
                if !console.available {
                    Section {
                        Label(
                            "Install Moonship on this Mac before starting Direct.",
                            systemImage: "exclamationmark.triangle")
                    }
                }
                if console.running {
                    Section {
                        ForEach(console.bound, id: \.self) { ip in
                            LabeledContent("Listening on") {
                                Text(verbatim: "\(ip)  ·  UDP \(console.port)").monospacedDigit().textSelection(
                                    .enabled)
                            }
                        }
                    } footer: {
                        Text("Stop Direct to change network and access settings.")
                    }
                }
                Section {
                    ForEach(console.options) { item in
                        if item.loopback {
                            address(item.address, String(localized: "This Mac only"), "desktopcomputer")
                        } else {
                            address(item.address, String(localized: "Local network") + " · " + item.name, "network")
                        }
                    }
                    address("tailscale", "Tailscale", "point.3.connected.trianglepath.dotted")
                    if !console.other.isEmpty || !console.extraAddresses.isEmpty {
                        DisclosureGroup("Other VPN and network interfaces", isExpanded: $more) {
                            ForEach(console.other) { item in address(item.address, item.name, "network") }
                            ForEach(console.extraAddresses, id: \.self) { value in
                                address(value, String(localized: "Unavailable"), "exclamationmark.triangle")
                            }
                        }
                    }
                    LabeledContent("UDP port") {
                        TextField("Port", value: $console.port, format: .number.grouping(.never))
                            .labelsHidden().textFieldStyle(.roundedBorder).frame(width: 100)
                    }
                    if console.localSelected {
                        Toggle("Announce this Mac on the local network", isOn: $console.advertise)
                    }
                } header: {
                    Text("Networks")
                } footer: {
                    Text(
                        "Only selected addresses accept encrypted connections. Pair a device from its Computers menu over SSH."
                    )
                }.disabled(console.running)
                Section {
                    Toggle("Share displays and windows", isOn: $console.screens).disabled(console.running)
                    if console.screens {
                        if !console.permitted {
                            Button("Request screen recording access") { console.askForScreen() }
                        }
                        Toggle("Allow keyboard and pointer control", isOn: $console.input).disabled(console.running)
                        if console.input && !console.accessible {
                            Button("Request Accessibility access") { console.askForControl() }
                        }
                    }
                    Toggle("Let paired devices open web links on this Mac", isOn: $console.links).disabled(
                        console.running)
                    Toggle("Preview development servers over Direct", isOn: $console.web).disabled(console.running)
                    Toggle("Share the Tailscale device list over Direct", isOn: $console.directory).disabled(
                        console.running)
                } header: {
                    Text("Optional access")
                } footer: {
                    Text(
                        "A paired device can open terminals as you. Live view captures only a selected display or window and never records audio."
                    )
                }
                Section {
                    if console.members.isEmpty { Text("No paired devices").foregroundStyle(.secondary) }
                    ForEach(console.members, id: \.pin) { member in
                        HStack {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(
                                    verbatim: member.pin.prefix(6).map { String(format: "%02X", $0) }.joined(
                                        separator: " ")
                                )
                                .font(.system(.body, design: .monospaced))
                                Text(Date(timeIntervalSince1970: TimeInterval(member.expires)), style: .date)
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button("Revoke", role: .destructive) { remove = member }
                        }
                    }
                } header: {
                    Text("Device keys and expiration dates")
                } footer: {
                    Text("Match the key shown on the device before revoking access.")
                }
            }.formStyle(.grouped)
            Divider()
            HStack {
                Text("Closing this window keeps Direct in the menu bar.")
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button("Quit") { NSApp.terminate(nil) }.keyboardShortcut("q")
            }.padding(12)
        }.frame(minWidth: 438, minHeight: 472)
            .onChange(of: console.screens) {
                if !console.screens { console.input = false }
                console.refresh()
            }
            .onChange(of: console.input) { console.refresh() }
            .alert(
                "Revoke terminal access?",
                isPresented: Binding(get: { remove != nil }, set: { if !$0 { remove = nil } }), presenting: remove
            ) { item in
                Button("Revoke", role: .destructive) { console.forget(item) }
                Button("Cancel", role: .cancel) {}
            }
            .alert("Couldn’t update Direct", isPresented: $console.failure) { Button("OK", role: .cancel) {} }
    }
}
