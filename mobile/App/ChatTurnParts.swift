import MoonshipBridge

/// What a turn tells of one Git repository of its project (docs/chat.md).
struct ChatTurnPart {
    /// Its id, its name in the project's list and its folder: empty where the
    /// project had it alone as the turn began.
    let id, name, folder: String
    /// How many files it changed there, as far as that was counted, and the way to the only
    /// one, where that is told (0.49).
    let files: Int?
    let file: String?
    let added, removed: Int
    /// A checkpoint of the files from before the turn is kept there.
    let kept: Bool
    /// Why none is.
    let why: String?
    /// The trees that its checkpoints kept as it began, which is its base
    /// where one is told, and as it ended.
    let began, ended: String?
}

/// What a turn changed in all repositories of its project together.
struct ChatTurnChange: Equatable {
    var files = 0
    var added = 0
    var removed = 0
    /// The name of the one file it changed, where it is one and its computer names it.
    var file: String?
    /// The names of those where it changed any, as a button says them, where
    /// the project has several.
    var within = [String]()

    /// What a file is called under an answer: its name alone.
    static func named(_ path: String) -> String {
        ReviewSource.visible(path.split(separator: "/").last.map(String.init) ?? path)
    }
}

/// The files of one repository, as going back to before a message finds them.
struct ChatFilesBack: Equatable {
    var name = ""
    var folder = ""
    /// Why they stay as they are, where no checkpoint of before is kept;
    /// empty where nothing says it.
    var stays: String?
    /// The chat works in it: there all that changed since goes back, and in
    /// the others what the turns that go had changed.
    var own = false
}

extension ChatItem {
    /// What a turn tells of each repository: of the one the chat's folder is
    /// in first, as a turn always told it, then of the others in the
    /// project's order.
    var parts: [ChatTurnPart] {
        func part(_ place: ChatValue?, _ counts: (String) -> ChatValue?) -> ChatTurnPart {
            func words(_ name: String) -> String? { place?[name]?.string.flatMap { $0.isEmpty ? nil : $0 } }
            return ChatTurnPart(
                id: words("id") ?? "", name: words("name") ?? "", folder: words("folder") ?? "",
                files: counts("files")?.int, file: words("file"), added: counts("add")?.int ?? 0, removed: counts("del")?.int ?? 0,
                kept: words("before") != nil, why: place?["why"]?.string,
                began: words("base") ?? words("before"), ended: words("after"))
        }
        let first = self["checkpoint"]
        return [part(first) { self[$0] }] + (first?["others"]?.array ?? []).map { one in part(one) { one[$0] } }
    }

    var changed: ChatTurnChange {
        let parts = parts
        return parts.reduce(into: ChatTurnChange()) { sum, part in
            guard let files = part.files, files > 0 else { return }
            sum.files += files
            sum.added += part.added
            sum.removed += part.removed
            sum.file = sum.files == 1 ? part.file.map(ChatTurnChange.named) : nil
            // The only one goes without its name.
            if parts.count > 1, !part.name.isEmpty { sum.within.append(short(part.name)) }
        }
    }

    /// What a button and a row under this turn call the repository of this
    /// name beside the others.
    func short(_ name: String) -> String { RepositoryWords.short(name, among: parts.map(\.name)) }
}

extension ChatFeed {
    /// What becomes of the files of each repository as a message and all
    /// after it go: each goes back to where the first of the turns that go
    /// began, among those it is told in. With one repository there is one,
    /// without a name.
    func filesBack(to message: ChatItem) -> [ChatFilesBack] {
        let here = hello?.folder ?? ""
        // Each by its folder; none is that of the one the chat works in,
        // which has no name in a turn from before the project had another.
        var all = [(folder: String?, one: ChatFilesBack)]()
        for turn in items where turn.kind == "turn" && turn.at > message.at {
            for (i, part) in turn.parts.enumerated() {
                let own = part.folder.isEmpty || i == 0 && FolderPath.holds(part.folder, here)
                let folder = own ? nil : part.folder
                guard let at = all.firstIndex(where: { $0.folder == folder }) else {
                    let stays = part.kept ? nil : part.why ?? ""
                    all.append((folder, ChatFilesBack(name: part.name, folder: part.folder, stays: stays, own: own)))
                    continue
                }
                if all[at].one.name.isEmpty { (all[at].one.name, all[at].one.folder) = (part.name, part.folder) }
            }
        }
        return all.map(\.one)
    }

    /// Which repositories the files can go back in, and why they stay in the
    /// others, in the words of the note that says so afterwards; nothing
    /// where there are not several.
    func saysWhereFilesGoBack(_ message: ChatItem) -> String? {
        let all = filesBack(to: message)
        let back = all.filter { $0.stays == nil }.map(\.name)
        guard all.count > 1, !back.isEmpty else { return nil }
        let names = RepositoryWords.listed(back)
        let goes =
            back.count == 1
            ? String(localized: "files.back.one %@", defaultValue: "The files can go back too, in \(names).")
            : String(localized: "The files can go back too, in \(names).")
        let stay = all.compactMap { one in
            one.stays.map { "Those in \(one.name) stay as they are" + ($0.isEmpty ? "." : ": " + $0) }
        }
        return ([goes] + stay.map { ChatWords.sentences(ReviewSource.visible($0)) }).joined(separator: " ")
    }

    /// What becomes of a person's own changes as the files go back in several
    /// repositories; nothing where there are not several.
    func saysWhatGoesBack(_ message: ChatItem) -> String? {
        let all = filesBack(to: message)
        guard all.count > 1 else { return nil }
        let back = all.filter { $0.stays == nil }
        let beside = back.filter { !$0.own }.map(\.name)
        let others = RepositoryWords.listed(beside)
        guard let own = back.first(where: \.own).map({ ReviewSource.visible($0.name) }) else {
            return beside.count == 1
                ? String(
                    localized: "files.undoes.one %@",
                    defaultValue:
                        "Take the Files Back Too undoes what this conversation changed in \(others). Files Git ignores stay as they are."
                )
                : String(
                    localized:
                        "Take the Files Back Too undoes what this conversation changed in \(others). Files Git ignores stay as they are."
                )
        }
        return switch beside.count {
        case 0:
            String(
                localized:
                    "Take the Files Back Too also undoes what changed in \(own) since then, yours included. Files Git ignores stay as they are."
            )
        case 1:
            String(
                localized: "files.undoes.one %@ %@",
                defaultValue:
                    "Take the Files Back Too also undoes what changed in \(own) since then, yours included, and in \(others) what this conversation changed. Files Git ignores stay as they are."
            )
        default:
            String(
                localized:
                    "Take the Files Back Too also undoes what changed in \(own) since then, yours included, and in \(others) what this conversation changed. Files Git ignores stay as they are."
            )
        }
    }
}

extension RepositoryWords {
    /// Where a turn changed files, for the button under an answer: "6 files
    /// in web and server", or of one file its name. Where there is no room for the
    /// names, how many there are.
    static func files(_ change: ChatTurnChange, named: Bool = true, file: String? = nil) -> String {
        let files = file ?? files(change.files)
        guard let first = change.within.first else { return files }
        if change.within.count == 1 { return named ? step(files, in: first) : files }
        guard named, change.within.count == 2 else {
            return String(localized: "\(change.files) files in \(change.within.count) repositories")
        }
        return step(files, in: together(change.within))
    }
}
