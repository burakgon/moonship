import MoonshipBridge
import SwiftUI

/// What is being written in the window's sheets, questions and forms. The app
/// lock takes them away, and an alert that is opened closes a sheet: the words
/// are the window's, and stand in them again. They go once they were used, or
/// put away by the one who wrote them.
@MainActor @Observable
final class FormWords {
    /// What a field asks for, and of what.
    enum Field: Hashable {
        /// What is looked for in the list that work begins in.
        case find
        /// The path of the folder that is made for it, by what it was before
        /// a word was written: another project's begins anew.
        case place(String)
        /// The session of a computer that is made, or gone to by its name.
        case session(UUID)
        /// What a tab, a workspace or a project is called from now on.
        case name(NameAsked)
        /// The address a computer is reached at directly.
        case direct(UUID)
        /// A text for a window, a page or a screen of a computer, by its id there.
        case screen(UUID, String)
    }

    private var fields = [Field: String]()
    /// The name and address of a computer that is there, as a sheet has them.
    @ObservationIgnored var computer: MorePages.Draft?
    /// The pages that one of More's opens over itself in a sheet.
    let pages = MorePages()
    /// What is chosen for a new tab, in the sheet that was opened for it last.
    var tab = TabChoice()
    /// The device that one of More's pages asks a name for, and what is
    /// written in that question.
    var naming: NamedDevice?
    var deviceName = ""

    /// What stands in a field; nil where nothing was written in it.
    subscript(field: Field) -> String? {
        get { fields[field] }
        set { fields[field] = newValue }
    }

    /// The path was used, or put away.
    func leavePlace() {
        fields = fields.filter { if case .place = $0.key { false } else { true } }
    }

    func binding(_ field: Field) -> Binding<String> {
        Binding(get: { self[field] ?? "" }, set: { self[field] = $0 })
    }
}
