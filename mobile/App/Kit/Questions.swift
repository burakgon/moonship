import SwiftUI

// The system's own questions, beside what they are about, in place of the
// sheets that asked them before: a name in a one-field alert, and a choice
// in a dialog at the row or the control that raised it. Each brings its
// "Cancel" ("Vazgeç"), so a screen only says what it asks and what answers it.

/// A one-field alert that asks for a name: "Cancel" and one confirming
/// answer, which is the default (Return gives it). Left empty, the field means
/// what `prompt` shows, so the confirm takes an empty name as "the default".
struct NameAlert<Item>: ViewModifier {
    let title: Text
    @Binding var item: Item?
    @Binding var text: String
    let prompt: Text
    let confirm: Text
    var message: Text?
    var confirmID: String?
    /// It is a name for a program: the keyboard changes nothing in it.
    var literal = false
    /// Whether what is written can be the name.
    var takes: (String) -> Bool = { _ in true }
    let onConfirm: (Item, String) -> Void

    func body(content: Content) -> some View {
        // The system's alert with an item has no form with both a `Text`
        // title and a message: present it from the item instead.
        let shown = Binding<Bool>(get: { item != nil }, set: { if !$0 { item = nil } })
        return content.inSystemInk {
            $0.alert(title, isPresented: shown, presenting: item) { item in
                TextField(text: $text, prompt: prompt) { prompt }
                    .textInputAutocapitalization(literal ? .never : nil).autocorrectionDisabled(literal)
                Button(role: .cancel) {} label: { Text("Cancel") }
                Button { onConfirm(item, text) } label: { confirm }
                .keyboardShortcut(.defaultAction)
                .disabled(!takes(text))
                .identified(confirmID)
            } message: { _ in
                if let message { message }
            }
        }
    }
}

/// A question beside the row or control it is about: a title, what goes
/// with the answer, the answers the caller gives, and "Cancel".
struct AskBeside<Item, Answers: View>: ViewModifier {
    let title: Text
    @Binding var item: Item?
    var message: Text?
    @ViewBuilder let answers: (Item) -> Answers

    func body(content: Content) -> some View {
        content.confirmationDialog(title, item: $item, titleVisibility: .visible) { item in
            answers(item)
            Button(role: .cancel) {} label: { Text("Cancel") }
        } message: { _ in
            if let message { message }
        }
    }
}

/// A question in the middle of the screen, where nothing on it is what is
/// asked about, as one from the bar's menu: a dialog's arrow would point at
/// whatever stands there.
struct AskInMiddle<Item, Answers: View>: ViewModifier {
    let title: Text
    @Binding var item: Item?
    var message: Text?
    @ViewBuilder let answers: (Item) -> Answers

    func body(content: Content) -> some View {
        let shown = Binding<Bool>(get: { item != nil }, set: { if !$0 { item = nil } })
        content.inSystemInk {
            $0.alert(title, isPresented: shown, presenting: item) { item in
                answers(item)
                Button(role: .cancel) {} label: { Text("Cancel") }
            } message: { _ in
                if let message { message }
            }
        }
    }
}

extension View {
    /// Asks in the system's alert outside this view's tint, which the alert
    /// writes the words of its blue answer in: the page's ink, black in the
    /// light look.
    func inSystemInk(@ViewBuilder _ ask: (Color) -> some View) -> some View {
        background { ask(.clear).tint(nil) }
    }

    /// Asks for a name while `item` holds what is named; gives it back with the name typed.
    func nameAlert<Item>(
        _ title: Text, item: Binding<Item?>, text: Binding<String>, prompt: Text, confirm: Text,
        message: Text? = nil, confirmID: String? = nil, literal: Bool = false,
        takes: @escaping (String) -> Bool = { _ in true }, onConfirm: @escaping (Item, String) -> Void
    ) -> some View {
        modifier(
            NameAlert(
                title: title, item: item, text: text, prompt: prompt, confirm: confirm, message: message,
                confirmID: confirmID, literal: literal, takes: takes, onConfirm: onConfirm))
    }

    /// Asks for a name while `isPresented` is on.
    func nameAlert(
        _ title: Text, isPresented: Binding<Bool>, text: Binding<String>, prompt: Text, confirm: Text,
        message: Text? = nil, confirmID: String? = nil, onConfirm: @escaping (String) -> Void
    ) -> some View {
        nameAlert(
            title, item: isPresented.asItem, text: text, prompt: prompt, confirm: confirm, message: message,
            confirmID: confirmID
        ) { _, name in onConfirm(name) }
    }

    /// Asks beside this view while `item` holds what is asked about.
    func askBeside<Item>(
        _ title: Text, item: Binding<Item?>, message: Text? = nil,
        @ViewBuilder answers: @escaping (Item) -> some View
    ) -> some View {
        modifier(AskBeside(title: title, item: item, message: message, answers: answers))
    }

    /// Asks beside this view while `isPresented` is on.
    func askBeside(
        _ title: Text, isPresented: Binding<Bool>, message: Text? = nil,
        @ViewBuilder answers: @escaping () -> some View
    ) -> some View {
        askBeside(title, item: isPresented.asItem, message: message) { _ in answers() }
    }

    /// Asks in the middle of the screen while `item` holds what is asked about.
    func askInMiddle<Item>(
        _ title: Text, item: Binding<Item?>, message: Text? = nil,
        @ViewBuilder answers: @escaping (Item) -> some View
    ) -> some View {
        modifier(AskInMiddle(title: title, item: item, message: message, answers: answers))
    }

    /// Asks in the middle of the screen while `isPresented` is on.
    func askInMiddle(
        _ title: Text, isPresented: Binding<Bool>, message: Text? = nil,
        @ViewBuilder answers: @escaping () -> some View
    ) -> some View {
        askInMiddle(title, item: isPresented.asItem, message: message) { _ in answers() }
    }
}

extension UIApplication {
    /// The system asks something over a window, or its question is still on
    /// its way out. As that ends it puts away whatever is asked in its place
    /// by then: the next one would stand there, and its answers do nothing.
    var isAsking: Bool { question != nil }

    /// The system's question that stands over a window.
    var question: UIAlertController? {
        connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).lazy.compactMap { window in
            var top = window.rootViewController
            while let next = top?.presentedViewController { top = next }
            return top as? UIAlertController
        }.first
    }
}

extension Binding where Value == Bool {
    /// The switch as an item that is there while it is on.
    fileprivate var asItem: Binding<Bool?> {
        Binding<Bool?>(
            get: { wrappedValue ? true : nil },
            set: { wrappedValue = $0 != nil })
    }
}
