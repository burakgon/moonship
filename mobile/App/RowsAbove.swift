import MoonshipBridge
import QuartzCore

/// What is above the screen of Claude Code, all at once.
///
/// It keeps its conversation to itself, and shows as much of it as its screen has rows: what is
/// above comes as the wheel is turned, a few rows each time, and each time takes the way to the
/// computer and back. Under a finger the text stands still for that. So the computer is asked
/// what it shows on hundreds of rows (`Request.above`): as soon as its screen has come to rest,
/// so that a finger finds them here; and as a finger comes down, where the text has gone on since.
@MainActor
final class RowsAbove {
    /// As many as a screen can have.
    private static let most: UInt16 = 512
    /// So long the screen stands before it is asked for, and so long it is waited for that.
    private static let still = 0.6
    private static let patience = 2.5

    private weak var terminal: Terminal?
    private var columns: UInt16 = 0
    private weak var painter: GridPainter?
    private var rows: [DrawnRow]?
    /// Its text begins there: it is shorter than that screen.
    private(set) var isWhole = false
    private var task: Task<Void, Never>?
    private var told = [([DrawnRow]?) -> Void]()
    /// When the screen changed last, and since when it is looked at.
    private var changed: TimeInterval = 0
    private var since: TimeInterval = 0
    private var isLooking = false
    /// What it showed as it was asked for by itself last: the same is not asked for again.
    private var seen: [UInt64]?
    private var asked = -TimeInterval.infinity
    /// How long it is not asked again by itself.
    private var pause: TimeInterval = 5

    var isAsking: Bool { task != nil }

    func forget() {
        task?.cancel()
        (task, rows, seen, terminal) = (nil, nil, nil, nil)
        finish(nil)
    }

    private func finish(_ rows: [DrawnRow]?) {
        let waits = told
        told = []
        for tell in waits { tell(rows) }
    }

    private func isFor(_ terminal: Terminal, _ painter: GridPainter, _ columns: UInt16) -> Bool {
        self.terminal === terminal && self.painter === painter && self.columns == columns
    }

    /// What is known of it.
    func rows(of terminal: Terminal, _ painter: GridPainter, columns: UInt16) -> [DrawnRow]? {
        isFor(terminal, painter, columns) ? rows : nil
    }

    /// Asks the computer, and tells `then` what it has: nil where that is nothing.
    func ask(
        _ terminal: Terminal, _ painter: GridPainter, columns: UInt16, then: (([DrawnRow]?) -> Void)? = nil
    ) {
        if !isFor(terminal, painter, columns) { forget() }
        (self.terminal, self.painter, self.columns) = (terminal, painter, columns)
        if let then { told.append(then) }
        guard task == nil else { return }
        asked = CACurrentMediaTime()
        task = Task { [weak self, weak terminal, weak painter] in
            let screen = await terminal?.above(rows: Self.most)
            guard let self, !Task.isCancelled else { return }
            task = nil
            guard let screen, let painter, screen.columns == columns else {
                pause = 30
                return finish(nil)
            }
            pause = 5
            let rows = painter.rows(of: screen)
            self.rows = rows
            isWhole = Self.isWhole(rows)
            finish(rows)
        }
    }

    /// Many blank rows between a text and what stands at the foot: it goes on nowhere.
    private static func isWhole(_ rows: [DrawnRow]) -> Bool {
        var blank = 0
        for row in rows.drop(while: { $0.row.words == 0 }) {
            blank = row.row.words == 0 ? blank + 1 : 0
            if blank == 8 { return true }
        }
        return false
    }

    /// The screen changed, or has come into sight. `isReady` tells whether it can be asked for
    /// what is above it, and gives that as it is then.
    func look(isReady: @escaping @MainActor () -> (Terminal, GridPainter, Screen)?) {
        changed = CACurrentMediaTime()
        guard !isLooking else { return }
        since = changed
        later(Self.still, isReady)
    }

    private func later(_ seconds: TimeInterval, _ isReady: @escaping @MainActor () -> (Terminal, GridPainter, Screen)?) {
        isLooking = true
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
            guard let self else { return }
            isLooking = false
            let now = CACurrentMediaTime()
            // One that is at work never stands: what is above it is asked for once.
            if now - changed < Self.still - 0.01, rows != nil || now - since < Self.patience {
                return later(max(0.05, Self.still - (now - changed)), isReady)
            }
            guard task == nil, let (terminal, painter, screen) = isReady() else { return }
            let isNew = !isFor(terminal, painter, screen.columns)
            let grid = painter.rows(of: screen)
            let words = grid.map(\.row.words)
            guard isNew || seen != words && now - asked > pause else { return }
            if !isNew, let rows, ReelText.fits(rows, grid) { return }
            ask(terminal, painter, columns: screen.columns)
            seen = words
        }
    }
}
