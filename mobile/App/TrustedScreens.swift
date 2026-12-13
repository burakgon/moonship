import OpenScreensCore
import SwiftUI

struct TrustedScreens: View {
    let library: DesktopLibrary
    @State private var entries = [KnownHostsStore.Entry]()
    @State private var selected: KnownHostsStore.Entry?
    @State private var unreadable = false
    @State private var reset = false
    @State private var error: String?

    var body: some View {
        List {
            if unreadable {
                Section {
                    Label("Couldn’t read trusted screens", systemImage: "exclamationmark.shield")
                    Button("Try again") { refresh() }
                    Button("Reset screen trust", role: .destructive) { reset = true }
                } footer: {
                    Text("Reset only if the list can’t be recovered. You’ll need to verify every screen again.")
                }
            } else if entries.isEmpty {
                ContentUnavailableView(
                    "No trusted screens", systemImage: "checkmark.shield",
                    description: Text("Screen identities you accept will appear here."))
            } else {
                Section {
                    Text("Compare the fingerprint with the one shown on the computer before accepting a change.")
                        .font(.subheadline).foregroundStyle(.secondary)
                }
                forEachEntry
            }
        }
        .navigationTitle("Trusted screens")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { refresh() }
        .confirmationDialog(
            "Forget this screen identity?",
            isPresented: Binding(get: { selected != nil }, set: { if !$0 { selected = nil } }),
            titleVisibility: .visible, presenting: selected
        ) { item in
            Button("Forget identity", role: .destructive) { forget(item) }
        } message: { entry in
            Text(
                "Saved screen logins for \(entry.host) on this port will also be removed. Verify the new fingerprint before signing in."
            )
        }
        .confirmationDialog("Reset all trusted screens?", isPresented: $reset, titleVisibility: .visible) {
            Button("Reset screen trust", role: .destructive) { forget(nil) }
        } message: {
            Text(
                "All saved screen logins and trusted screen identities will be removed. Your terminal connections will stay the same."
            )
        }
        .alert("Trusted screens", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: error ?? "")
        }
    }

    @ViewBuilder private var forEachEntry: some View {
        ForEach(entries) { entry in
            Section {
                ForEach(entry.keys, id: \.self) { key in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(verbatim: key.type).font(.subheadline.weight(.medium))
                        Text(verbatim: key.fingerprint).font(.system(.callout, design: .monospaced))
                            .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    }.padding(.vertical, 4)
                }
                Button("Forget identity", systemImage: "shield.slash", role: .destructive) { selected = entry }
            } header: {
                Text(verbatim: entry.host + "  ·  " + String(entry.port)).textCase(nil)
            }
        }
    }

    private func refresh() {
        do {
            entries = try library.trusted.all()
            unreadable = false
        } catch {
            entries = []
            unreadable = true
        }
    }

    private func forget(_ item: KnownHostsStore.Entry?) {
        do {
            try library.forgetIdentity(item)
            refresh()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
