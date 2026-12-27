import MoonshipBridge
import SwiftUI

// What "@" on the page of new work names: the project's files as the work
// will find them there, those of each of its repositories by the way to it
// from where the agent starts.

/// The files of one of these, by the id of a workspace or of one repository
/// of it: as they are there now, or as they are on the branch that the work
/// starts from in it.
struct StartFiles: Hashable {
    let id: ProjectID
    /// The way there, such as "../server"; "" where the agent starts in it.
    var at = ""
    /// That branch by its key,
    var key: Data?
    /// or by its name, where the key is still to be asked for.
    var branch: String?

    func path(_ inside: String) -> String { at.isEmpty ? inside : at + "/" + inside }

    /// Asks the computer for them, and for the branch where only its name is
    /// known.
    fileprivate func paths(over bridge: Bridge) async throws -> [String] {
        var key = key
        if key == nil, let branch {
            guard let base = try await bridge.bases(of: id).bases.named(branch) else { throw WorkspaceIssue.changed }
            key = base.id
        }
        return try await bridge.files(of: id, on: key).map(path)
    }
}

extension [StartFiles] {
    /// The files of all of them, as a field offers them. The first has to be
    /// read, and is told as soon as it is; the rest are read a few at once,
    /// and named without another that cannot be.
    @MainActor func named(over bridge: Bridge, soon: (ChatFiles) -> Void) async throws -> ChatFiles {
        guard let first else { return await ChatFiles.of([]) }
        let own = try await first.paths(over: bridge)
        guard count > 1 else { return await ChatFiles.of(own) }
        await soon(ChatFiles.of(own))
        var parts = [Int: [String]]()
        await withTaskGroup(of: (Int, [String]?).self) { group in
            for (i, one) in dropFirst().enumerated() {
                if i >= 4, let part = await group.next() { parts[part.0] = part.1 }
                group.addTask { (i, try? await one.paths(over: bridge)) }
            }
            for await part in group { parts[part.0] = part.1 }
        }
        try Task.checkCancellation()
        return await ChatFiles.of(own + (0..<count - 1).flatMap { parts[$0] ?? [] })
    }
}

extension String {
    /// The names after "@" in it, each once, without what ends a sentence
    /// behind one.
    var filesNamed: [String] {
        guard contains("@") else { return [] }
        var all = [String]()
        for word in split(whereSeparator: \.isWhitespace) where word.hasPrefix("@") {
            var name = word.dropFirst()
            while let last = name.last, ".,;:!?)".contains(last) { name.removeLast() }
            if !name.isEmpty, !all.contains(String(name)) { all.append(String(name)) }
        }
        return all
    }
}

/// Reads them of the computer once the field of its page asks for a file,
/// anew for each: who is at work in the project makes files meanwhile. What
/// is known is offered until then. Where the words name files already they are
/// looked up again wherever the work goes instead, and those that are not
/// there are told.
struct StartNames: ViewModifier {
    /// As a computer told them.
    struct Told {
        let computer: UUID
        let of: [StartFiles]
        /// None before the first are here, and where they did not come.
        var files: ChatFiles?
        /// They are on their way.
        var reads = false

        /// What there is to say of them where none can be offered.
        var note: FieldSuggestions.Note? {
            reads ? .reading : files == nil ? .failed : nil
        }
    }

    let now: StartNow
    /// A file is being named.
    let asks: Bool
    /// Those the words name.
    let names: [String]
    @Binding var told: Told?

    private struct Asked: Equatable {
        let asks, able: Bool
        let connection: UUID?
        let files: [StartFiles]?
    }

    private struct Sought: Equatable {
        let names: [String]
        let goals: StartGoals
        let computer, connection: UUID?
        let files: [StartFiles]?
        let able: Bool
    }

