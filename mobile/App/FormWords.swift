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
        /// The folder of a computer that is opened as a project.
        case folder(UUID)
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
    /// What a computer did not take of a field, and why.
    private var refused = [Field: (words: String, why: String)]()
    /// The name and address of a computer that is there, as a sheet has them.
    @ObservationIgnored var computer: MorePages.Draft?
    /// The pages that one of More's opens over itself in a sheet.
    let pages = MorePages()
    /// What is chosen for a new tab, in the sheet that was opened for it last.
    var tab = TabChoice()
    /// What the window asks a name for, once the question's field has the
    /// words it starts with; nil once the window knows that it is away.
    var asking: NameAsked?
    /// The device that one of More's pages asks a name for, and what is
    /// written in that question.
    var naming: NamedDevice?
    var deviceName = ""

    /// What stands in a field; nil where nothing was written in it.
    subscript(field: Field) -> String? {
        get { fields[field] }
        set {
            fields[field] = newValue
            if newValue == nil { refused[field] = nil }
        }
    }

    /// Keeps in a field what the computer did not take, and why.
    func refuse(_ words: String, in field: Field, why: String) {
        fields[field] = words
        refused[field] = (words, why)
    }

    /// Why what stands in a field was refused, until something else does.
    func refusal(of field: Field) -> String? {
        refused[field].flatMap { $0.words == fields[field] ? $0.why : nil }
    }

    func binding(_ field: Field) -> Binding<String> {
        Binding(get: { self[field] ?? "" }, set: { self[field] = $0 })
    }
}
