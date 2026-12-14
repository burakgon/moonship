import Charts
import MoonshipBridge
import SwiftUI

/// Numbers only. Do not add endpoint strings, labels, OS error messages or
/// captured terminal data to this type. It is also the clipboard boundary.
struct TimingSamples {
    static let capacity = 72
    private(set) var values = [Double]()

    mutating func add(_ sample: Double) {
        guard sample.isFinite, sample >= 0 else { return }
        if values.count == Self.capacity { values.removeFirst() }
        values.append(sample)
    }

    func percentile(_ percent: Int) -> Double? {
        guard (1...100).contains(percent), !values.isEmpty else { return nil }
        return values.sorted()[(values.count * percent + 99) / 100 - 1]
    }

    static func time(_ value: Double?) -> String {
        guard let value else { return "—" }
        return String(format: "%.1f ms", value)
    }
}

/// Session counters only, cleared on disconnect. Do not retain errors,
/// terminal IDs or addresses, even for a transient failure.
struct ConnectionHealth {
    private(set) var timedOut = 0
    private(set) var closed = 0
    private(set) var lastSilenceMs: Int?
    private(set) var viewerClosures = 0
    private(set) var viewerTimeouts = 0
    private(set) var viewerFailures = 0
    var listRetries = 0
    var repairedViews = 0
    var manualRefreshes = 0
    var stalledScroll = 0
    var stalledInput = 0

    mutating func lostLink(_ error: Error, silenceMs: Int?) {
        if error as? BridgeFailure == .timeout { timedOut += 1 } else { closed += 1 }
        lastSilenceMs = silenceMs
    }

    mutating func lostView(_ error: Error) {
        switch error as? BridgeFailure {
        case .timeout: viewerTimeouts += 1
        case .ended, .disconnected: viewerClosures += 1
        default: viewerFailures += 1
        }
    }
    var interruptedViews: Int { viewerClosures + viewerTimeouts + viewerFailures }
}

@MainActor
struct Diagnostics {
    static var version: String {
        let info = Bundle.main.infoDictionary ?? [:]
        let version = info["CFBundleShortVersionString"] as? String ?? ""
        let build = info["CFBundleVersion"] as? String ?? ""
        return "Moonship \(version) (\(build))"
    }

    static func report(_ computers: [Computer]) -> String {
        let system = UIDevice.current
        var lines = [version, "\(system.systemName) \(system.systemVersion)"]
        for (index, host) in computers.enumerated() {
            let route =
                switch host.profile.route {
                case nil: "direct"
                case .proxy: "proxy"
                case .jump: "jump"
                }
            let service = host.profile.mode.rawValue + (host.profile.usesMosh ? " + Mosh" : "")
            lines.append("")
            lines.append("#\(index+1) • \(service) • \(route)")
            lines.append(
                "online=\(host.online) • terminals=\(host.terminals.count) • transport errors=\(host.errorCount)")
            let health = host.health
            let views = host.visible.compactMap { host.terminals[$0] }.filter {
                !$0.previewOnly && !$0.isClosing && $0.facts.exitStatus == nil
            }
            lines.append(
                "foreground=\(!host.inBackground) • visible=\(host.showing) • checking=\(host.checking) • pending writes=\(host.bridge?.unacknowledgedWrites ?? 0)"
            )
            lines.append(
                "live views=\(views.count) • ready=\(views.count(where: \.canType)) • awaiting input review=\(views.count(where: \.inputRejected)) • refresh needed=\(views.count(where: \.needsScreenRefresh))"
            )
            lines.append("list retries=\(health.listRetries)")
            lines.append("live link timeouts=\(health.timedOut) • other link stops=\(health.closed)")
            if let ms = health.lastSilenceMs { lines.append("quiet before last link loss \(ms) ms") }
            lines.append(
                "view closed=\(health.viewerClosures) • stalled=\(health.viewerTimeouts) • other=\(health.viewerFailures) • recovered=\(health.repairedViews) • manual=\(health.manualRefreshes)"
            )
            lines.append("receipt timeouts • scroll=\(health.stalledScroll) • input=\(health.stalledInput)")
            if let ms = host.authenticatedMs { lines.append("\(host.transportName) \(ms) ms") }
            if let ms = host.firstScreenMs { lines.append("list \(ms) ms") }
            if let ms = host.firstGridMs { lines.append("first grid \(ms) ms") }
            let rtt = host.roundTrips
            if !rtt.values.isEmpty {
                lines.append(
                    "RTT p50 \(TimingSamples.time(rtt.percentile(50))) • p95 \(TimingSamples.time(rtt.percentile(95))) • n=\(rtt.values.count)"
                )
            }
            if let ms = host.lastRecoveryMs { lines.append("loss to fresh grid \(ms) ms") }
        }
        return lines.joined(separator: "\n")
    }
}

