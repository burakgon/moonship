import Charts
import MoonshipBridge
import SwiftUI

struct UsageView: View {
    let host: Computer
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @State private var provider: AgentUsage.Provider = .codex
    @State private var request: UUID?
    @State private var report: AgentUsage?
    @State private var issue: String?
    @State private var busy = false

    private var connected: Bool { host.canInteract && host.ssh != nil }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Label(host.profile.name, systemImage: "desktopcomputer")
                    .font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
                Picker("Agent", selection: $provider) {
                    ForEach(AgentUsage.Provider.allCases, id: \.self) { p in
                        Text(verbatim: p.name).tag(p)
                    }
                }.pickerStyle(.segmented)

                if !connected {
                    ContentUnavailableView("Computer offline", systemImage: "wifi.slash")
                } else if let report {
                    if !report.samples.isEmpty {
                        Consumption(samples: report.samples).id(request)
                    }
                    if !report.windows.isEmpty {
                        Quotas(windows: report.windows)
                    }
                    if report.samples.isEmpty && report.windows.isEmpty {
                        ContentUnavailableView(
                            "No recent counts", systemImage: "chart.bar.xaxis",
                            description: Text("Open a local session with this agent and try again after a response.")
                        )
                    } else {
                        Text(
                            "One recent session on this computer. Cached input is included once. Usage can differ from your bill."
                        )
                        .font(.footnote).foregroundStyle(.secondary)
                    }
                } else {
                    invitation
                }
                if let issue { Text(verbatim: issue).font(.subheadline).foregroundStyle(StatusInk.error.color) }
            }
            .padding(18).frame(maxWidth: 560, alignment: .leading).frame(maxWidth: .infinity)
        }
        .sheetTitle("Agent usage")
        .toolbar {
            if report != nil {
                ToolbarItem(placement: .primaryAction) {
                    Button("Refresh", systemImage: "arrow.clockwise") { request = UUID() }
                        .disabled(busy).accessibilityIdentifier("refresh-usage")
                }
            }
        }
        .overlay { if busy { ProgressView().padding(20).glassEffect() } }
        .task(id: request) {
            guard let id = request, connected, let ssh = host.ssh, phase == .active else { return }
            busy = true
            issue = nil
            defer { if id == request { busy = false } }
            do {
                let result = try await AgentUsage.read(provider, on: ssh)
                guard !Task.isCancelled, id == request, ssh === host.ssh, phase == .active else { return }
                report = result
            } catch {
                if !Task.isCancelled && id == request {
                    report = nil
                    issue = error.localizedDescription
                }
            }
        }
        .onChange(of: provider) { clear() }
        .onChange(of: host.connectionID) { clear() }
        .onChange(of: connected) { clear() }
        .onChange(of: phase) { _, state in if state == .background { clear() } }
    }

    private func clear() {
        request = nil
        busy = false
        issue = nil
        report = nil
    }

    private var invitation: some View {
        VStack(alignment: .leading, spacing: 16) {
            Image(systemName: "chart.bar.xaxis")
                .font(.system(size: 27, weight: .medium))
                .foregroundStyle(theme.tint.gradient)
                .frame(width: 54, height: 54)
                .background(theme.tint.opacity(0.12), in: .rect(cornerRadius: 17))
                .accessibilityHidden(true)
            Text("Recent token use").font(.title2.bold())
            Text(
                "Read up to 12 responses from one recent session. The computer uses Python 3 to check local session logs."
            )
            .fixedSize(horizontal: false, vertical: true)
            Label(
                "Only counts, limits and times reach this device. No messages or account keys are sent.",
                systemImage: "lock"
            )
            .font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Button {
                request = UUID()
            } label: {
                Text("Read usage").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 32)
            }.prominentAction().disabled(busy).accessibilityIdentifier("read-usage")
        }.padding(.top, 10)
    }
}

private struct Consumption: View {
    let samples: [AgentUsage.Sample]
    @State private var selection: Int?
    @Environment(\.dynamicTypeSize) private var size

    private var index: Int? {
        guard let selection, samples.indices.contains(selection) else { return nil }
        return selection
    }

