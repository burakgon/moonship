import MoonshipLink
import SwiftUI

/// Where the picture, the pad and the foot stand in the viewer's room, and
/// what was just said of the control.
///
/// The picture comes first, with the foot under it. A pad stands under the
/// picture, or beside it where the room is wide and low; so does the foot
/// while the keyboard leaves little height. On a device that stands half
/// folded the picture has one half and all that is touched the other: nothing
/// lies across the hinge.
struct LiveFrames: Equatable {
    let picture: CGRect
    let pad: CGRect?
    let foot: CGRect

    /// Between the picture and a pad beside it.
    static let between: CGFloat = 24

    /// Whether a pad finds room at all. `wanted` is `nil` until the person
    /// chose: then only a half-folded device has one.
    static func hasPad(size: CGSize, division: DisplayDivision?, wanted: Bool?, typing: Bool) -> Bool {
        guard !typing, wanted ?? (division != nil) else { return false }
        return division != nil || beside(size) || size.height >= 372
    }

    /// Wide and low, as a phone on its side: there is more room beside the
    /// picture than under it.
    private static func beside(_ size: CGSize) -> Bool { size.width >= 528 && size.width > size.height * 1.32 }

    /// How wide the foot is, which decides how high it is.
    static func footWidth(size: CGSize, division: DisplayDivision?, typing: Bool) -> CGFloat {
        if let division { return division.horizontal ? division.length(first: false) : size.width }
        return typing && beside(size) ? min(420, max(264, (size.width * 0.41).rounded())) : size.width
    }

    /// `foot`: its height at `footWidth`. `source`: the size of what is shown.
    init(size: CGSize, division: DisplayDivision?, source: CGSize, foot height: CGFloat, pad: Bool, typing: Bool) {
        let gap = Measure.gap
        // With something beside it the picture stands in from the screen's
        // edge as the foot does; by itself it has the whole width.
        let edge = Measure.edge
        let width = Self.footWidth(size: size, division: division, typing: typing)
        let height = min(height, size.height)
        let above = max(0, size.height - height)
        foot = CGRect(x: size.width - width, y: above, width: width, height: height)
        if let division {
            let half: CGRect
            if division.horizontal {
                picture = CGRect(x: edge, y: 0, width: division.firstEnd - edge, height: size.height)
                half = CGRect(x: division.secondStart, y: 0, width: width, height: above)
            } else {
                picture = CGRect(x: 0, y: 0, width: size.width, height: division.firstEnd)
                half = CGRect(
                    x: 0, y: division.secondStart, width: size.width, height: max(0, above - division.secondStart))
            }
            self.pad = pad ? half : nil
        } else if typing && Self.beside(size) {
            picture = CGRect(x: edge, y: 0, width: size.width - width - edge, height: size.height)
            self.pad = nil
        } else if pad && Self.beside(size) {
            let half = ((size.width - Self.between) / 2 - edge).rounded(.down)
            picture = CGRect(x: edge, y: 0, width: half, height: above)
            self.pad = CGRect(x: size.width - edge - half, y: 0, width: half, height: above)
        } else if pad {
            // The picture as large as it comes at this width; a tall one
            // leaves the pad its share.
            let natural = source.width > 0 ? size.width * source.height / source.width : above
            let share = min(340, max(158, (above * 0.42).rounded()))
            let picture = min(natural.rounded(), max(0, above - gap - share))
            self.picture = CGRect(x: 0, y: 0, width: size.width, height: picture)
            self.pad = CGRect(x: 0, y: picture + gap, width: size.width, height: max(0, above - gap - picture))
        } else {
            picture = CGRect(x: 0, y: 0, width: size.width, height: above)
            self.pad = nil
        }
    }

    /// Where a notice of this height stands: over the foot, in the room the
    /// picture leaves free there. Where it leaves none it gives the notice
    /// some, so that nothing of the picture is covered.
    func noticed(_ notice: CGFloat, source: CGSize) -> (picture: CGRect, notice: CGRect) {
        let gap = Measure.gap
        // In a half of its own, or beside the picture, there is room over the foot.
        if pad == nil, foot.minX >= picture.maxX || foot.minY >= picture.maxY + notice + gap {
            return (picture, CGRect(x: foot.minX, y: foot.minY - notice, width: foot.width, height: notice))
        }
        let frame = CGRect(x: picture.minX, y: picture.maxY - notice, width: picture.width, height: notice)
        if source.width > 0, source.height > 0 {
            let scale = min(picture.width / source.width, picture.height / source.height)
            if (picture.height - source.height * scale) / 2 >= notice + gap { return (picture, frame) }
        }
        var smaller = picture
        smaller.size.height = max(0, picture.height - notice - gap)
        return (smaller, frame)
    }
}

/// Lays out the viewer by `LiveFrames`, by the height the foot really has.
/// Every part keeps its identity wherever it stands, so the field keeps the
/// keyboard as the device turns or folds, and the picture its zoom.
struct LiveDeck: Layout {
    enum Part: Hashable { case picture, pad, foot, notice }
    private struct Role: LayoutValueKey { static let defaultValue = Part.picture }

