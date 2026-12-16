import Foundation

/// What a new workspace may be called beside the ones its project has. The
/// computer checks the name again when it makes the workspace.
public struct WorkspaceNames: Sendable {
    /// What the list shows, in small letters, as the computer compares it.
    private var listed = Set<String>()
    private var folders = Set<String>()
    /// The same names as branches spell them.
    private var slugs = Set<String>()
    /// Branches that are there. Most are only in the project's own listing.
    private var branches = Set<String>()

    /// `refused` are names that the computer turned down although no list has
    /// them, such as one whose folder is still there without its branch.
    public init(
        _ workspaces: [ProjectWorkspace], root: String, project: WorkspaceProject? = nil, refused: Set<String> = []
    ) {
        branches = project?.taken ?? []
        for item in workspaces where item.root.utf8.elementsEqual(root.utf8) {
            listed.formUnion([item.name.lowercased(), item.branch.lowercased()])
            folders.insert(item.project.lowercased())
            slugs.insert(WorkspaceProject.slug(item.name))
            if item.branch.hasPrefix("ms/") { branches.insert(String(item.branch.dropFirst(3))) }
        }
        for name in refused {
            listed.insert(name.lowercased())
            slugs.insert(WorkspaceProject.slug(name))
        }
    }

    /// What a workspace for this task is called until somebody renames it.
    public static func title(for task: GitHubTask) -> String {
        let words = task.title.split { $0.isWhitespace || $0.unicodeScalars.contains(where: WorkspaceProject.unseen) }
        let kind = task.kind == .issue ? "Issue" : "PR"
        return String("\(kind) \(task.number) \(words.joined(separator: " "))".prefix(100))
            .trimmingCharacters(in: .whitespaces)
    }

    /// A name that is free, so that starting needs no typing. A hint is the
    /// title of a task. Its second workspace gets a number.
    public func suggestion(_ hint: String = "") -> String {
        let used = slugs.union(branches)
        let key = WorkspaceProject.slug(hint)
        if !key.isEmpty && !used.contains(key) { return hint }
        let (base, first) = key.isEmpty ? ("Workspace", 1) : (hint, 2)
        for number in first... {
            let suffix = " \(number)"
            var start = ""
            for character in base {
                guard start.utf8.count + String(character).utf8.count + suffix.utf8.count <= 64 else { break }
                start.append(character)
            }
            while start.last?.isWhitespace == true { start.removeLast() }
            let title = start + suffix
            if !used.contains(WorkspaceProject.slug(title)) { return title }
        }
        return "Workspace"
    }

    /// Why a workspace cannot have this name. In the folder of another one it
    /// gets no branch, so any writing will do.
    public func problem(_ text: String, sharing: Bool) -> WorkspaceIssue? {
        guard let title = WorkspaceProject.title(text) else { return .invalid }
        let slug = WorkspaceProject.slug(title)
        if !sharing && slug.isEmpty { return .invalid }
        let key = title.lowercased()
        if listed.contains(key) || sharing && folders.contains(key) || !sharing && branches.contains(slug) {
            return .conflict
        }
        return nil
    }
}
