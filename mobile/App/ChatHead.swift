import SwiftUI

/// Whether the head of a chat is out of the way: it goes as somebody reads on, so that more words
/// fit, and comes back as they go up, as an upright iPhone's bar does by itself (`HeadGoes`). This is
/// for where the page does it: the tabs in the first row of a Duo's cover, and the bar of an iPhone on
/// its side, which takes a fifth of what is free for the words there.
struct ChatHead: Equatable {
    /// So far one goes one way before it is meant.
    static let meant: CGFloat = 24
    /// So near its beginning the room that the head leaves would bring that into sight, and the head back
    /// with it: there it stays.
    static let least: CGFloat = 80

    private(set) var isAway = false
    /// How far somebody went the one way since they went the other: down the conversation it is less than none.
    private var way: CGFloat = 0

    /// The rows went so far down the screen, which is toward older ones, and so much of the conversation
    /// is over it now.
    mutating func moved(_ rows: CGFloat, over: CGFloat) {
        way = (rows > 0) == (way > 0) ? way + rows : rows
        if way >= Self.meant { isAway = false }
        if way <= -Self.meant, over > Self.least { isAway = true }
    }

    /// Its beginning is in sight, or another conversation: the head is there.
    mutating func comes() { self = ChatHead() }
}

/// The head of a chat goes as one reads on, by the system's own means. Never where the page takes it away
/// itself: a bar that both have put away does not come back with its tabs.
struct HeadGoes: ViewModifier {
    let isOn: Bool

    func body(content: Content) -> some View {
        content.toolbarMinimizationBehavior(isOn ? .onScrollDown : .never, for: .navigationBar)
    }
}