    let division: DisplayDivision?
    let source: CGSize
    let typing: Bool

    static func role(_ part: Part) -> some ViewModifier { RoleModifier(part: part) }
    private struct RoleModifier: ViewModifier {
        let part: Part
        func body(content: Content) -> some View { content.layoutValue(key: Role.self, value: part) }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions()
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        func view(_ part: Part) -> LayoutSubview? { subviews.first { $0[Role.self] == part } }
        func place(_ part: Part, in frame: CGRect) {
            view(part)?.place(
                at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), anchor: .topLeading,
                proposal: ProposedViewSize(frame.size))
        }
        func height(of part: Part, at width: CGFloat) -> CGFloat {
            view(part)?.sizeThatFits(ProposedViewSize(width: width, height: nil)).height ?? 0
        }
        let width = LiveFrames.footWidth(size: bounds.size, division: division, typing: typing)
        let layout = LiveFrames(
            size: bounds.size, division: division, source: source, foot: height(of: .foot, at: width),
            pad: view(.pad) != nil, typing: typing)
        var picture = layout.picture
        let notice = height(of: .notice, at: width)
        if notice > 0 {
            let placed = layout.noticed(notice, source: source)
            picture = placed.picture
            place(.notice, in: placed.notice)
        }
        place(.picture, in: picture)
        if let pad = layout.pad { place(.pad, in: pad) }
        place(.foot, in: layout.foot)
    }
}

extension View {
    /// Which part of the viewer this is, for `LiveDeck`.
    func livePart(_ part: LiveDeck.Part) -> some View { modifier(LiveDeck.role(part)) }
}

/// The pad a finger moves the Mac's pointer on, and under it the two clicks
/// by name.
struct LivePad: View {
    let pointer: LivePointer
    let header: VideoHeader
    let send: (ControlPacket) -> Void

    var body: some View {
        GeometryReader { proxy in
            VStack(spacing: Measure.gap) {
                RoundedRectangle(cornerRadius: 22).fill(Plane.raised)
                    .overlay {
                        Image(systemName: "hand.point.up.left").font(.title).foregroundStyle(Ink.tertiary)
                            .dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
                    }
                    .overlay { LiveTrackpad(pointer: pointer, header: header, send: send) }
                // On a low pad a tap and a tap with two fingers are the clicks.
                if proxy.size.height >= 138 {
                    HStack(spacing: Measure.gap) {
                        button("Click", .click, "live-pad-click")
                        button("Right Click", .alternateClick, "live-pad-right")
                    }
                }
            }
            .padding(.horizontal, Measure.edge)
        }
    }

    private func button(_ name: LocalizedStringKey, _ kind: ControlPacket.Kind, _ id: String) -> some View {
        Button {
            send(pointer.motion.click(kind))
        } label: {
            Text(name).lineLimit(1).minimumScaleFactor(0.7).frame(maxWidth: .infinity, minHeight: 30)
        }
        .buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityIdentifier(id)
    }
}

/// The two halves of a page on a half-folded device: its picture in one, its
/// tools or the field for a note in the other. For the page that marks a picture.
struct LiveDeckLayout: Equatable {
    let picture: CGRect
    let pad: CGRect?
    let input: CGRect?
    let inspector: CGRect?

    init(size: CGSize, division: DisplayDivision?, enabled: Bool, preference: Bool?, typing: Bool = false) {
        let full = CGRect(origin: .zero, size: size)
        let split = enabled && (typing || preference != false)
        let controls: CGRect?
        if let division {
            if division.horizontal {
                picture = CGRect(x: 0, y: 0, width: division.firstEnd, height: size.height)
                controls = CGRect(
                    x: division.secondStart, y: 0, width: division.length(first: false), height: size.height)
            } else {
                picture = CGRect(x: 0, y: 0, width: size.width, height: division.firstEnd)
                controls = CGRect(
                    x: 0, y: division.secondStart, width: size.width, height: division.length(first: false))
            }
        } else if split && (typing || preference == true), size.width >= 528, size.width > size.height * 1.32 {
            let width = min(420, max(264, (size.width * (typing ? 0.41 : 0.38)).rounded()))
            picture = CGRect(x: 0, y: 0, width: size.width - width, height: size.height)
            controls = CGRect(x: picture.maxX, y: 0, width: width, height: size.height)
        } else if split && !typing && preference == true, size.height >= 325 {
            let height = min(340, max(158, (size.height * 0.42).rounded()))
            picture = CGRect(x: 0, y: 0, width: size.width, height: size.height - height)
            controls = CGRect(x: 0, y: picture.maxY, width: size.width, height: height)
        } else {
            picture = full
            controls = nil
        }
        pad = split && !typing ? controls : nil
        input = split && typing ? controls : nil
        inspector = split ? nil : controls
    }
}
