import SwiftUI

/// The words over a group of rows as every page sets them: as they are
/// written, half-bold and quiet, never in capitals. By themselves where a
/// page gives them their place; a list has them in `SectionTitle` and
/// `TitleRow`, a form in `CardTitle`.
struct HeadingWords: View {
    let words: Text

    init(_ words: Text) { self.words = words }
    init(_ words: LocalizedStringKey) { self.words = Text(words) }

    var body: some View {
        // Named: a header's own ink is dimmed already, and dimmed once more it
        // could not be read.
        words.font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
            .textCase(nil)
            .accessibilityAddTraits(.isHeader)
    }

    /// Over a group of a sheet that is no list.
    func overGroup() -> some View {
        frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 4).padding(.top, 14).padding(.bottom, 7)
    }
}

/// A list section's name in the list's own words, not a bar of colour:
/// "Context", "Running · 2". Put it in a `Section`'s header, where the page
/// has nothing at its foot.
struct SectionTitle: View {
    let title: Text

    init(_ title: Text) { self.title = title }
    init(_ title: LocalizedStringKey) { self.title = Text(title) }

    var body: some View {
        HeadingWords(title)
            .listRowInsets(EdgeInsets(top: 12, leading: Measure.margin, bottom: 4, trailing: Measure.margin))
    }
}

/// The same words over rows that go down to a page's foot, as the first row of
/// their `Section`: they scroll with the rows and pass under the foot as they
/// do. A header of the list's own comes into sight in front of the foot.
struct TitleRow: View {
    let title: Text
    let first, close: Bool

    init(_ title: Text, first: Bool = false, close: Bool = false) {
        self.title = title
        self.first = first
        self.close = close
    }
    init(_ title: LocalizedStringKey, first: Bool = false, close: Bool = false) {
        self.init(Text(title), first: first, close: close)
    }

    var body: some View {
        HeadingWords(title).titleRow(first: first, close: close)
    }
}

extension View {
    /// Makes this the row over a group of rows; the `first` of its page has
    /// nothing over it to stand apart from, and is `close` to the bar and to
    /// its rows where the screen is short and one row more counts. A list
    /// makes no row lower than its `defaultMinListRowHeight`.
    func titleRow(first: Bool = false, close: Bool = false) -> some View {
        let room: (top: CGFloat, bottom: CGFloat) = !first ? (34, 4) : close ? (11, 3) : (16, 8)
        let side = Measure.margin
        return frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            .listRowInsets(.init(top: room.top, leading: side, bottom: room.bottom, trailing: side))
            .listRowSeparator(.hidden)
    }
}