    var body: some View {
        let slice = index.map { [samples[$0]] } ?? samples
        let stamp = Date(timeIntervalSince1970: Double(slice.last?.time ?? 0))
        let fresh = slice.reduce(0) { $0 + $1.input - $1.cached }
        let cached = slice.reduce(0) { $0 + $1.cached }
        let output = slice.reduce(0) { $0 + $1.output }
        VStack(alignment: .leading, spacing: 14) {
            ViewThatFits(in: .horizontal) {
                HStack {
                    caption
                    Spacer()
                    updated(stamp)
                }
                VStack(alignment: .leading, spacing: 6) {
                    caption
                    updated(stamp)
                }
            }.font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(fresh + cached + output, format: .number)
                    .font(.system(.largeTitle, design: .rounded, weight: .bold))
                    .monospacedDigit()
                    .minimumScaleFactor(0.55).lineLimit(1)
                Text("tokens").font(.subheadline).foregroundStyle(.secondary)
            }.accessibilityElement(children: .combine).accessibilityIdentifier("usage-total")

            Chart(Array(samples.enumerated()), id: \.offset) { i, sample in
                BarMark(
                    x: .value("Response", String(i + 1)), y: .value("New input", sample.input - sample.cached),
                    width: .ratio(0.66)
                )
                .foregroundStyle(StatusInk.working.color).opacity(index == nil || index == i ? 1 : 0.34)
                BarMark(x: .value("Response", String(i + 1)), y: .value("Cached", sample.cached), width: .ratio(0.66))
                    .foregroundStyle(StatusInk.finished.color).opacity(index == nil || index == i ? 1 : 0.34)
                BarMark(x: .value("Response", String(i + 1)), y: .value("Output", sample.output), width: .ratio(0.66))
                    .foregroundStyle(StatusInk.waiting.color).opacity(index == nil || index == i ? 1 : 0.34)
            }
            .chartGesture { proxy in
                // A short tap selects a whole column, including the gap
                // above the bar. Vertical gestures keep scrolling the sheet.
                SpatialTapGesture().onEnded { value in
                    guard let label = proxy.value(atX: value.location.x, as: String.self),
                        let position = Int(label)
                    else { return }
                    selection = index == position - 1 ? nil : position - 1
                }
            }
            .sensoryFeedback(.selection, trigger: selection) { _, _ in Preferences.shared.haptics }
            .chartXAxis(.hidden)
            .chartYAxis(.hidden)
            .frame(height: 108)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Usage by response")
            .accessibilityValue(Text(verbatim: chartValue(fresh, cached, output)))
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: selection = min(samples.count - 1, (index ?? -1) + 1)
                case .decrement: selection = index.map { $0 - 1 }.flatMap { $0 >= 0 ? $0 : nil }
                @unknown default: break
                }
            }
            .accessibilityIdentifier("usage-graph")
            let layout =
                size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
                : AnyLayout(HStackLayout(alignment: .top, spacing: 8))
            layout {
                amount("New input", fresh, .working)
                amount("Cached", cached, .finished)
                amount("Output", output, .waiting)
            }
        }
        .padding(16).background(.primary.opacity(0.055), in: .rect(cornerRadius: 22))
    }

    private func chartValue(_ fresh: Int, _ cached: Int, _ output: Int) -> String {
        let name = index.map { String(localized: "Response \($0+1)") } ?? String(localized: "All responses")
        return [
            name, String(localized: "New input") + " " + fresh.formatted(),
            String(localized: "Cached") + " " + cached.formatted(),
            String(localized: "Output") + " " + output.formatted(),
        ].joined(separator: ", ")
    }

    @ViewBuilder private var caption: some View {
        if let index {
            Button {
                selection = nil
            } label: {
                Label("Response \(index + 1)", systemImage: "xmark.circle.fill")
            }.accessibilityLabel("All responses").accessibilityIdentifier("usage-all")
        } else if samples.count == 1 {
            Text("Latest response")
        } else {
            Text("\(samples.count) responses")
        }
    }

    private func updated(_ stamp: Date) -> some View {
        Text(stamp, format: .dateTime.day().month().hour().minute())
            .font(.caption).fixedSize(horizontal: true, vertical: false)
    }

    private func amount(_ label: LocalizedStringKey, _ value: Int, _ ink: StatusInk) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 5) {
                Circle().fill(ink.color).frame(width: 7, height: 7)
                Text(label).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Text(value, format: .number).font(.subheadline.monospacedDigit().weight(.semibold))
                .minimumScaleFactor(0.62).lineLimit(1)
        }.frame(maxWidth: .infinity, alignment: .leading).accessibilityElement(children: .combine)
    }
}

private struct Quotas: View {
    let windows: [AgentUsage.Window]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Recorded limits").font(.headline)
            TimelineView(.periodic(from: .now, by: 60)) { tick in
                VStack(spacing: 14) {
                    ForEach(windows.indices, id: \.self) { i in
                        quota(windows[i], now: tick.date)
                    }
                }
            }
            if let time = windows.first?.time {
                HStack(spacing: 5) {
                    Image(systemName: "clock")
                    Text(Date(timeIntervalSince1970: Double(time)), format: .dateTime.day().month().hour().minute())
                }.font(.caption).foregroundStyle(.secondary).accessibilityElement(children: .combine)
            }
        }
    }

    private func quota(_ window: AgentUsage.Window, now: Date) -> some View {
        let reset = window.reset.map { Date(timeIntervalSince1970: Double($0)) }
        let past = (reset ?? .distantFuture) <= now
        let activeColor = window.percent >= 90 ? StatusInk.waiting.color : StatusInk.working.color
        let duration = Duration.seconds(window.minutes * 60)
        return VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text(
                    duration,
                    format: .units(allowed: [.days, .hours, .minutes], width: .abbreviated, maximumUnitCount: 2))
                Spacer()
                Text(window.percent / 100, format: .percent.precision(.fractionLength(0...1)))
                    .monospacedDigit()
            }.font(.subheadline.weight(.medium))
            ProgressView(value: window.percent, total: 100)
                .tint(past ? .secondary : activeColor)
                .accessibilityHidden(true)
            if let reset {
                HStack(spacing: 5) {
                    if past { Text("Period ended") } else { Text("Resets") }
                    Text(reset, format: .dateTime.day().month().hour().minute())
                }.font(.caption).foregroundStyle(.secondary)
            }
        }.accessibilityElement(children: .combine)
    }
}
