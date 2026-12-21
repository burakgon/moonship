import SwiftUI

/// A list section's name in the list's own words, not a bar of colour:
/// "Waiting for you", "What happened". Put it in a `Section`'s header.
struct SectionTitle: View {
    let title: Text

    init(_ title: Text) { self.title = title }
    init(_ title: LocalizedStringKey) { self.title = Text(title) }

    var body: some View {
        title.font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
            .textCase(nil)
            .accessibilityAddTraits(.isHeader)
            .listRowInsets(EdgeInsets(top: 12, leading: Measure.margin, bottom: 4, trailing: Measure.margin))
    }
}
