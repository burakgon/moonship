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

    /// As a page shows it: "18 ms", and a very short one to its tenth.
    static func shown(_ value: Double, locale: Locale = .autoupdatingCurrent) -> String {
        value.formatted(.number.precision(.fractionLength(value < 10 ? 1 : 0)).locale(locale)) + " ms"
    }
}

/// Diagnostic snapshots contain no connection identifiers, addresses,
/// user text or OS errors. The monotonic time stays in memory and only
/// relative ages are shown or copied.
struct ConnectionEvent: Identifiable {
    enum Transport: String {
        case direct = "Direct"
        case ssh = "SSH"
        case mosh = "Mosh"
        case through = "Another computer"

        var title: String {
            switch self {
            case .direct: String(localized: "Direct")
            case .through: String(localized: "Another computer")
            case .ssh, .mosh: rawValue
            }
        }
    }
    enum Kind: String {
        case verifying, verified, verificationFailed, linkClosed, linkTimeout, gridReady
        case viewerClosed, viewerStalled, viewerError, viewerRepaired, manualRefresh
        case listRetry, scrollTimeout, inputTimeout, unsent, uncertain, resumed

        var title: LocalizedStringKey {
            switch self {
            case .verifying: "Checking after return"
            case .verified: "Connection verified"
            case .verificationFailed: "Return check timed out"
            case .linkClosed: "Connection interrupted"
            case .linkTimeout: "Connection timed out"
            case .gridReady: "Terminal ready again"
            case .viewerClosed: "Screen stream ended"
            case .viewerStalled: "Screen update timed out"
            case .viewerError: "Screen update failed"
            case .viewerRepaired: "Screen restored"
            case .manualRefresh: "Screen refresh requested"
            case .listRetry: "Requesting Terminal list again"
            case .scrollTimeout: "Scroll response timed out"
            case .inputTimeout: "Input response timed out"
            case .unsent: "Input wasn’t sent"
            case .uncertain: "Input confirmation lost"
            case .resumed: "Typing resumed"
            }
        }
    }

    let id: Int
    let instant: ContinuousClock.Instant
    let kind: Kind
    let transport: Transport
    let duration: Int?

    func age(at now: ContinuousClock.Instant) -> Int {
        max(0, Int((now - instant).components.seconds))
    }

    func summary(at now: ContinuousClock.Instant) -> String {
        let value = duration.map { " • \($0) ms" } ?? ""
        return "-\(age(at: now))s • \(transport.rawValue) • \(kind.rawValue)" + value
    }
}

@MainActor
extension Computer {
    func record(_ kind: ConnectionEvent.Kind, duration: Int? = nil) {
        let transport: ConnectionEvent.Transport =
            crossing != nil ? .through : directDestination != nil ? .direct : profile.usesMosh ? .mosh : .ssh
        health.record(kind, transport, duration: duration)
    }
}

/// Session measurements, cleared on disconnect. Do not retain errors,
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
    private(set) var events: [ConnectionEvent] = []
    private var serial = 0

    mutating func record(
        _ kind: ConnectionEvent.Kind, _ transport: ConnectionEvent.Transport,
        duration: Int? = nil, now: ContinuousClock.Instant = .now
    ) {
        // A single failed connection can close many adjacent screens.
        // Keep the incident in order without filling the list with copies.
        if let last = events.last,
            last.kind == kind && last.transport == transport
                && now - last.instant < .milliseconds(250)
        {
            return
        }
        if events.count == 16 { events.removeFirst() }
        serial &+= 1
        events.append(
            ConnectionEvent(
                id: serial, instant: now, kind: kind,
                transport: transport, duration: duration))
    }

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
    static var version: String { "Moonship " + build }

    /// The version, and the build in brackets.
    static var build: String {
        let info = Bundle.main.infoDictionary ?? [:]
        let version = info["CFBundleShortVersionString"] as? String ?? ""
        let build = info["CFBundleVersion"] as? String ?? ""
        return "\(version) (\(build))"
    }

    static func report(_ computers: [Computer]) -> String {
        let system = UIDevice.current
        var lines = [version, "\(system.systemName) \(system.systemVersion)"]
        for (index, host) in computers.enumerated() {
            let route =
                switch host.profile.route {
                case nil: host.crossing == nil ? "direct" : "through another computer"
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
            if let ms = host.authenticatedMs {
                lines.append("\(host.crossing == nil ? host.transportName : "Another computer") \(ms) ms")
            }
            if let ms = host.firstScreenMs { lines.append("list \(ms) ms") }
            if let ms = host.firstGridMs { lines.append("first grid \(ms) ms") }
            let rtt = host.roundTrips
            if !rtt.values.isEmpty {
                lines.append(
                    "RTT p50 \(TimingSamples.time(rtt.percentile(50))) • p95 \(TimingSamples.time(rtt.percentile(95))) • n=\(rtt.values.count)"
                )
            }
            if let ms = host.lastRecoveryMs { lines.append("loss to fresh grid \(ms) ms") }
            if host.profile.usesStandby {
                lines.append("standby=\(host.standby.status) • switches=\(host.standby.switches)")
            }
            if !health.events.isEmpty {
                let now = ContinuousClock.now
                lines.append("Recent connection events")
                lines.append(contentsOf: health.events.map { $0.summary(at: now) })
            }
        }
        return lines.joined(separator: "\n")
    }
}
