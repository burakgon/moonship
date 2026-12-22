import SwiftUI

extension EnvironmentValues {
    /// The page was pushed over another of its stack: the way back stands in
    /// the bar already, and nothing there is to be closed.
    @Entry var pushedPage = false
}

/// A sheet's name, and its way out.
struct SheetTitle: ViewModifier {
    let title: LocalizedStringKey
    let closing: () -> Void

    func body(content: Content) -> some View {
        content.navigationTitle(title).navigationBarTitleDisplayMode(.inline).closesSheet(closing)
    }
}

/// The way out of a sheet, on its first page alone: one pushed over it has
/// the way back.
private struct SheetClose: ViewModifier {
    let closing: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pushedPage) private var pushed

    func body(content: Content) -> some View {
        content.toolbar {
            if !pushed {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") {
                        closing()
                        dismiss()
                    }
                    .keyboardShortcut(.cancelAction)
                }
            }
        }
    }
}

extension View {
    /// `closing`: what was written in it is put away with it.
    func sheetTitle(_ title: LocalizedStringKey, closing: @escaping () -> Void = {}) -> some View {
        modifier(SheetTitle(title: title, closing: closing))
    }
    /// For a page that names itself, as the first of a sheet.
    func closesSheet(_ closing: @escaping () -> Void = {}) -> some View { modifier(SheetClose(closing: closing)) }
}
