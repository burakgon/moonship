import MoonshipBridge
import SwiftUI

/// The steps that take a branch the rest of the way, as the window's
/// Changes names them: pull, update from the base, go on with or abort an
/// operation Git paused, settle a file in conflict with Undo, and discard
/// with Undo. Each is asked of the computer with the key of the preview it
/// was built from; "changed while you were asked" shows the fresh state.
enum OnwardStep: Hashable {
    case pull, update, `continue`, abort, discard, fetch, restore, replace
    /// "Rebase onto main…": the update, by rebasing.
    case rebase

    var words: String {
        switch self {
        case .rebase: "update"
        case .replace: "push"
        case .pull: "pull"
        case .update: "update"
        case .continue: "continue"
        case .abort: "abort"
        case .discard: "discard"
        case .fetch: "fetch"
        case .restore: "restore"
        }
    }
}

enum Onward {
    /// A branch as a person calls it.
    static func plain(_ name: String) -> String {
        for start in ["refs/heads/", "origin/"] where name.hasPrefix(start) { return String(name.dropFirst(start.count)) }
        return name
    }

    /// The yes to a discard: by the keys of the files that were shown, each
    /// one's own, so that it holds while an agent writes others. As before,
    /// by the key of all that changed, where the computer gives no file a key
    /// (0.40) or where they are too many, as in the window.
    static func discarding(_ preview: ChatValue, _ whole: [String]) -> [String] {
        let files = preview["files"]?.array ?? []
        let keys = files.compactMap { $0["key"]?.string?.nilIfEmpty }
        guard whole.count == 3, (1...100).contains(files.count), keys.count == files.count else { return whole }
        let names = files.flatMap { [$0["from"], $0["path"]].compactMap { $0?.string?.nilIfEmpty } }
        return [whole[0], whole[1], keys.joined(separator: ","), "--"] + names
    }

    /// The branch this one started from.
    static func base(_ ship: ShipStatus?) -> String {
        guard let ship else { return "" }
        return plain(ship.baseFrom.isEmpty ? ship.base : ship.baseFrom)
    }