    func body(content: Content) -> some View {
        let computer = now.computer
        let able = computer?.canInteract == true
        let files = asks || !names.isEmpty ? now.files : nil
        content.task(id: Asked(asks: asks, able: able, connection: computer?.connectionID, files: files)) {
            guard let files, let computer, computer.canInteract, let bridge = computer.bridge else { return }
            let last = told?.of == files && told?.computer == computer.id ? told : nil
            let before = last?.files
            guard asks || before == nil || last?.reads == true else { return }
            @MainActor @discardableResult func keep(_ known: ChatFiles?, reads: Bool = false) -> Told {
                let now = Told(computer: computer.id, of: files, files: known, reads: reads)
                told = now
                return now
            }
            keep(before, reads: true)
            let all = try? await files.named(over: bridge) { own in
                if before == nil, !Task.isCancelled { keep(own, reads: true) }
            }
            if !Task.isCancelled { await lookUp(in: keep(all ?? before)) }
        }
        .task(
            id: Sought(
                names: names, goals: now.goals, computer: computer?.id, connection: computer?.connectionID,
                files: files, able: able)
        ) {
            // One press can change more than one of these, and only the first of
            // the changes in a frame begins this: it waits for the others.
            try? await Task.sleep(for: .milliseconds(50))
            if !Task.isCancelled { await lookUp(in: told) }
        }
    }

    private func lookUp(in told: Told?) async {
        let now = StartNow(now.fleet, turning: now.turning)
        let (here, lost) = await Self.lookedUp(now, in: told)
        if !Task.isCancelled { now.draft.looked(up: here, lost: lost) }
    }

    /// Which of the names are files where the work goes now, and which were
    /// some before and are none here. What was never one is no file's name, as
    /// a person's; and of a repository that is still to come nobody knows.
    private static func lookedUp(_ now: StartNow, in told: Told?) async -> (here: Set<String>, lost: [String]) {
        // More may have been written since these were asked for.
        let names = now.draft.sent == nil ? now.draft.words.filesNamed : []
        guard !names.isEmpty, !now.gone, let computer = now.computer else { return ([], []) }
        let known = names.filter(now.draft.filesNamed.contains)
        switch (now.goals.kind, now.goals.other) {
        case (.new, _): return ([], known)
        case (.none, _): return ([], await lost(known, in: now.goals.loose.folder ?? ".", on: computer))
        case (.project, .folder(let folder)?): return ([], await lost(known, in: folder.path, on: computer))
        case (.project, nil):
            guard let told, told.computer == computer.id, told.of == now.files, let files = told.files else {
                return ([], [])
            }
            let here = await files.those(of: names)
            return (here, told.reads ? [] : known.filter { !here.contains($0) })
        case (.project, _): return ([], [])
        }
    }

    /// Of a folder that is no project's nobody tells all that is in it: it is
    /// looked for these names alone.
    private static func lost(_ names: [String], in folder: String, on host: Computer) async -> [String] {
        guard !names.isEmpty, host.canInteract, let session = host.fileSession else { return [] }
        return await lost(names, in: folder) { above in
            do { return Set(try await session.files(in: above).1.map(\.name)) } catch {
                return await session.missing(above) ? [] : nil
            }
        }
    }

    /// `list`: what a folder has in it; nil where that is not known, and then
    /// nothing is said of what would be there.
    static func lost(
        _ names: [String], in folder: String, list: (String) async -> Set<String>?
    ) async -> [String] {
        var held = [String: Set<String>?]()
        var lost = [String]()
        for name in names {
            let path = FolderPath.join(folder, name.hasSuffix("/") ? String(name.dropLast()) : name)
            let above = FolderPath.above(path)
            if held[above] == nil { held[above] = .some(await list(above)) }
            if let there = held[above] ?? nil, !there.contains(FolderPath.name(path)) { lost.append(name) }
        }
        return lost
    }

    /// "Not there: @src/view.rs, @notes.md"
    static func words(lost names: [String], bundle: Bundle = .main) -> String {
        let all = names.map { "@" + ReviewSource.visible($0) }.joined(separator: ", ")
        return String(localized: "Not there: \(all)", bundle: bundle)
    }
}
