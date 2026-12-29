import UIKit

/// Marks the words of a chat, as if all the texts of its list were one: a
/// finger is held on a word and goes on from there, with the handles, the
/// magnifier and the menu that the system has for it. It lies over the rows and
/// takes no touches: the list hears those, and links and buttons stay what they are.
///
/// The system's `UITextInteraction` would hear the fingers, too, but only those
/// that come down in the text itself; and a list that is one has no rows any
/// more for VoiceOver.
final class ChatMarkView: UIView, UITextInput, UIGestureRecognizerDelegate, UITextSelectionDisplayInteractionDelegate,
    @MainActor UIEditMenuInteractionDelegate
{
    /// Something begins to be marked, or nothing is marked any more.
    var turned: (_ stands: Bool) -> Void = { _ in }
    /// Puts words into the field as a quote, by the row they begin in; none
    /// where nothing can be written.
    var quotes: () -> ((_ words: String, _ row: String) -> Void)? = { nil }
    /// What can be done with a link of a row, and does it; none where nothing can.
    var links: (_ url: URL, _ row: String) -> (menu: ChatLinkMenu, act: (ChatLinkMenu.Act) -> Void)? = { _, _ in nil }
    let marks: ChatMarks
    private unowned let list: ChatCollectionView
    private var reading: Task<Void, Never>?
    private lazy var shown = UITextSelectionDisplayInteraction(textInput: self, delegate: self)
    private lazy var menu = UIEditMenuInteraction(delegate: self)
    private var isMenuThere = false
    private var menuWent: TimeInterval = 0
    private var loupe: UITextLoupeSession?
    private lazy var hold = UILongPressGestureRecognizer(target: self, action: #selector(held))
    /// It takes an end as soon as that is touched: later the list would scroll.
    private lazy var grip = UILongPressGestureRecognizer(target: self, action: #selector(gripped))
    /// A pointer marks what it is drawn over, without waiting.
    private lazy var drag = UIPanGestureRecognizer(target: self, action: #selector(dragged))

    /// What marks now.
    private struct Finger {
        /// This much stays marked, wherever it goes.
        let first, last: ChatMarks.Place
        /// From it to the end that it draws.
        var off = CGVector.zero
        /// Where it is, in what the list lies in: that does not scroll.
        var point: CGPoint
    }
    private var finger: Finger?
    private var queued = false
    private lazy var pull = EdgePull { [weak self] depth, seconds in self?.goOn(depth, seconds) }

    init(_ marks: ChatMarks, over list: ChatCollectionView) {
        self.marks = marks
        self.list = list
        super.init(frame: .zero)
        layer.zPosition = 1
        isAccessibilityElement = false
        accessibilityElementsHidden = true
        list.addSubview(self)
        addInteraction(shown)
        addInteraction(menu)
        shown.isActivated = false
        grip.minimumPressDuration = 0
        drag.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
        for one in [grip, hold, drag] {
            one.delegate = self
            list.addGestureRecognizer(one)
        }
        marks.changed = { [weak self] in self?.moved() }
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }

    // MARK: When the texts are read

    /// A finger came down that may mark something: where each character is takes a moment to
    /// know. Not for one that scrolls, and not for longer than it can still be meant.
    private func touched(now: Bool) {
        reading?.cancel()
        if now { marks.read(true) }
        reading = Task { [weak self] in
            if self?.marks.reads == false { try? await Task.sleep(for: .milliseconds(120)) }
            guard !Task.isCancelled else { return }
            self?.marks.read(true)
            try? await Task.sleep(for: .seconds(3))
            guard !Task.isCancelled, let self, finger == nil, !marks.stands else { return }
            marks.read(false)
        }
    }

    /// The list scrolls: only what is marked is still worth to know.
    func scrolls() {
        reading?.cancel()
        if !marks.stands { marks.read(false) }
        if isMenuThere { menu.dismissMenu() }
    }

    /// It stands again, and so does the menu.
    func rests() {
        if marks.stands, finger == nil, !isMenuThere { showMenu() }
    }

    func clear() {
        letGo()
        guard marks.stands else { return }
        set(nil, nil)
        if isMenuThere { menu.dismissMenu() }
        if isFirstResponder { _ = resignFirstResponder() }
    }

    /// A tap while something is marked: on that, the menu comes or goes; beside it, it is let go.
    func tapped(at point: CGPoint) {
        guard holds(point) else { return clear() }
        // One that is there goes away from any touch beside it, before that is a tap.
        if CACurrentMediaTime() - menuWent > 0.5 { showMenu() }
    }

    /// Whether a point is on what is marked, or on one of its handles.
    private func holds(_ point: CGPoint) -> Bool {
        marked.contains { $0.rect.insetBy(dx: -22, dy: -22).contains(point) }
    }

    // MARK: Under the finger

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if recognizer === grip { return end(at: touch.location(in: self)) != nil }
        touched(now: touch.type == .indirectPointer)
        return true
    }

    override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        if recognizer === grip { return true }
        var point = recognizer.location(in: self)
        if recognizer === drag {
            let way = drag.translation(in: self)
            point = CGPoint(x: point.x - way.x, y: point.y - way.y)
        }
        // A person's own message has a menu of its own under a finger that is held.
        return marks.views.values.contains {
            $0.begins && $0.convert($0.inSight, to: self).insetBy(dx: -6, dy: -4).contains(point)
        }
    }

    @objc private func held(_ hold: UILongPressGestureRecognizer) {
        guard hold.state == .began else { return follow(hold) }
        if !marks.stands, let link = link(at: hold.location(in: self)), let (menu, act) = links(link.url, link.row) {
            if Preferences.shared.haptics { UISelectionFeedbackGenerator(view: self).selectionChanged() }
            return show(menu, at: link.place, act: act)
        }
        guard let word = nearest(to: hold.location(in: self)).flatMap(marks.word) else { return }
        if Preferences.shared.haptics { UISelectionFeedbackGenerator(view: self).selectionChanged() }
        begin(Finger(first: word.first, last: word.last, point: hold.location(in: list.superview)), with: nil)
    }

    @objc private func dragged(_ drag: UIPanGestureRecognizer) {
        guard drag.state == .began else { return follow(drag) }
        let (point, way) = (drag.location(in: self), drag.translation(in: self))
        guard let from = nearest(to: CGPoint(x: point.x - way.x, y: point.y - way.y)) else { return }
        begin(Finger(first: from, last: from, point: drag.location(in: list.superview)), with: nil)
    }

    @objc private func gripped(_ grip: UILongPressGestureRecognizer) {
        guard grip.state == .began else { return follow(grip) }
        let point = grip.location(in: self)
        guard let range = marks.range, let end = end(at: point) else { return }
        let still = end.isLast ? range.first : range.last
        begin(
            Finger(
                first: still, last: still, off: CGVector(dx: end.edge.x - point.x, dy: end.edge.y - point.y),
                point: grip.location(in: list.superview)),
            with: shown.handleViews.first { $0.direction.contains(.bottom) == end.isLast })
    }

    private func begin(_ finger: Finger, with handle: UIView?) {
        self.finger = finger
        if isMenuThere { menu.dismissMenu() }
        let point = convert(finger.point, from: list.superview)
        loupe = drag.state == .began ? nil : UITextLoupeSession.begin(at: point, fromSelectionWidgetView: handle, in: list)
        goes(to: finger.point)
    }

    private func follow(_ recognizer: UIGestureRecognizer) {
        if recognizer.state == .changed { return goes(to: recognizer.location(in: list.superview)) }
        guard finger != nil else { return }
        letGo()
        guard marks.stands else { return }
        if !isFirstResponder { _ = becomeFirstResponder() }
        showMenu()
    }

    private func letGo() {
        finger = nil
        pull.ended()
        loupe?.invalidate()
        loupe = nil
    }

    private func goes(to point: CGPoint) {
        guard finger != nil else { return }
        finger?.point = point
        extend()
        let area = list.frame.inset(by: list.adjustedContentInset)
        pull.moved(point.y, from: area.minY, to: area.maxY, on: list)
    }

    /// As far as the finger is, and what it began with.
    private func extend() {
        guard let finger else { return }
        let point = convert(finger.point, from: list.superview)
        guard let here = nearest(to: CGPoint(x: point.x + finger.off.dx, y: point.y + finger.off.dy)) else { return }
        let first = marks.isBefore(here, finger.first) ? here : finger.first
        let last = marks.isBefore(finger.last, here) ? here : finger.last
        // The two ends may pass each other, and something stays between them.
        if first != last { set(first, last) }
        loupe?.move(to: point, withCaretRect: caretRect(for: Position(here)), trackingCaret: true)
    }

    /// The finger is at an edge: the list goes on under it, and what is
    /// marked with that.
    private func goOn(_ depth: CGFloat, _ seconds: TimeInterval) {
        guard finger != nil else { return pull.ended() }
        let way = EdgePull.pace(depth, least: 90, more: 420, most: 1200) * seconds
        let top = -list.adjustedContentInset.top
        let y = min(max(list.end, top), max(top, list.contentOffset.y + way))
        if y != list.contentOffset.y {
            list.contentOffset.y = y
            list.layoutIfNeeded()
        }
        extend()
    }

    /// The texts moved, came or went: what is marked is drawn where they are.
    func moved() {
        guard marks.stands, !queued else { return }
        queued = true
        DispatchQueue.main.async { [weak self] in
            self?.queued = false
            self?.tell()
        }
    }

    private func set(_ first: ChatMarks.Place?, _ last: ChatMarks.Place?) {
        if let first, let last, let range = marks.range, range == (first, last) { return }
        inputDelegate?.selectionWillChange(self)
        take(first, last)
        tell()
    }

    private func take(_ first: ChatMarks.Place?, _ last: ChatMarks.Place?) {
        let stood = marks.stands
        marks.mark(first, last)
        guard marks.stands != stood else { return }
        if stood, finger == nil { marks.read(false) }
        turned(marks.stands)
    }

    private func tell() {
        inputDelegate?.selectionDidChange(self)
        if shown.isActivated != marks.stands { shown.isActivated = marks.stands }
        shown.setNeedsSelectionUpdate()
        if isMenuThere { menu.updateVisibleMenuPosition(animated: false) }
    }

    // MARK: Its menu

    /// What of it is in sight, for the menu to stand beside.
    private var inSight: CGRect? {
        let sight = list.bounds.inset(by: list.adjustedContentInset)
        let seen = marked.map { $0.rect.intersection(sight) }.filter { !$0.isEmpty }
        return seen.first.map { seen.reduce($0) { $0.union($1) } }
    }

    private func showMenu() {
        guard marks.stands, let place = inSight else { return }
        menu.presentEditMenu(with: .init(identifier: nil, sourcePoint: CGPoint(x: place.midX, y: place.minY)))
    }

    func editMenuInteraction(_ interaction: UIEditMenuInteraction, targetRectFor configuration: UIEditMenuConfiguration) -> CGRect {
        inSight ?? .null
    }

    func editMenuInteraction(
        _ interaction: UIEditMenuInteraction, menuFor configuration: UIEditMenuConfiguration, suggestedActions: [UIMenuElement]
    ) -> UIMenu? {
        let share = UIAction(title: String(localized: "Share…")) { [weak self] _ in self?.share() }
        let quote = quotes().map { quote in
            UIAction(title: String(localized: "Add to Chat")) { [weak self] _ in
                guard let self, let from = marks.range?.first.key.row else { return }
                let words = marks.copied
                clear()
                quote(words, from)
            }
        }
        return UIMenu(children: (quote.map { [$0] } ?? []) + suggestedActions + [share])
    }

    func editMenuInteraction(
        _ interaction: UIEditMenuInteraction, willPresentMenuFor configuration: UIEditMenuConfiguration,
        animator: any UIEditMenuInteractionAnimating
    ) { isMenuThere = true }

    func editMenuInteraction(
        _ interaction: UIEditMenuInteraction, willDismissMenuFor configuration: UIEditMenuConfiguration,
        animator: any UIEditMenuInteractionAnimating
    ) { (isMenuThere, menuWent) = (false, CACurrentMediaTime()) }

    private func share() {
        guard marks.stands else { return }
        share([marks.copied], at: inSight ?? .zero)
    }

    // MARK: Where the words are

    private func nearest(to point: CGPoint) -> ChatMarks.Place? {
        func away(_ rect: CGRect) -> CGFloat {
            let y = point.y < rect.minY ? rect.minY - point.y : max(0, point.y - rect.maxY)
            let x = point.x < rect.minX ? rect.minX - point.x : max(0, point.x - rect.maxX)
            return y * 1000 + x
        }
        let near = marks.views.values.map { ($0, away($0.convert($0.inSight, to: self))) }.min { $0.1 < $1.1 }
        return near.map { view, _ in ChatMarks.Place(key: view.key, offset: view.offset(at: convert(point, to: view))) }
    }

    /// The end of what is marked that a finger there takes, the nearer one of them, and the middle of
    /// its edge. The first one has its dot over its line, the last one under it.
    private func end(at point: CGPoint) -> (isLast: Bool, edge: CGPoint)? {
        let ends = marked.flatMap { ground in
            [
                ground.starts ? (isLast: false, x: ground.rect.minX, dot: ground.rect.minY - 5, y: ground.rect.midY) : nil,
                ground.ends ? (isLast: true, x: ground.rect.maxX, dot: ground.rect.maxY + 5, y: ground.rect.midY) : nil,
            ].compactMap { $0 }
        }
        return ends.map { ($0, max(abs($0.x - point.x), abs($0.dot - point.y))) }.filter { $0.1 <= 24 }
            .min { $0.1 < $1.1 }.map { ($0.0.isLast, CGPoint(x: $0.0.x, y: $0.0.y)) }
    }

    private var marked: [(rect: CGRect, starts: Bool, ends: Bool)] {
        marks.range.map { rects($0.first, $0.last) } ?? []
    }

    /// The ground of what is marked, from the top, with which of it has an end.
    private func rects(_ first: ChatMarks.Place, _ last: ChatMarks.Place) -> [(rect: CGRect, starts: Bool, ends: Bool)] {
        var rects = [(rect: CGRect, starts: Bool, ends: Bool)]()
        let views = marks.views.values.filter { !marks.isBefore($0.key, first.key) && !marks.isBefore(last.key, $0.key) }
            .sorted { marks.isBefore($0.key, $1.key) }
        for view in views {
            let isLast = view.key == last.key
            // An answer that is still written can have fewer words than it had.
            let to = min(isLast ? last.offset : .max, view.words.utf16.count)
            let range = min(view.key == first.key ? first.offset : 0, to)..<to
            guard !range.isEmpty || !isLast else { continue }
            let seen = view.convert(view.inSight, to: self)
            let own = view.rects(range, on: !isLast).map { view.convert($0, to: self).intersection(seen) }.filter { !$0.isNull }
            guard let top = own.first else { continue }
            // Down to the next text where that stands under it.
            if let over = rects.last, case let gap = top.minY - over.rect.maxY, gap > 0, gap < 30,
                over.rect.minX < top.maxX, top.minX < over.rect.maxX
            {
                rects[rects.count - 1].rect.size.height += gap
            }
            for (at, rect) in own.enumerated() {
                rects.append((rect, view.key == first.key && at == 0, isLast && at == own.count - 1))
            }
        }
        return rects
    }

    // MARK: The texts as one, for the system

    private final class Position: UITextPosition {
        let place: ChatMarks.Place
        init(_ place: ChatMarks.Place) { self.place = place }
        override func isEqual(_ other: Any?) -> Bool { (other as? Position)?.place == place }
        override var hash: Int { place.hashValue }
    }

    private final class Span: UITextRange {
        let first, last: ChatMarks.Place
        init(_ first: ChatMarks.Place, _ last: ChatMarks.Place) { (self.first, self.last) = (first, last) }
        override var start: UITextPosition { Position(first) }
        override var end: UITextPosition { Position(last) }
        override var isEmpty: Bool { first == last }
        override func isEqual(_ other: Any?) -> Bool { (other as? Span).map { $0.first == first && $0.last == last } ?? false }
        override var hash: Int { first.hashValue ^ last.hashValue }
    }

    private final class Ground: UITextSelectionRect {
        private let ground: (rect: CGRect, starts: Bool, ends: Bool)
        init(_ ground: (rect: CGRect, starts: Bool, ends: Bool)) { self.ground = ground }
        override var rect: CGRect { ground.rect }
        override var writingDirection: NSWritingDirection { .natural }
        override var containsStart: Bool { ground.starts }
        override var containsEnd: Bool { ground.ends }
        override var isVertical: Bool { false }
    }

    private func place(_ position: UITextPosition) -> ChatMarks.Place? { (position as? Position)?.place }

    override var canBecomeFirstResponder: Bool { marks.stands }
    /// Nothing is written here: no keyboard comes for it.
    var isEditable: Bool { false }

    override func resignFirstResponder() -> Bool {
        let gone = super.resignFirstResponder()
        if gone, marks.stands { set(nil, nil) }
        return gone
    }

    weak var inputDelegate: UITextInputDelegate?
    lazy var tokenizer: UITextInputTokenizer = UITextInputStringTokenizer(textInput: self)

    var selectedTextRange: UITextRange? {
        get { marks.range.map { Span($0.first, $0.last) } }
        set {
            let now = newValue as? Span
            set(now?.first, now?.last)
        }
    }

    /// The first text on the screen, or the last: more than those the system need not count.
    private func bound(last: Bool) -> ChatMarks.Place {
        let keys = marks.views.keys
        let key = last ? keys.max(by: marks.isBefore) : keys.min(by: marks.isBefore)
        let seen = key.map { ChatMarks.Place(key: $0, offset: last ? marks.length($0) : 0) }
        let end = marks.range.map { last ? $0.last : $0.first }
        guard let seen, let end else { return seen ?? end ?? .init(key: .init(row: "", path: []), offset: 0) }
        return marks.isBefore(seen, end) == last ? end : seen
    }

    var beginningOfDocument: UITextPosition { Position(bound(last: false)) }
    var endOfDocument: UITextPosition { Position(bound(last: true)) }

    func text(in range: UITextRange) -> String? {
        guard let range = range as? Span else { return nil }
        // What is shared, translated or looked up reads as what is copied.
        if range.first.key != range.last.key, let all = marks.range, all == (range.first, range.last) { return marks.copied }
        return marks.text(range.first, range.last)
    }

    func textRange(from first: UITextPosition, to last: UITextPosition) -> UITextRange? {
        guard let first = place(first), let last = place(last) else { return nil }
        return marks.isBefore(last, first) ? Span(last, first) : Span(first, last)
    }

    func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        place(position).flatMap { marks.place($0, by: offset) }.map(Position.init)
    }

    func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
        switch direction {
        case .left: return self.position(from: position, offset: -offset)
        case .right: return self.position(from: position, offset: offset)
        default:
            let caret = caretRect(for: position)
            guard caret.height > 0 else { return nil }
            let way = CGFloat(direction == .up ? -offset : offset) * caret.height
            return closestPosition(to: CGPoint(x: caret.midX, y: caret.midY + way))
        }
    }

    func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        guard let a = place(position), let b = place(other), a != b else { return .orderedSame }
        return marks.isBefore(a, b) ? .orderedAscending : .orderedDescending
    }

    func offset(from: UITextPosition, to: UITextPosition) -> Int {
        guard let from = place(from), let to = place(to) else { return 0 }
        return marks.distance(from, to)
    }

    func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        direction == .left || direction == .up ? range.start : range.end
    }

    func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
        let back = direction == .left || direction == .up
        return self.position(from: position, offset: back ? -1 : 1).flatMap { textRange(from: position, to: $0) }
    }

    func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection { .natural }
    func setBaseWritingDirection(_ direction: NSWritingDirection, for range: UITextRange) {}

    func firstRect(for range: UITextRange) -> CGRect {
        guard let range = range as? Span else { return .zero }
        return rects(range.first, range.last).first?.rect ?? caretRect(for: range.start)
    }

    func caretRect(for position: UITextPosition) -> CGRect {
        guard let place = place(position) else { return .zero }
        if let view = marks.views[place.key] { return view.convert(view.caret(place.offset), to: self) }
        // Not on the screen: beyond that end of it.
        let isOver = marks.isBefore(place, bound(last: false))
        return CGRect(x: 0, y: isOver ? list.contentOffset.y - 1000 : list.contentOffset.y + list.bounds.height + 1000, width: 2, height: 20)
    }

    func selectionRects(for range: UITextRange) -> [UITextSelectionRect] {
        (range as? Span).map { rects($0.first, $0.last).map(Ground.init) } ?? []
    }

    func closestPosition(to point: CGPoint) -> UITextPosition? { nearest(to: point).map(Position.init) }

    func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? {
        guard let range = range as? Span, let place = nearest(to: point) else { return nil }
        return Position(marks.isBefore(place, range.first) ? range.first : marks.isBefore(range.last, place) ? range.last : place)
    }

    func characterRange(at point: CGPoint) -> UITextRange? {
        closestPosition(to: point).flatMap { characterRange(byExtending: $0, in: .right) }
    }

    // Nothing is written here.
    var markedTextRange: UITextRange? { nil }
    var markedTextStyle: [NSAttributedString.Key: Any]?
    func setMarkedText(_ markedText: String?, selectedRange: NSRange) {}
    func unmarkText() {}
    func replace(_ range: UITextRange, withText text: String) {}
    var hasText: Bool { true }
    func insertText(_ text: String) {}
    func deleteBackward() {}

    // MARK: What is done with it

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(copy(_:)): marks.stands
        case #selector(selectAll(_:)): true
        case #selector(paste(_:)), #selector(cut(_:)), #selector(delete(_:)): false
        default: super.canPerformAction(action, withSender: sender)
        }
    }

    override func copy(_ sender: Any?) { UIPasteboard.general.string = marks.copied }

    /// All of the message, and once that is marked, all of the chat.
    override func selectAll(_ sender: Any?) {
        guard let range = marks.range else { return set(marks.end(last: false), marks.end(last: true)) }
        let (first, last) = (marks.end(of: range.first.key.row, last: false), marks.end(of: range.last.key.row, last: true))
        let isAll = first == range.first && last == range.last
        set(isAll ? marks.end(last: false) : first, isAll ? marks.end(last: true) : last)
    }
}
