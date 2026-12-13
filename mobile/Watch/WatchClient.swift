import Foundation
import Observation
import WatchConnectivity

/// Interactive requests only. Do not queue messages across a change of
/// network, computer, paired watch or remote permission context.
@MainActor @Observable
final class WatchClient: NSObject, WCSessionDelegate {
    private(set) var ready = false
    private(set) var reachable = false

    func activate() {
        let session = WCSession.default
        session.delegate = self
        session.activate()
    }

    nonisolated func session(
        _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
    ) {
        Task { @MainActor in
            self.ready = state == .activated
            self.reachable = self.ready && WCSession.default.isReachable
        }
    }

    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        Task { @MainActor in self.reachable = self.ready && WCSession.default.isReachable }
    }

    func call(_ request: WatchMessage) async -> WatchResult {
        guard ready, WCSession.default.isReachable, !Task.isCancelled else { return .status(.phone) }
        guard request.valid, let packet = try? WatchWire.encode(request) else { return .status(.unavailable) }
        let (stream, returning) = AsyncStream<WatchResult>.makeStream(bufferingPolicy: .bufferingOldest(1))
        let unknown = WatchResult.status(request.action == .respond ? .unknown : .phone)
        let deadline = Task {
            do { try await Task.sleep(for: .seconds(12)) } catch { return }
            returning.yield(unknown)
            returning.finish()
        }
        defer { deadline.cancel() }
        // WatchConnectivity invokes both handlers on its operation
        // queue. The continuation is safe on that queue. Never let either
        // closure inherit the caller's main-actor isolation.
        let receive: @Sendable (Data) -> Void = { data in
            returning.yield((try? WatchWire.decode(WatchResult.self, from: data)) ?? unknown)
            returning.finish()
        }
        let fail: @Sendable (Error) -> Void = { _ in
            returning.yield(unknown)
            returning.finish()
        }
        WCSession.default.sendMessageData(packet, replyHandler: receive, errorHandler: fail)
        var result = stream.makeAsyncIterator()
        return await result.next() ?? unknown
    }
}
