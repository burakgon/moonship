import SwiftUI

/// The convention for a page's other actions: everything but its one main
/// action goes in the system's "…" menu at the bar's end, each by name
/// ("Pull", "Rename…", "Delete…"), grouped with `Section` and `ControlGroup`.
/// No icon-only button stands beside it for the same thing.
///
///     .toolbar {
///         ToolbarItem(placement: .topBarTrailing) { NewTabMenu() }
///         PageMenu {
///             Button("Rename…", systemImage: "pencil") { … }
///         }
///     }
struct PageMenu<Items: View>: ToolbarContent {
    @ViewBuilder let items: Items

    init(@ViewBuilder items: () -> Items) { self.items = items() }

    var body: some ToolbarContent {
        ToolbarOverflowMenu { items }
    }
}
