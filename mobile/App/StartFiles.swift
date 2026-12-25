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

/// Reads them of the computer once the field of its page asks for a file,
/// anew for each: who is at work in the project makes files meanwhile. What
/// is known is offered until then.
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
            if reads { return .init(words: String(localized: "Reading the project’s files…"), reads: true) }
            return files == nil ? .init(words: String(localized: "The project’s files could not be read.")) : nil
        }
    }

    let now: StartNow
    /// A file is being named.
    let asks: Bool
    @Binding var told: Told?

    private struct Asked: Equatable {
        let asks, able: Bool
        let connection: UUID?
        let files: [StartFiles]?
    }

    func body(content: Content) -> some View {
        let computer = now.computer
        let files = asks ? now.files : nil
        content.task(
            id: Asked(
                asks: asks, able: computer?.canInteract == true, connection: computer?.connectionID, files: files)
        ) {
            guard let files, let computer, computer.canInteract, let bridge = computer.bridge else { return }
            let before = told?.of == files && told?.computer == computer.id ? told?.files : nil
            @MainActor func keep(_ known: ChatFiles?, reads: Bool = false) {
                told = Told(computer: computer.id, of: files, files: known, reads: reads)
            }
            keep(before, reads: true)
            let all = try? await files.named(over: bridge) { own in
                if before == nil, !Task.isCancelled { keep(own, reads: true) }
            }
            if !Task.isCancelled { keep(all ?? before) }
        }
    }
}
