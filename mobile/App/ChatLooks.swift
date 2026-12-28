import SwiftUI
import UIKit

// How the words of the chats read: their size, that of code, the room between lines and the letters. Kept on this
// phone, for all of its chats.

struct ChatLooks: Codable, Equatable {
    enum Code: String, Codable, CaseIterable { case smaller, same, larger }
    enum Spacing: String, Codable, CaseIterable { case tight, usual, wide }

    /// In percent of the phone's own size.
    var size = 100
    var code = Code.same
    var spacing = Spacing.usual
    var serif = false
    /// Long lines of code go on in the next; else the code moves sideways.
    var wrap = true

    static let sizes = 80...200, step = 5

    var scale: CGFloat { CGFloat(size) / 100 }
    var codeScale: CGFloat {
        switch code {
        case .smaller: 0.85
        case .same: 1
        case .larger: 1.2
        }
    }
    /// Between the lines of words, over the font's own.
    var leading: CGFloat {
        switch spacing {
        case .tight: 0
        case .usual: ChatType.leading
        case .wide: 7
        }
    }
    var design: Font.Design { serif ? .serif : .default }

    /// The size that two fingers ask for: in steps, and the phone's own holds for a moment.
    static func size(_ asked: CGFloat) -> Int {
        guard asked.isFinite else { return 100 }
        if (94...106).contains(asked) { return 100 }
        let one = Int((asked / CGFloat(step)).rounded()) * step
        return min(max(one, sizes.lowerBound), sizes.upperBound)
    }

    init() {}

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        size = min(max((try? c.decode(Int.self, forKey: .size)) ?? 100, Self.sizes.lowerBound), Self.sizes.upperBound)
        code = (try? c.decode(Code.self, forKey: .code)) ?? .same
        spacing = (try? c.decode(Spacing.self, forKey: .spacing)) ?? .usual
        serif = (try? c.decode(Bool.self, forKey: .serif)) ?? false
        wrap = (try? c.decode(Bool.self, forKey: .wrap)) ?? true
    }
}

extension EnvironmentValues {
    /// Only what a conversation says has them: the field and the pages around it stay as the phone's own.
    @Entry var chatLooks = ChatLooks()
}

/// A length in a chat's row that grows with the reader's text size, and with that of the chat.
@propertyWrapper struct ChatMetric: DynamicProperty {
    @ScaledMetric private var size: CGFloat
    @Environment(\.chatLooks) private var looks

    init(wrappedValue: CGFloat) { _size = ScaledMetric(wrappedValue: wrappedValue, relativeTo: .body) }

    var wrappedValue: CGFloat { size * looks.scale }
}

/// Two fingers on a chat make its words larger or smaller, and say in the middle how large they are.
@MainActor final class ChatPinch: NSObject {
    private weak var list: UIView?
    private let sign = UILabel()
    private var from: CGFloat = 100
    private var going: Task<Void, Never>?

    init(over list: UIView, on scroll: UIScrollView) {
        self.list = list
        super.init()
        scroll.addGestureRecognizer(UIPinchGestureRecognizer(target: self, action: #selector(pinched)))
        sign.textAlignment = .center
        sign.adjustsFontForContentSizeCategory = true
        sign.font = .monospacedDigitSystemFont(ofSize: 28, weight: .semibold)
        sign.textColor = .white
        sign.backgroundColor = UIColor.black.withAlphaComponent(0.72)
        sign.layer.cornerRadius = 16
        sign.layer.masksToBounds = true
        sign.accessibilityIdentifier = "chat-size"
    }

    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        switch pinch.state {
        case .began: from = CGFloat(Preferences.shared.looks.size)
        case .changed: take(from * pinch.scale)
        default: ends()
        }
    }

    func take(_ asked: CGFloat) {
        let size = ChatLooks.size(asked)
        if size != Preferences.shared.looks.size {
            Preferences.shared.looks.size = size
            if Preferences.shared.haptics, let list { UISelectionFeedbackGenerator(view: list).selectionChanged() }
        }
        guard let list else { return }
        going?.cancel()
        sign.text = Self.percent(size)
        sign.frame.size = CGSize(width: 112, height: 60)
        sign.center = CGPoint(x: list.bounds.midX, y: list.bounds.midY)
        sign.alpha = 1
        if sign.superview == nil { list.addSubview(sign) }
    }

    private func ends() {
        going?.cancel()
        going = Task { [sign] in
            try? await Task.sleep(for: .milliseconds(600))
            guard !Task.isCancelled else { return }
            UIView.animate(withDuration: UIAccessibility.isReduceMotionEnabled ? 0 : 0.2) { sign.alpha = 0 } completion: { _ in
                if sign.alpha == 0 { sign.removeFromSuperview() }
            }
        }
    }

    static func percent(_ size: Int) -> String { (Double(size) / 100).formatted(.percent.precision(.fractionLength(0))) }
}

/// The same as rows, under how much a chat shows.
struct ChatLooksRows: View {
    @Bindable private var kept = Preferences.shared

