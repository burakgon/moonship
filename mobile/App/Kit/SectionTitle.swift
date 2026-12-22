import SwiftUI

/// A list section's name in the list's own words, not a bar of colour:
/// "Waiting for you", "What happened". Put it in a `Section`'s header.
struct SectionTitle: View {
    let title: Text

    init(_ title: Text) { self.title = title }
    init(_ title: LocalizedStringKey) { self.title = Text(title) }

    var body: some View {
        // Named: the header's own ink is dimmed already, and dimmed again it
        // could not be read.
        title.font(.subheadline.weight(.semibold)).foregroundStyle(Color(uiColor: .secondaryLabel))
            .textCase(nil)
            .accessibilityAddTraits(.isHeader)
            .listRowInsets(EdgeInsets(top: 12, leading: Measure.margin, bottom: 4, trailing: Measure.margin))
    }
}

/// The same words over rows that go down to a page's foot, as the first row of
/// their `Section`: they scroll with the rows and pass under the foot as they
/// do. A header of the list's own comes into sight in front of the foot.
struct TitleRow: View {
    let title: Text

    init(_ title: Text) { self.title = title }
    init(_ title: LocalizedStringKey) { self.title = Text(title) }

    var body: some View {
        title.font(.subheadline.weight(.semibold)).foregroundStyle(Color(uiColor: .secondaryLabel)).titleRow()
    }
}

extension View {
    /// Makes this the row over a group of rows; the `first` of its page has
    /// nothing over it to stand apart from.
    func titleRow(first: Bool = false) -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
            .listRowInsets(
                EdgeInsets(
                    top: first ? 16 : 34, leading: Measure.margin, bottom: first ? 8 : 4, trailing: Measure.margin))
            .listRowSeparator(.hidden)
    }
}
