import MoonshipBridge
import SwiftUI

/// What this phone measured of its connections, for a report.
struct DiagnosticsPage: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Form {
            Section {
                LabeledContent("Moonship") { Text(verbatim: Diagnostics.build).monospacedDigit() }
            }
            ForEach(fleet.computers) { host in
                Section {
                    measured(host)
                } header: {
                    CardTitle(Text(verbatim: fleet.computerName(host)))
                }
            }
            Section {
                NavigationLink("Preview Report", value: MoreRoute.report)
                    .accessibilityIdentifier("preview-diagnostics")
            }
        }
        .accessibilityIdentifier("diagnostics-page")
        .onAppear { for host in fleet.computers { host.measured = true } }
        .onDisappear { for host in fleet.computers { host.measured = false } }
        .navigationTitle("Diagnostics").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu {
                Button("Copy Version", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = Diagnostics.version
                }
            }
        }
    }

    @ViewBuilder private func measured(_ host: Computer) -> some View {
        let trips = host.roundTrips
        if !host.online { LabeledContent("Status") { Text(verbatim: ComputerStand(host).words) } }
        if let last = trips.values.last {
            LabeledContent("Round Trip") {
                Text(
                    verbatim: TimingSamples.shown(last)
                        + (trips.percentile(95).map { " · p95 " + TimingSamples.shown($0) } ?? "")
                )
                .monospacedDigit()
            }
        }
        if let time = host.firstScreenMs { LabeledContent("To the Terminal List") { Text(Self.seconds(time)) } }
        if let time = host.firstGridMs { LabeledContent("To the First Screen") { Text(Self.seconds(time)) } }
        if host.online || host.errorCount > 0 {
            LabeledContent("Transport Errors") { Text(host.errorCount, format: .number) }
        }
        if host.online || host.health.interruptedViews > 0 {
            LabeledContent("Interrupted Terminal Views") { Text(host.health.interruptedViews, format: .number) }
        }
        if host.profile.usesStandby {
            LabeledContent("Standby Connection") { Text(verbatim: host.standby.status.label) }
                .accessibilityIdentifier("standby-status")
        }
        if !host.health.events.isEmpty {
            NavigationLink("Connection History", value: MoreRoute.history(host.id))
                .accessibilityIdentifier("connection-history")
        }
    }

    /// "0.4 s".
    static func seconds(_ milliseconds: Int, locale: Locale = .autoupdatingCurrent) -> String {
        let value = (Double(milliseconds) / 1000).formatted(.number.precision(.fractionLength(1)).locale(locale))
        return String(localized: "\(value) s")
    }
}

/// The report as it would be sent, and the two ways to send it.
struct DiagnosticsReport: View {
    @Environment(Fleet.self) private var fleet
    @State private var report = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text(verbatim: report).font(.footnote.monospaced()).textSelection(.enabled)
                    .accessibilityIdentifier("diagnostics-report")
                Text("No account names, addresses, keys or Terminal contents are in it.")
                    .font(.footnote).foregroundStyle(Ink.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
        }
        .navigationTitle("Report").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button("Copy Report", systemImage: "doc.on.doc") { UIPasteboard.general.string = report }
                    .accessibilityIdentifier("copy-report")
                ShareLink(item: report)
            }
        }
        .onAppear { report = Diagnostics.report(fleet.computers) }
    }
}

/// What happened to a computer's connection since it was made, the last
/// first.
struct ConnectionHistory: View {
    let host: Computer

    var body: some View {
        TimelineView(.periodic(from: .now, by: 5)) { _ in
            let now = ContinuousClock.now
            Form {
                ForEach(host.health.events.reversed()) { event in
                    LabeledContent {
                        VStack(alignment: .trailing, spacing: 2) {
                            Text(verbatim: Self.ago(event.age(at: now)))
                            if let elapsed = event.duration {
                                Text(verbatim: "\(elapsed) ms").font(.subheadline).monospacedDigit()
                            }
                        }
                    } label: {
                        Text(event.kind.title)
                        Text(verbatim: event.transport.title).foregroundStyle(Ink.secondary)
                    }
                }
            }
        }
        .accessibilityIdentifier("history-page")
        .overlay {
            if host.health.events.isEmpty {
                CardsGround()
                ContentUnavailableView("Nothing happened yet", systemImage: "clock.arrow.circlepath")
            }
        }
        .navigationTitle("Connection History").navigationBarTitleDisplayMode(.inline)
    }

    /// "4 min. ago".
    static func ago(_ seconds: Int, locale: Locale = .autoupdatingCurrent) -> String {
        let format = RelativeDateTimeFormatter()
        format.locale = locale
        format.unitsStyle = .short
        return format.localizedString(fromTimeInterval: -TimeInterval(max(1, seconds)))
    }
}
