import Foundation

/// Several ways to the same thing, the best first. Each begins as soon as the
/// one before it has failed or has taken longer than its head start. The first
/// to come through is taken. The others are ended, and what they still bring
/// is put away.
@MainActor
final class Race<Value: Sendable> {
    typealias Way = @MainActor () async throws -> Value

    private let headStart: Duration
    private let discard: (Value) -> Void
    private var ways = [Way]()
    private var caller: CheckedContinuation<Value, any Error>?
    private var tasks = [Task<Void, Never>]()
    private var failures = [Int: any Error]()
    private var begun = 0
    private var telling = 0

    init(headStart: Duration, discard: @escaping (Value) -> Void) {
        self.headStart = headStart
        self.discard = discard
    }

    /// Where none comes through, one's failure is what is thrown: the first's,
    /// where it is not said whose.
    func run(_ ways: [Way], telling: Int = 0) async throws -> Value {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { caller in
                guard !Task.isCancelled, !ways.isEmpty else { return caller.resume(throwing: CancellationError()) }
                self.caller = caller
                self.ways = ways
                self.telling = telling
                begin(0)
            }
        } onCancel: {
            Task { @MainActor in self.end(.failure(CancellationError())) }
        }
    }

    private func begin(_ index: Int) {
        guard caller != nil, index == begun, index < ways.count else { return }
        begun += 1
        tasks.append(Task { await go(index) })
        guard index + 1 < ways.count else { return }
        tasks.append(
            Task {
                try? await Task.sleep(for: headStart)
                begin(index + 1)
            })
    }

    private func go(_ index: Int) async {
        do {
            let value = try await ways[index]()
            if caller == nil { discard(value) } else { end(.success(value)) }
        } catch {
            failures[index] = error
            begin(index + 1)
            if failures.count == ways.count, let why = failures[telling] { end(.failure(why)) }
        }
    }

    private func end(_ result: Result<Value, any Error>) {
        guard let caller else { return }
        self.caller = nil
        for task in tasks { task.cancel() }
        tasks = []
        caller.resume(with: result)
    }
}
