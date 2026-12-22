import SwiftUI

extension EnvironmentValues {
    /// The page was pushed over another of its stack: the way back stands in
    /// the bar already, and nothing there is to be closed.
    @Entry var pushedPage = false
}

/// A sheet's name, and its way out.
struct SheetTitle: ViewModifier {
    let title: LocalizedStringKey

    func body(content: Content) -> some View {
        content.navigationTitle(title).navigationBarTitleDisplayMode(.inline).closesSheet()
    }
}

/// The way out of a sheet, on its first page alone: one pushed over it has
/// the way back.
private struct SheetClose: ViewModifier {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pushedPage) private var pushed

    func body(content: Content) -> some View {
        content.toolbar {
            if !pushed {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
                }
            }
        }
    }
}

extension View {
    func sheetTitle(_ title: LocalizedStringKey) -> some View { modifier(SheetTitle(title: title)) }
    /// For a page that names itself, as the first of a sheet.
    func closesSheet() -> some View { modifier(SheetClose()) }
}
