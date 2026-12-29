import Foundation
import MoonshipBridge

/// What the sheet of a start's page opens on.
enum StartOpens: Hashable {
    /// All that can be begun in.
    case list
    /// Clone Repository…, with this in its field.
    case repositories(String)
    /// Open Folder…: asked first on which computer, where there are several.
    case folder
    /// The folders of a computer.
    case folders(UUID, FolderUse)
    /// Where a new folder goes.
    case path
}

/// What a folder is chosen for.
enum FolderUse: Hashable {
    /// To begin in it.
    case open
    /// For work in no project.
    case loose
    /// A new folder goes into it.
    case parent
    /// The project is in it already, where nobody found it.
    case there
    /// The project was moved to it.
    case moved
    /// The conversation of this Terminal goes on in it, where its own is gone: the note that says so.
    case chat(TerminalID, String)
}
