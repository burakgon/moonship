import Foundation

// How near a name is to what was typed for it, as one number, the least the nearest: the same, begins so, a
// part of it begins so, has it inside, has its letters in order; and among those that are as near the shorter
// one, and the one that has it earlier. The window has the same (`app/talk/nearest.rs`).
//
// The rules and their cases are those of T3 Code's `searchRanking.ts`, under the MIT License: see
// LICENSE-T3CODE.

/// Words as every search of the app compares them (`CommandSearch`), made once and not at each letter that is
/// typed.
struct NearWords: Equatable, Sendable {
    let words: String
    fileprivate let letters: [UInt16]

    init(_ words: String) {
        self.words = words
        letters = Array(CommandSearch.normalize(words).precomposedStringWithCanonicalMapping.utf16)
    }

    var count: Int { letters.count }
}

enum Nearest {
    /// What each way of being near counts at least; one that is nil counts for nothing there.
    struct Counts: Sendable {
        /// The same, and one more where only the case or the marks differ.
        let same, begins: Int
        var part, inside, inOrder: Int?
        /// What parts of it stand after.
        let parted: Set<UInt16>
    }

    private static let step = 1000
    /// A name that is this much longer than another is not told from it.
    private static let longer = 64

    /// The name of a command, a file or a skill. Each way is a step of its own: how far on in a name something
    /// stands is weighed only against its like.
    static let name = Counts(
        same: 0, begins: step, part: 2 * step, inside: 3 * step, inOrder: 8 * step, parted: Set("-_/:".utf16))
    /// What one says of itself: after every name that has it.
    static let about = Counts(
        same: 4 * step, begins: 5 * step, part: 6 * step, inside: 7 * step, inOrder: nil, parted: Set(" -_/".utf16))

    /// How near a name is to what was `typed`; nil where it is not meant.
    static func score(_ name: NearWords, _ typed: NearWords, _ counts: Counts) -> Int? {
        let (all, want) = (name.letters, typed.letters)
        guard !all.isEmpty, !want.isEmpty else { return nil }
        let more = min(max(0, all.count - want.count), longer)
        func far(_ at: Int) -> Int { min(2 * at, step - 2 * longer) }
        if let first = place(of: want, in: all, from: 0, where: { _ in true }) {
            if first == 0 {
                guard all.count == want.count else { return counts.begins + more }
                return counts.same + (name.words == typed.words ? 0 : 1)
            }
            if let part = counts.part,
                let at = place(of: want, in: all, from: first, where: { counts.parted.contains(all[$0 - 1]) })
            {
                return part + far(at) + more
            }
            if let inside = counts.inside { return inside + far(first) + more }
        }
        guard let least = counts.inOrder, let apart = inOrder(want, in: all) else { return nil }
        return least + apart
    }

    private static func place(
        of want: [UInt16], in all: [UInt16], from start: Int, where fits: (Int) -> Bool
    ) -> Int? {
        guard all.count - want.count >= start else { return nil }
        return (start...all.count - want.count).first { at in
            all[at] == want[0] && fits(at) && all[at..<at + want.count].elementsEqual(want)
        }
    }

    /// How near the letters typed stand to one another, one after the other; nil where they are not all there.
    static func inOrder(_ want: [UInt16], in all: [UInt16]) -> Int? {
        var (first, last, between) = (-1, -1, 0)
        for letter in want {
            guard let at = all[(last + 1)...].firstIndex(of: letter) else { return nil }
            if first < 0 { first = at } else { between += at - last - 1 }
            last = at
        }
        let spread = last - first + 1 - want.count
        return 2 * first + 3 * between + spread + min(max(0, all.count - want.count), longer)
    }
}
