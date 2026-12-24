import MoonshipBridge
import SwiftUI

/// What comes next for a branch, by where it stands: the page's one main
/// action, and the other steps that can be taken now, for its menu.
enum ChangesSteps {
    enum Main: Hashable {
        case commit, push, open, view, delete, pull, update, replace
        /// Ends the operation Git paused, once nothing is in conflict.
        case goOn
        /// Has the agent settle what is in conflict.
        case hand
    }

    /// The main action, and whether it can be taken now. One that cannot
    /// says what waits, and the line over it why; nil where nothing waits.
    static func main(_ ship: ShipStatus) -> (step: Main, ready: Bool)? {
        if let paused = ship.paused {
            return paused.unresolved.isEmpty ? (.goOn, ship.step == "continue" && !waits(ship)) : (.hand, true)
        }
        let step: Main? =
            switch ship.step {
            case "commit": .commit
            case "push": .push
            case "open": .open
            case "view": .view
            case "delete": .delete
            case "pull": .pull
            case "update": .update
            case "replace": .replace
            case "none": nil
            default:
                // An older Moonship there says it with fewer steps.
                switch ship.next {
                case .commit: .commit
                case .push: .push
                case .open: .open
                case .view: .view
                case .delete: .delete
                case .none: nil
                }
            }
        if let step { return (step, step == .view || step == .delete || !waits(ship)) }
        if ship.files > 0 { return (.commit, false) }
        // Nowhere to push: no commit waits to be pushed.
        if ship.ahead > 0 && !ship.remoteless { return (.push, false) }
        if ship.published, ship.pr == nil, ship.commits?.list.isEmpty == false { return (.open, false) }
        return nil
    }

    /// The repository's own programs, such as its hooks, wait for a person
    /// to allow them on a computer: until then Git takes no step here.
    static func waits(_ ship: ShipStatus) -> Bool { ship.programs?.allowed == false }

    /// Why GitHub could not be asked for the branch's pull request, where
    /// the next step can be taken all the same. While Git waits in the middle
    /// of an operation, the reason is that and not GitHub's.
    static func missed(_ ship: ShipStatus) -> String? {
        guard ship.pr == nil, ship.paused == nil, !ship.reason.isEmpty, main(ship)?.ready == true else { return nil }
        return ship.reason
    }

    static func title(_ step: Main, _ ship: ShipStatus, taking count: Int) -> String {
        switch step {
        case .commit: commit(count)
        case .push: push(ship)
        case .open: String(localized: "Open Pull Request…")
        case .view: view(ship)
        case .delete: String(localized: "Delete Workspace…")
        case .pull: pull(ship)
        case .update: String(localized: "Update from \(Onward.base(ship))")
        case .replace: String(localized: "Push and Replace Remote Branch…")
        case .goOn: Onward.goOn(ship.paused?.operation ?? "merge")
        case .hand: String(localized: "Ask an Agent to Resolve the Conflicts")
        }
    }

    /// The same with the name of its repository as a button says it, where
    /// there are several: "Commit 3 Files in web…". The workspace is deleted
    /// as a whole.
    static func title(_ step: Main, _ ship: ShipStatus, taking count: Int, in repository: String?) -> String {
        let title = title(step, ship, taking: count)
        guard let name = repository, step != .delete else { return title }
        // A request has its repository's name before its number wherever it
        // is told of.
        if step == .view, let pull = ship.pr { return String(localized: "View #\(String(pull.number)) in \(name)") }
        return RepositoryWords.step(title, in: name)
    }

    static func commit(_ count: Int) -> String {
        switch count {
        case 0: String(localized: "Commit")
        case 1: String(localized: "Commit 1 File…")
        default: String(localized: "Commit \(count) Files…")
        }
    }

    private static func push(_ ship: ShipStatus) -> String {
        switch ship.ahead {
        case ..<1: String(localized: "Push Branch")
        case 1: String(localized: "Push 1 Commit")
        default: String(localized: "Push \(ship.ahead) Commits")
        }
    }

    private static func pull(_ ship: ShipStatus) -> String {
        switch ship.behind {
        case ..<1: String(localized: "Pull")
        case 1: String(localized: "Pull 1 Commit")
        default: String(localized: "Pull \(ship.behind) Commits")
        }
    }

