import Foundation
import MoonshipBridge

/// What is said of a piece of work before it is deleted: what nobody has any
/// more, what goes, and what stays. Where it has several repositories each
/// sentence names those it is about, up to three of them; with one nothing
/// has a name.
struct LossWords {
    var bundle = Bundle.main
    /// Those that the list has for it.
    var all = [ProjectRepository]()
    /// So many of the files that are lost have their names said.
    private static let shown = 4

    /// What is lost for good: what Git ignores, and what was made or changed
    /// beside the repositories, of which it knows nothing.
    func lost(_ plan: DeletionPreview) -> [String] {
        let parts = plan.repos
        let all = plan.lost.count + plan.more
        let atStake = parts.map { $0.lost.count + $0.more }.reduce(0, +)
        let ignored =
            switch parts.count {
            case 0 where plan.beside.isEmpty: files(plan.lost, of: all)
            case 0: nil as String?
            case 1: files(parts[0].lost, of: atStake)
            default: files(ofEach(parts), of: atStake)
            }
        return [
            ignored.map { String(localized: "Lost for good, as Git ignores them: \($0).", bundle: bundle) },
            files(plan.beside, of: all - atStake).map { files in
                parts.count > 1
                    ? String(
                        localized: "Lost for good, made or changed beside the repositories: \(files).", bundle: bundle)
                    : String(
                        localized: "Lost for good, made or changed beside the repository: \(files).", bundle: bundle)
            },
        ].compactMap { $0 }
    }

    /// The first of them, and how many there are besides those of `all`.
    private func files(_ names: [String], of all: Int) -> String? {
        guard !names.isEmpty else { return nil }
        let first = names.prefix(Self.shown).map(ReviewSource.visible).joined(separator: ", ")
        guard all > Self.shown else { return first }
        return String(localized: "\(first) and \(all - Self.shown) more", bundle: bundle)
    }

    /// Of each repository one before a second of any, by the repository they
    /// are in.
    private func ofEach(_ parts: [RepositoryLoss]) -> [String] {
        let turns = (0..<Self.shown).flatMap { turn in
            parts.indices.filter { turn < parts[$0].lost.count }.map { (part: $0, file: turn) }
        }
        return turns.prefix(Self.shown).sorted { ($0.part, $0.file) < ($1.part, $1.file) }
            .map { parts[$0.part].name + "/" + parts[$0.part].lost[$0.file] }
    }

    /// Those whose folder was gone before: the computer tells of the others
    /// alone, and nothing is deleted of these.
    private func missing(_ plan: DeletionPreview) -> [String] {
        guard plan.folder == "deleted", !plan.repos.isEmpty else { return [] }
        return all.filter { one in !plan.repos.contains { $0.id.word == one.id.word } }.map(\.name)
    }

    func gone(_ plan: DeletionPreview) -> String? {
        let names = missing(plan)
        guard let first = names.first.map(ReviewSource.visible) else { return nil }
        guard names.count == 1 else {
            return String(
                localized: "The folders of \(of(names)) are gone already: nothing of them is deleted.", bundle: bundle)
        }
        return endsInS(first)
            ? String(
                localized: "loss.gone.s %@",
                defaultValue: "\(first)’ folder is gone already: nothing of it is deleted.", bundle: bundle)
            : String(
                localized: "loss.gone %@",
                defaultValue: "\(first)’s folder is gone already: nothing of it is deleted.", bundle: bundle)
    }

    /// What becomes of the folder and the branch.
    func goes(_ plan: DeletionPreview) -> String {
        let branch = ReviewSource.visible(plan.branch)
        switch plan.folder {
        case "deleted" where plan.repos.count > 1: return goes(plan.repos)
        case "deleted" where !missing(plan).isEmpty: return goes(plan.repos[0])
        case "deleted" where plan.branch.isEmpty: return String(localized: "Its folder goes.", bundle: bundle)
        case "deleted" where plan.commits == 1:
            return String(
                localized: "Its folder goes. The branch \(branch) stays: 1 commit is nowhere else.", bundle: bundle)
        case "deleted" where plan.commits > 0:
            return String(
                localized: "Its folder goes. The branch \(branch) stays: \(plan.commits) commits are nowhere else.",
                bundle: bundle)
        case "deleted": return String(localized: "Its folder and its branch go.", bundle: bundle)
        case "missing": return String(localized: "Its folder is gone already.", bundle: bundle)
        case "shared": return String(localized: "The folder stays: another workspace uses it.", bundle: bundle)
        default: return String(localized: "The folder and everything in it stay where they are.", bundle: bundle)
        }
    }

    /// The same of the only one that is still there.
    private func goes(_ one: RepositoryLoss) -> String {
        let (name, branch) = (ReviewSource.visible(one.name), ReviewSource.visible(one.branch))
        if one.branch.isEmpty { return String(localized: "The folder of \(name) goes.", bundle: bundle) }
        guard one.commits > 0 else {
            return String(localized: "The folder and the branch of \(name) go.", bundle: bundle)
        }
        return String(
            localized: "The folder of \(name) goes. Its branch \(branch) stays: \(nowhere(one.commits)).",
            bundle: bundle)
    }

    private func nowhere(_ commits: Int) -> String {
        commits == 1
            ? String(localized: "1 commit is nowhere else", bundle: bundle)
            : String(localized: "\(commits) commits are nowhere else", bundle: bundle)
    }