    var body: some View {
        HStack(spacing: 4) {
            Text("Text Size")
            Spacer()
            step(-ChatLooks.step, "minus", "Smaller").disabled(kept.looks.size <= ChatLooks.sizes.lowerBound)
            Button(ChatPinch.percent(kept.looks.size)) { kept.looks.size = 100 }
                .buttonStyle(.plain).monospacedDigit().frame(minWidth: 56, minHeight: Measure.target)
                .accessibilityIdentifier("chat-looks-size")
            step(ChatLooks.step, "plus", "Larger").disabled(kept.looks.size >= ChatLooks.sizes.upperBound)
        }
        Picker("Code Size", selection: $kept.looks.code) {
            Text("Smaller").tag(ChatLooks.Code.smaller)
            Text("As the Words").tag(ChatLooks.Code.same)
            Text("Larger").tag(ChatLooks.Code.larger)
        }
        .accessibilityIdentifier("chat-looks-code")
        Picker("Line Spacing", selection: $kept.looks.spacing) {
            Text("Tight").tag(ChatLooks.Spacing.tight)
            Text("Usual").tag(ChatLooks.Spacing.usual)
            Text("Wide").tag(ChatLooks.Spacing.wide)
        }
        .accessibilityIdentifier("chat-looks-spacing")
        Picker("Typeface", selection: $kept.looks.serif) {
            Text("The System’s").tag(false)
            Text("Serif").tag(true)
        }
        .accessibilityIdentifier("chat-looks-serif")
        Toggle("Wrap Code", isOn: $kept.looks.wrap).toggleStyle(GreenSwitch())
            .accessibilityIdentifier("chat-looks-wrap")
    }

    private func step(_ by: Int, _ symbol: String, _ name: LocalizedStringKey) -> some View {
        Button {
            kept.looks.size = min(max(kept.looks.size + by, ChatLooks.sizes.lowerBound), ChatLooks.sizes.upperBound)
        } label: {
            Image(systemName: symbol).frame(width: Measure.target, height: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).foregroundStyle(Brand.blue).accessibilityLabel(Text(name))
    }
}

/// How far the head of a long block has gone down in it, so that it stays in sight at the top of the chat.
@MainActor @Observable final class ChatHeadPlace { fileprivate(set) var down: CGFloat = 0 }

/// The head goes along with the finger by itself: its code is not drawn anew for that.
struct ChatHeadStays: ViewModifier {
    let place: ChatHeadPlace

    func body(content: Content) -> some View {
        content
            .background { if place.down > 0 { Rectangle().fill(Plane.raised).padding(-12) } }
            .offset(y: place.down)
    }
}

/// Stands behind a block of code, as large as it is, and tells its head where the top of the chat is in it.
struct ChatHeadMark: UIViewRepresentable {
    let place: ChatHeadPlace

    final class Mark: UIView {
        fileprivate var place: ChatHeadPlace?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { ChatHeadMark.all.add(self) } else { ChatHeadMark.all.remove(self) }
        }

        /// It came, or is of another height, where nobody scrolls.
        override func layoutSubviews() {
            super.layoutSubviews()
            Task { [weak self] in
                var over = self?.superview
                while let view = over, !(view is UICollectionView) { over = view.superview }
                if let list = over as? UICollectionView { ChatHeadMark.moved(list, top: list.adjustedContentInset.top) }
            }
        }
    }

    fileprivate static let all = NSHashTable<Mark>.weakObjects()
    /// As much of the block stays under its head.
    private static let least: CGFloat = 84

    func makeUIView(context: Context) -> Mark {
        let mark = Mark()
        mark.isUserInteractionEnabled = false
        mark.place = place
        return mark
    }
    func updateUIView(_ mark: Mark, context: Context) { mark.place = place }

    /// The list moved: `top` is where it begins to be read.
    static func moved(_ list: UIScrollView, top: CGFloat) {
        for mark in all.allObjects where mark.isDescendant(of: list) {
            let over = list.contentOffset.y + top - mark.convert(CGPoint.zero, to: list).y
            let down = max(0, min(over, mark.bounds.height - least))
            if let place = mark.place, abs(place.down - down) > 0.5 { place.down = down }
        }
    }
}