    private static func view(_ ship: ShipStatus) -> String {
        ship.pr.map { String(localized: "View #\(String($0.number))") } ?? String(localized: "View Pull Request")
    }

    // MARK: The menu

    enum Other: Hashable {
        case push, open, delete, amend
        case onward(OnwardStep)
        /// Every file into the next commit, or out of it.
        case all(Bool)
    }

    /// The other steps that can be taken now, in groups: the remote and the
    /// base, the commit, then what throws something away. While Git waits at
    /// a conflict only giving up is left.
    static func others(_ ship: ShipStatus, choice: ChangesBook.Choice, canDelete: Bool) -> [[Other]] {
        if ship.paused != nil { return ship.step.isEmpty ? [] : [[.onward(.abort)]] }
        let main = main(ship)?.step
        var far = [Other]()
        var near = [Other]()
        var gone = [Other]()
        if ship.ahead > 0, !ship.remoteless, main != .push, main != .replace, ship.behind == 0 { far.append(.push) }
        let whole = ship.published && ship.ahead == 0 && ship.pr == nil
        if whole, !ship.repo.isEmpty, main != .open, ship.commits?.list.isEmpty == false { far.append(.open) }
        if !ship.step.isEmpty {
            if ship.behind > 0, !ship.rewritten, main != .pull { far.append(.onward(.pull)) }
            if ship.baseNew > 0, main != .update { far.append(.onward(.update)) }
            if !ship.remote.isEmpty { far.append(.onward(.fetch)) }
            // Commits others may have already are not made anew from here.
            if ship.baseNew > 0, !ship.published { far.append(.onward(.rebase)) }
        }
        if ship.files > 0, ship.changes != nil { near.append(.all(!choice.whole)) }
        if ship.commits?.list.isEmpty == false || ship.ahead > 0 { near.append(.amend) }
        if ship.keptStash != nil { near.append(.onward(.restore)) }
        if ship.files > 0, !ship.step.isEmpty { gone.append(.onward(.discard)) }
        if canDelete, main != .delete { gone.append(.delete) }
        return [far, near, gone].filter { !$0.isEmpty }
    }

    static func title(_ step: Other, _ ship: ShipStatus) -> String {
        switch step {
        case .push: push(ship)
        case .open: String(localized: "Open Pull Request…")
        case .delete: String(localized: "Delete Workspace…")
        case .amend: String(localized: "Amend Last Commit…")
        case .all(true): String(localized: "Stage All")
        case .all(false): String(localized: "Unstage All")
        case .onward(.pull): pull(ship)
        case .onward(.update): String(localized: "Update from \(Onward.base(ship))")
        case .onward(.rebase): String(localized: "Rebase onto \(Onward.base(ship))…")
        case .onward(.fetch): String(localized: "Fetch from \(ship.remote)")
        case .onward(.restore): String(localized: "Restore What You Kept")
        case .onward(.discard): String(localized: "Discard All Changes…")
        case .onward(.abort): Onward.abortStep(ship.paused?.operation ?? "merge")
        case .onward(.continue): Onward.goOn(ship.paused?.operation ?? "merge")
        case .onward(.replace): String(localized: "Push and Replace Remote Branch…")
        }
    }

    static func symbol(_ step: Other) -> String {
        switch step {
        case .push: "arrow.up"
        case .open: "arrow.triangle.pull"
        case .delete: "trash"
        case .amend: "pencil"
        case .all(true): "checkmark.circle"
        case .all(false): "circle"
        case .onward(.pull): "arrow.down"
        case .onward(.update): "arrow.triangle.merge"
        case .onward(.rebase): "arrow.up.to.line"
        case .onward(.fetch): "arrow.clockwise"
        case .onward(.restore): "tray.and.arrow.up"
        case .onward(.discard): "arrow.uturn.backward"
        case .onward(.abort): "xmark.circle"
        case .onward(.continue): "arrow.right"
        case .onward(.replace): "arrow.up"
        }
    }

    static func destroys(_ step: Other) -> Bool {
        switch step {
        case .delete, .onward(.discard), .onward(.abort): true
        default: false
        }
    }
}