    /// The main action that ends an operation Git paused.
    static func goOn(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "Continue Rebase")
        case "cherry-pick": String(localized: "Continue Cherry-Pick")
        case "revert": String(localized: "Continue Revert")
        default: String(localized: "Continue Merge")
        }
    }

    static func continueQuestion(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "Continue the rebase?")
        case "cherry-pick": String(localized: "Continue the cherry-pick?")
        case "revert": String(localized: "Continue the revert?")
        default: String(localized: "Continue the merge?")
        }
    }

    /// The step that gives the operation up, in the menu; a question follows.
    static func abortStep(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "Abort Rebase…")
        case "cherry-pick": String(localized: "Abort Cherry-Pick…")
        case "revert": String(localized: "Abort Revert…")
        default: String(localized: "Abort Merge…")
        }
    }

    static func abortQuestion(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "Abort the rebase?")
        case "cherry-pick": String(localized: "Abort the cherry-pick?")
        case "revert": String(localized: "Abort the revert?")
        default: String(localized: "Abort the merge?")
        }
    }

    static func abort(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "Abort Rebase")
        case "cherry-pick": String(localized: "Abort Cherry-Pick")
        case "revert": String(localized: "Abort Revert")
        default: String(localized: "Abort Merge")
        }
    }

    /// What the operation brings in: a branch as a person calls it, or a
    /// commit's subject. The branch's own copy on the remote keeps its whole
    /// name, or both sides would have one.
    private static func other(_ paused: ShipStatus.Paused) -> String {
        let name = plain(paused.onto)
        return name == plain(paused.branch) ? paused.onto : name
    }

    /// "Merging main", "Rebasing onto main (2 of 5)", as the window says
    /// what Git does to the branch.
    static func doing(_ paused: ShipStatus.Paused) -> String {
        let onto = other(paused)
        let counted = paused.of > 1 && paused.at > 0
        switch paused.operation {
        case "rebase" where onto.isEmpty: return String(localized: "Rebasing")
        case "rebase":
            return counted
                ? String(localized: "Rebasing onto \(onto) (\(paused.at) of \(paused.of))")
                : String(localized: "Rebasing onto \(onto)")
        case "cherry-pick":
            return onto.isEmpty ? String(localized: "Cherry-picking") : String(localized: "Cherry-picking “\(onto)”")
        case "revert": return onto.isEmpty ? String(localized: "Reverting") : String(localized: "Reverting “\(onto)”")
        default: return onto.isEmpty ? String(localized: "Merging") : String(localized: "Merging \(onto)")
        }
    }

    /// The files that were in conflict since Git stopped. One that is settled
    /// is told apart by Git, and keeps its place here.
    static func files(_ paused: ShipStatus.Paused) -> [String] {
        Set(paused.conflicts + paused.unresolved + paused.settled.map(\.path))
            .sorted { $0.utf8.lexicographicallyPrecedes($1.utf8) }
    }

    /// The two sides by Git's names: a rebase puts the branch's commits on
    /// top of the other, so Git's "ours" is then the other's.
    static func sides(_ paused: ShipStatus.Paused, branch: String) -> (ours: String, theirs: String) {
        let branch = plain(paused.branch.isEmpty ? branch : paused.branch).nilIfEmpty ?? "HEAD"
        let onto: String =
            switch paused.operation {
            case "merge", "rebase": other(paused).nilIfEmpty ?? String(localized: "Incoming")
            case "cherry-pick": String(localized: "Picked")
            default: String(localized: "Revert")
            }
        return paused.operation == "rebase" ? (onto, branch) : (branch, onto)
    }

    /// The ways a file's row settles it, the branch's own side first: each
    /// side's whole file where both have one, else the file and its deletion.
    static func takes(_ paused: ShipStatus.Paused, path: String, branch: String) -> [(String, String)] {
        let kind = paused.kinds[path] ?? "both-changed"
        let sides = sides(paused, branch: branch)
        if both(kind) {
            let ours = (String(localized: "Take \(sides.ours)"), "ours")
            let theirs = (String(localized: "Take \(sides.theirs)"), "theirs")
            return paused.operation == "rebase" ? [theirs, ours] : [ours, theirs]
        }
        let gone = (String(localized: "Delete It"), "delete")
        return kind == "both-deleted" ? [gone] : [(String(localized: "Keep the File"), "keep"), gone]
    }

    /// Both sides have the file.
    private static func both(_ kind: String) -> Bool {
        !["deleted-by-us", "added-by-them", "deleted-by-them", "added-by-us", "both-deleted"].contains(kind)
    }

    /// Whether the file is in its folder, whatever stands in it.
    static func stands(_ path: String, _ paused: ShipStatus.Paused) -> Bool {
        if !paused.unresolved.contains(path), let settled = paused.settled.first(where: { $0.path == path }) {
            return settled.took != "deleted"
        }
        return paused.kinds[path] != "both-deleted"
    }

    /// How a file's conflict ended, in a word; none while it stands. Git
    /// itself knows only of those that were staged: of one whose markers are
    /// gone the word is said too.
    static func outcome(_ path: String, _ paused: ShipStatus.Paused, branch: String) -> String? {
        guard !paused.unresolved.contains(path) else { return nil }
        return paused.settled.first { $0.path == path }.map { took($0, paused, branch: branch) }
            ?? String(localized: "Resolved")
    }

    static func took(_ settled: ShipStatus.Paused.Settled, _ paused: ShipStatus.Paused, branch: String) -> String {
        let sides = sides(paused, branch: branch)
        switch settled.took {
        case "deleted": return String(localized: "Deleted")
        case "edited": return String(localized: "Resolved")
        case _ where !both(settled.kind): return String(localized: "Kept the file")
        case "ours": return String(localized: "Took \(sides.ours)")
        default: return String(localized: "Took \(sides.theirs)")
        }
    }

    /// The message handed to the workspace's agent, in the window's words.
    static func conflictWords(_ paused: ShipStatus.Paused, branch: String) -> String {
        let branch = plain(paused.branch.isEmpty ? branch : paused.branch)
        let onto = other(paused)
        let what: String =
            switch paused.operation {
            case "merge": onto.isEmpty ? "a merge into \(branch)" : "merging \(onto) into \(branch)"
            case "rebase": onto.isEmpty ? "a rebase of \(branch)" : "rebasing \(branch) onto \(onto)"
            case "cherry-pick": "a cherry-pick of “\(onto)” onto \(branch)"
            default: "a revert of “\(onto)” on \(branch)"
            }
        let step = paused.of > 1 && paused.at > 0 ? ", at commit \(paused.at) of \(paused.of)" : ""
        let files = paused.conflicts.isEmpty ? paused.unresolved : paused.conflicts
        let count = files.count == 1 ? "this file" : "these \(files.count) files"
        var listed = files.prefix(40).map { "- \($0)\n" }.joined()
        if files.count > 40 { listed += "- and \(files.count - 40) more\n" }
        var words = "Git paused \(what)\(step) because of conflicts in \(count):\n\(listed)"
        words +=
            "\nResolve each conflict so that the result keeps what both sides meant, remove the conflict markers, stage the files and run `git \(paused.operation) --continue`."
        if paused.operation != "merge" {
            words += " If it stops at another conflict, resolve that one the same way until it is done."
        }
        return words
    }
}

