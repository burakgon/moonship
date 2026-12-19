import MoonshipBridge
import SwiftUI

/// The steps of 0.29 that take a branch the rest of the way, as the window's
/// Changes names them: pull, update from the base, go on with or abort an
/// operation Git paused, settle a file in conflict with Undo, and discard
/// with Undo. Each is asked of the computer with the key of the preview it
/// was built from; "changed while you were asked" shows the fresh state.
enum OnwardStep: Hashable {
    case pull, update, `continue`, abort, discard, fetch, restore, replace
    /// "Rebase onto main…" (0.31): the update, by rebasing.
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

/// What the person is asked before a step changes the files, and the
/// request a yes sends: with the key of the preview it was built from.
struct OnwardQuestion: Identifiable {
    let step: OnwardStep
    let words: [String]
    let title: String
    let message: String
    let button: String
    var id: String { words.joined(separator: " ") }
}

enum Onward {
    /// The step's button, beside the steps of before.
    static func label(_ step: String, _ ship: ShipStatus) -> String? {
        switch step {
        case "pull":
            ship.behind == 1 ? String(localized: "Pull 1 commit") : String(localized: "Pull \(ship.behind) commits")
        case "update": String(localized: "Update from \(plain(ship.baseFrom.isEmpty ? ship.base : ship.baseFrom))")
        case "continue":
            String(localized: "Continue \(ship.paused.map { operationWord($0.operation) } ?? String(localized: "merge"))")
        case "replace": String(localized: "Push (Replaces the Remote Branch)…")
        default: nil
        }
    }

    static func plain(_ name: String) -> String {
        name.hasPrefix("refs/heads/") ? String(name.dropFirst(11)) : name
    }

    static func operationWord(_ operation: String) -> String {
        switch operation {
        case "rebase": String(localized: "rebase")
        case "cherry-pick": String(localized: "cherry-pick")
        case "revert": String(localized: "revert")
        default: String(localized: "merge")
        }
    }

    /// "Merging origin/main into cover-lines", as the window says what Git does.
    static func doing(_ paused: ShipStatus.Paused, branch: String) -> String {
        let branch = plain(paused.branch.isEmpty ? branch : paused.branch)
        let onto = plain(paused.onto)
        switch paused.operation {
        case "rebase": return onto.isEmpty ? String(localized: "Rebasing \(branch)") : String(localized: "Rebasing \(branch) onto \(onto)")
        case "cherry-pick": return String(localized: "Picking a commit onto \(branch)")
        case "revert": return String(localized: "Reverting a commit on \(branch)")
        default: return onto.isEmpty ? String(localized: "Merging into \(branch)") : String(localized: "Merging \(onto)")
        }
    }

    /// The two sides by Git's names: a rebase puts the branch's commits on
    /// top of the other, so Git's "ours" is then the other's.
    static func sides(_ paused: ShipStatus.Paused, branch: String) -> (ours: String, theirs: String) {
        let branch = plain(paused.branch.isEmpty ? branch : paused.branch).nilIfEmpty ?? "HEAD"
        let onto: String =
            switch paused.operation {
            case "merge", "rebase": plain(paused.onto).nilIfEmpty ?? String(localized: "Incoming")
            case "cherry-pick": String(localized: "Picked")
            default: String(localized: "Revert")
            }
        return paused.operation == "rebase" ? (onto, branch) : (branch, onto)
    }

    /// The ways a file's row settles it: each side's whole file where both
    /// have one, else the deletion and the file.
    static func takes(_ paused: ShipStatus.Paused, path: String, branch: String) -> [(String, String)] {
        let kind = paused.kinds[path] ?? "both-changed"
        let sides = sides(paused, branch: branch)
        let ours = !["deleted-by-us", "added-by-them", "both-deleted"].contains(kind)
        let theirs = !["deleted-by-them", "added-by-us", "both-deleted"].contains(kind)
        if ours && theirs {
            return [(String(localized: "Use \(sides.ours)"), "ours"), (String(localized: "Use \(sides.theirs)"), "theirs")]
        }
        var takes = [(String(localized: "Keep Deleted"), "delete")]
        if kind != "both-deleted" { takes.append((String(localized: "Keep the File"), "keep")) }
        return takes
    }

    static func took(_ settled: ShipStatus.Paused.Settled, _ paused: ShipStatus.Paused, branch: String) -> String {
        let sides = sides(paused, branch: branch)
        switch settled.took {
        case "deleted": return String(localized: "Kept deleted")
        case "edited": return String(localized: "Resolved")
        case "ours": return String(localized: "Took \(sides.ours)")
        default: return String(localized: "Took \(sides.theirs)")
        }
    }

    /// The message handed to the workspace's agent, in the window's words.
    static func conflictWords(_ paused: ShipStatus.Paused, branch: String) -> String {
        let branch = plain(paused.branch.isEmpty ? branch : paused.branch)
        let onto = plain(paused.onto)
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

/// The part of Changes for an operation Git paused: what it does, each file
/// in conflict with the side to use, those settled with Undo, and Hand to
/// the Agent, Continue and Abort.
struct PausedSection: View {
    let paused: ShipStatus.Paused
    let branch: String
    let busy: Bool
    let settle: (String, String) -> Void
    let hand: () -> Void
    let take: (OnwardStep) -> Void

    var body: some View {
        let open = paused.unresolved
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Ink.failed)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: Onward.doing(paused, branch: branch)).font(.subheadline.weight(.semibold))
                    Text(
                        open.isEmpty
                            ? String(localized: "Nothing is in conflict any more.")
                            : open.count == 1
                                ? String(localized: "1 file in conflict")
                                : String(localized: "\(open.count) files in conflict")
                    )
                    .font(.footnote).foregroundStyle(Ink.secondary)
                }
            }
            ForEach(open, id: \.self) { path in
                VStack(alignment: .leading, spacing: 6) {
                    Text(verbatim: path).font(.subheadline).lineLimit(2).truncationMode(.head)
                    HStack(spacing: 8) {
                        ForEach(Onward.takes(paused, path: path, branch: branch), id: \.1) { take in
                            Button(take.0) { settle(path, take.1) }
                                .buttonStyle(.bordered).controlSize(.small).disabled(busy)
                                .accessibilityIdentifier("conflict-\(take.1)-" + path)
                        }
                    }
                }
                .padding(.vertical, 4)
            }
            ForEach(paused.settled, id: \.path) { settled in
                HStack(spacing: 8) {
                    Text(verbatim: settled.path).font(.subheadline).lineLimit(1).truncationMode(.head)
                    Spacer(minLength: 4)
                    Text(verbatim: Onward.took(settled, paused, branch: branch)).font(.footnote)
                        .foregroundStyle(Ink.secondary)
                    if settled.undo {
                        Button("Undo") { settle(settled.path, "undo") }.font(.footnote.weight(.semibold))
                            .disabled(busy)
                    }
                }
            }
            HStack(spacing: 10) {
                Button("Hand to the Agent", action: hand).buttonStyle(.bordered)
                    .accessibilityIdentifier("conflict-hand")
                Spacer(minLength: 0)
                Button("Abort", role: .destructive) { take(.abort) }.buttonStyle(.bordered).disabled(busy)
                Button("Continue") { take(.continue) }.buttonStyle(.borderedProminent).disabled(busy || !open.isEmpty)
            }
            .controlSize(.small).padding(.top, 4)
        }
        .padding(12)
        .background(Ink.failed.opacity(0.08), in: .rect(cornerRadius: 12))
        .padding(.horizontal, 4).padding(.bottom, 8)
        .accessibilityIdentifier("changes-paused")
    }
}