    /// A branch goes with its folder unless it has commits that are nowhere
    /// else.
    private func goes(_ parts: [RepositoryLoss]) -> String {
        let with = parts.filter { !$0.branch.isEmpty }
        let (go, stay) = (with.filter { $0.commits == 0 }, with.filter { $0.commits > 0 })
        if go.count == parts.count {
            return String(localized: "The folders and branches of \(of(parts)) go.", bundle: bundle)
        }
        if with.isEmpty { return String(localized: "The folders of \(of(parts)) go.", bundle: bundle) }
        // Elsewhere than in their names they are one branch, and are said as one.
        let branches = Set(with.map(\.branch))
        let branch = branches.count == 1 ? branches.first.map(ReviewSource.visible) : nil
        let ends = [gone(go, branch), stays(stay, branch, also: !go.isEmpty)].compactMap { $0 }
        return String(localized: "Their folders go. \(ends.joined(separator: "; ")).", bundle: bundle)
    }

    private func gone(_ go: [RepositoryLoss], _ branch: String?) -> String? {
        guard let one = go.first else { return nil }
        if go.count == 1 {
            let (whose, name) = (whose(one), ReviewSource.visible(one.branch))
            return String(
                localized: "loss.one.goes %@ %@", defaultValue: "\(whose) branch \(name) goes too", bundle: bundle)
        }
        guard let branch else { return String(localized: "The branches of \(of(go)) go too", bundle: bundle) }
        return String(localized: "The branch \(branch) goes too \(within(go))", bundle: bundle)
    }

    /// `also`: after what is said of the branches that go.
    private func stays(_ stay: [RepositoryLoss], _ branch: String?, also: Bool) -> String? {
        guard let one = stay.first else { return nil }
        let nowhere = nowhere(stay.map(\.commits).reduce(0, +))
        if stay.count == 1 {
            let (whose, name) = (whose(one), ReviewSource.visible(one.branch))
            return also && branch != nil
                ? String(localized: "loss.stays %@ %@", defaultValue: "\(whose) stays: \(nowhere)", bundle: bundle)
                : String(
                    localized: "loss.one.stays %@ %@ %@", defaultValue: "\(whose) branch \(name) stays: \(nowhere)",
                    bundle: bundle)
        }
        guard let branch else {
            return also
                ? String(localized: "the branches of \(of(stay)) stay: \(nowhere)", bundle: bundle)
                : String(localized: "The branches of \(of(stay)) stay: \(nowhere)", bundle: bundle)
        }
        return also
            ? String(localized: "it stays \(within(stay)): \(nowhere)", bundle: bundle)
            : String(localized: "The branch \(branch) stays \(within(stay)): \(nowhere)", bundle: bundle)
    }

    /// What Git's stash keeps of what is not committed.
    func stash(_ plan: DeletionPreview) -> String? {
        guard plan.repos.count > 1 || !missing(plan).isEmpty else {
            guard plan.uncommitted > 0 else { return nil }
            return plan.uncommitted == 1
                ? String(localized: "1 uncommitted file is kept in Git’s stash.", bundle: bundle)
                : String(localized: "\(plan.uncommitted) uncommitted files are kept in Git’s stash.", bundle: bundle)
        }
        let with = plan.repos.filter { $0.uncommitted > 0 }
        guard !with.isEmpty else { return nil }
        let sum = with.map(\.uncommitted).reduce(0, +)
        guard with.count <= RepositoryWords.named else {
            return String(
                localized: "\(sum) uncommitted files of \(with.count) repositories are kept in Git’s stash.",
                bundle: bundle)
        }
        let each = RepositoryWords.listed(with.enumerated().map(counted), bundle: bundle)
        return sum == 1
            ? String(localized: "\(each) is kept in Git’s stash.", bundle: bundle)
            : String(localized: "\(each) are kept in Git’s stash.", bundle: bundle)
    }

    /// How many of one: the first says what they are.
    private func counted(_ at: Int, _ part: RepositoryLoss) -> String {
        let (count, name) = (part.uncommitted, ReviewSource.visible(part.name))
        guard at == 0 else {
            return String(localized: "loss.files %lld %@", defaultValue: "\(count) of \(name)", bundle: bundle)
        }
        return count == 1
            ? String(localized: "1 uncommitted file of \(name)", bundle: bundle)
            : String(localized: "\(count) uncommitted files of \(name)", bundle: bundle)
    }

    private func whose(_ part: RepositoryLoss) -> String {
        let name = ReviewSource.visible(part.name)
        return endsInS(name)
            ? String(localized: "loss.whose.s %@", defaultValue: "\(name)’", bundle: bundle)
            : String(localized: "loss.whose %@", defaultValue: "\(name)’s", bundle: bundle)
    }

    private func endsInS(_ name: String) -> Bool { name.lowercased().hasSuffix("s") }

    private func within(_ parts: [RepositoryLoss]) -> String {
        RepositoryWords.within(parts.map(\.name), bundle: bundle)
    }

    private func of(_ parts: [RepositoryLoss]) -> String { of(parts.map(\.name)) }

    private func of(_ all: [String]) -> String {
        guard all.count <= RepositoryWords.named else {
            return String(localized: "loss.of %lld", defaultValue: "\(all.count) repositories", bundle: bundle)
        }
        let names = RepositoryWords.listed(all, bundle: bundle)
        return String(localized: "loss.of %@", defaultValue: "\(names)", bundle: bundle)
    }
}

extension DeletedWorkspace {
    /// What its computer kept of it, by its names there; empty where nothing
    /// is left. Of several repositories a line for each that has something.
    var kept: [String] {
        func names(_ stash: String, _ branch: String) -> [String] {
            [stash, branch].filter { !$0.isEmpty }.map(ReviewSource.visible)
        }
        guard repos.count > 1 else { return names(stash, branch) }
        return repos.compactMap { one in
            let names = names(one.stash, one.branch)
            return names.isEmpty ? nil : RepositoryWords.of(one.name, names.joined(separator: ", "))
        }
    }
}
