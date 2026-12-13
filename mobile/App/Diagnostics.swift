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