struct DiagnosticsView: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var report = ""

    var body: some View {
        List {
            Section {
                Text(verbatim: Diagnostics.version).font(.headline)
                Button("Copy version", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = Diagnostics.version
                }
            }
            ForEach(fleet.computers) { host in
                Section {
                    let trips = host.roundTrips
                    if let last = trips.values.last {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Round trip").foregroundStyle(.secondary).font(.subheadline)
                            Text(verbatim: TimingSamples.time(last)).font(.title.bold().monospacedDigit())
                            if trips.values.count > 1 {
                                Chart(trips.values.indices, id: \.self) { i in
                                    let ms = trips.values[i]
                                    AreaMark(x: .value("n", i), y: .value("ms", ms))
                                        .foregroundStyle(
                                            .linearGradient(
                                                colors: [theme.tint.opacity(0.24), theme.tint.opacity(0.01)],
                                                startPoint: .top, endPoint: .bottom))
                                    LineMark(x: .value("n", i), y: .value("ms", ms)).foregroundStyle(theme.tint)
                                }
                                .chartXAxis(.hidden).chartYAxis(.hidden).frame(height: 64)
                                .accessibilityHidden(true)
                                HStack {
                                    Text("Median")
                                    Text(verbatim: TimingSamples.time(trips.percentile(50)))
                                    Spacer()
                                    Text(verbatim: "p95 " + TimingSamples.time(trips.percentile(95)))
                                }.font(.footnote.monospacedDigit()).foregroundStyle(.secondary)
                            }
                        }.padding(.vertical, 6)
                    }
                    if let value = host.authenticatedMs { LabeledContent(host.transportName, value: "\(value) ms") }
                    if let value = host.firstScreenMs { LabeledContent("Time to terminal list", value: "\(value) ms") }
                    if let value = host.firstGridMs { LabeledContent("Time to first screen", value: "\(value) ms") }
                    if let value = host.lastRecoveryMs { LabeledContent("Last recovery", value: "\(value) ms") }
                    LabeledContent("Transport errors", value: String(host.errorCount))
                    let health = host.health
                    if let gap = health.lastSilenceMs {
                        LabeledContent("Silence before last interruption", value: "\(gap) ms")
                    }
                    if health.listRetries > 0 {
                        LabeledContent("Terminal list retries", value: String(health.listRetries))
                    }
                    if health.interruptedViews != 0 {
                        LabeledContent("Interrupted terminal views", value: String(health.interruptedViews))
                        LabeledContent("Restored terminal views", value: String(health.repairedViews))
                    }
                    if health.stalledScroll > 0 {
                        LabeledContent("Scroll timeouts", value: String(health.stalledScroll))
                    }
                    if health.stalledInput > 0 {
                        LabeledContent("Input timeouts", value: String(health.stalledInput))
                    }
                    if host.profile.usesStandby {
                        LabeledContent("Standby connection", value: host.standby.status.label)
                        LabeledContent("Standby switches", value: String(host.standby.switches))
                    }
                } header: {
                    HStack {
                        StatusDot(color: host.statusColor)
                        Text(verbatim: host.profile.name)
                        Spacer()
                        Text(host.statusLabel)
                    }
                }
            }
            Section {
                Button("Preview report", systemImage: "doc.text.magnifyingglass") {
                    report = Diagnostics.report(fleet.computers)
                }.accessibilityIdentifier("preview-diagnostics")
                if !report.isEmpty {
                    Text(verbatim: report).font(.system(.footnote, design: .monospaced)).textSelection(.enabled)
                    Button("Copy report", systemImage: "doc.on.doc") {
                        UIPasteboard.general.string = report
                    }
                    ShareLink(item: report)
                }
            } footer: {
                Text(
                    "Measurements stay in memory. The report excludes account names, addresses, keys and terminal contents."
                )
            }
        }
        .navigationTitle("Diagnostics").navigationBarTitleDisplayMode(.inline)
    }
}