/// A file both sides changed: which side stays, by the branches' names, or
/// what became of it, with Undo. A press on it opens the file, to settle it
/// by hand.
struct ConflictRow: View {
    let path: String
    let paused: ShipStatus.Paused
    let branch: String
    /// It is being settled now, or waits its turn.
    var settling = false
    var enabled = true
    /// Opens the file; none where it is not there, or can't be opened here.
    var open: (() -> Void)?
    let settle: (String) -> Void
    @Environment(\.dynamicTypeSize) private var size

    private var settled: ShipStatus.Paused.Settled? {
        paused.unresolved.contains(path) ? nil : paused.settled.first { $0.path == path }
    }

    var body: some View {
        let stands = paused.unresolved.contains(path)
        VStack(alignment: .leading, spacing: 0) {
            if let open {
                Button(action: open) { file(stands) }.buttonStyle(.plain)
                    .accessibilityHint("Opens the file").accessibilityIdentifier("conflict-open-" + path)
            } else {
                file(stands)
            }
            if stands {
                SideButtons {
                    ForEach(Onward.takes(paused, path: path, branch: branch), id: \.1) { take in
                        Button { settle(take.1) } label: { Text(verbatim: take.0) }
                            .accessibilityIdentifier("conflict-\(take.1)-" + path)
                    }
                }
                .disabled(settling || !enabled)
            } else if settled?.undo == true {
                SideButtons {
                    Button("Undo") { settle("undo") }.accessibilityIdentifier("conflict-undo-" + path)
                }
                .disabled(settling || !enabled)
            }
        }
    }

    /// Its sign, its name and what became of it.
    private func file(_ stands: Bool) -> some View {
        HStack(spacing: 12) {
            StatusGlyph(state: stands ? .failed : .done, size: 18).frame(width: 24)
                .accessibilityLabel("In conflict").accessibilityHidden(!stands)
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 2) {
                    PathName(path: path)
                    outcome.lineLimit(2)
                }
                Spacer(minLength: 0)
            } else {
                PathName(path: path)
                Spacer(minLength: 8)
                outcome.lineLimit(1)
            }
        }
        .padding(.vertical, 9).frame(minHeight: Measure.target)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    /// What became of it, or that it is on its way.
    @ViewBuilder private var outcome: some View {
        if settling {
            ProgressView().controlSize(.small)
        } else if let words = Onward.outcome(path, paused, branch: branch) {
            Text(verbatim: words).font(.subheadline).foregroundStyle(Ink.secondary)
        }
    }
}

/// A row's small ways to answer it, on a line of their own where they fit,
/// one under another, on two lines at most, where a branch's name is long.
private struct SideButtons<Buttons: View>: View {
    @ViewBuilder let buttons: Buttons

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) { buttons.fixedSize() }.lineLimit(1)
            VStack(alignment: .leading, spacing: 8) { buttons }.lineLimit(2)
        }
        .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small)
        .font(.subheadline.weight(.medium)).tint(.primary).truncationMode(.middle)
        .padding(.leading, 36).padding(.bottom, 9)
    }
}
