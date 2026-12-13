import MoonshipBridge
import SwiftUI

struct ChromiumDetail: Identifiable {
    let id = UUID()
    let title: String
    let text: String
    let nodes: [ChromiumNode]

    init(title: String, bytes: Data = Data(), nodes: [ChromiumNode] = []) {
        self.title = title
        self.nodes = nodes
        let display: Data
        if bytes.count < 256 << 10, let object = try? JSONSerialization.jsonObject(with: bytes),
            let json = try? JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys])
        {
            display = json
        } else {
            display = bytes
        }
        let limit = 128 << 10
        text = String(decoding: display.prefix(limit), as: UTF8.self) + (display.count > limit ? "\n…" : "")
    }
}

@MainActor @Observable
final class DesktopPreview {
    let host: Computer
    let terminal: Terminal
    private var session: DesktopBrowser?
    private(set) var rows = [ChromiumPage]()
    private(set) var selected: ChromiumPage?
    private(set) var photo: UIImage?
    private(set) var full = false
    private(set) var busy = false
    private(set) var started: Date?
    var issue: String?
    var detail: ChromiumDetail?
    var capture: Capture?
    var movie: PageClip?
    @ObservationIgnored private var job: Task<Void, Never>?

    var connected: Bool { session != nil }
    var available: Bool { host.canInteract && host.terminals[terminal.id] === terminal }

    init(host: Computer, terminal: Terminal) {
        self.host = host
        self.terminal = terminal
    }

    func keepAlive() {
        do { try session?.keepAlive() } catch {
            clear()
            issue = error.localizedDescription
        }
    }

    func clear() {
        job?.cancel()
        job = nil
        busy = false
        session?.close()
        session = nil
        rows = []
        selected = nil
        photo = nil
        detail = nil
        movie = nil
        capture = nil
        started = nil
        issue = nil
    }

    private func run(discardPhotoOnFailure: Bool = false, _ operation: @escaping @MainActor () async throws -> Void) {
        guard available, !busy else { return }
        busy = true
        issue = nil
        job = Task {
            defer {
                if !Task.isCancelled {
                    busy = false
                    job = nil
                }
            }
            do { try await operation() } catch {
                if Task.isCancelled { return }
                // The browser may already have navigated even when a
                // command failed or its replacement image was too large.
                if discardPhotoOnFailure { photo = nil }
                if session?.connected == false { clear() }
                issue = error.localizedDescription
            }
        }
    }

    func connect() {
        guard session == nil, let ssh = host.ssh, let bridge = host.bridge else { return }
        let connection = host.connectionID
        run { [self] in
            let link = try await DesktopBrowser.connect(ssh: ssh, bridge: bridge, parent: terminal.id)
            do {
                let open = try await link.list()
                guard available, connection == host.connectionID, !Task.isCancelled, host.bridge === bridge else {
                    throw BridgeFailure.disconnected
                }
                rows = open
                session = link
            } catch {
                link.close()
                throw error
            }
        }
    }

    func list() {
        guard let session, started == nil else { return }
        run { [self] in
            photo = nil
            selected = nil
            let open = try await session.list()
            try Task.checkCancellation()
            rows = open
        }
    }

    func show(_ page: ChromiumPage, full: Bool = false) {
        guard let session else { return }
        run(discardPhotoOnFailure: true) { [self] in
            if selected?.id != page.id { photo = nil }
            selected = page
            try await refresh(page.id, full: full, on: session)
        }
    }

    private func refresh(
        _ id: UInt32, full: Bool, on session: DesktopBrowser,
        afterInput: ContinuousClock.Instant? = nil
    ) async throws {
        let open = try await session.list()
        try Task.checkCancellation()
        rows = open
        guard let page = open.first(where: { $0.id == id }) else {
            selected = nil
            photo = nil
            started = nil
            throw BridgeFailure.remote(String(localized: "This desktop tab was closed."))
        }
        selected = page
        if let afterInput {
            // The listing above gives Chromium time to lay out a new frame.
            // Only wait out the remainder of two display refreshes.
            let ready = afterInput + .milliseconds(34)
            if ContinuousClock.now < ready { try await Task.sleep(until: ready, clock: .continuous) }
        }
        let data = try await session.capture(page, full: full)
        try Task.checkCancellation()
        let decoded = try await RemotePicture.decode(data)
        try Task.checkCancellation()
        guard available, session === self.session else { throw BridgeFailure.disconnected }
        photo = UIImage(cgImage: decoded)
        self.full = full
    }

    func perform(_ action: ChromiumAction) {
        guard let session, let page = selected, photo != nil else { return }
        run(discardPhotoOnFailure: true) { [self] in
            try await session.perform(action, on: page)
            try Task.checkCancellation()
            switch action {
            case .startRecording: started = Date()
            case .devTools: break
            default:
                // Read the resulting frame once. A slow page may still
                // be loading. Refresh only, never repeat the action.
                try await refresh(page.id, full: false, on: session, afterInput: .now)
            }
        }
    }

    func inspect(_ report: ChromiumReport) {
        guard let session, let page = selected else { return }
        run { [self] in
            let bytes = try await session.inspect(page, report)
            try Task.checkCancellation()
            detail = ChromiumDetail(title: report.title, bytes: bytes)
        }
    }

    func elements() {
        guard let session, let page = selected else { return }
        run { [self] in
            let nodes = try await session.snapshot(page)
            try Task.checkCancellation()
            detail = ChromiumDetail(title: String(localized: "Page elements"), nodes: nodes)
        }
    }

    func finishMovie() {
        guard let session, let page = selected, started != nil else { return }
        run { [self] in
            defer { if !Task.isCancelled { started = nil } }
            let data = try await session.stopRecording(page)
            try Task.checkCancellation()
            let clip = try PageClip()
            try data.write(to: clip.url, options: [.atomic, .completeFileProtection])
            movie = clip
        }
    }
}

extension ChromiumReport {
    var title: String {
        switch self {
        case .text: String(localized: "Page text")
        case .picked: String(localized: "Picked on desktop")
        case .console: String(localized: "Console")
        case .network: String(localized: "Network")
        case .feedback: String(localized: "Shared feedback")
        }
    }
}
