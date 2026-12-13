import MoonshipLink
import SwiftUI

/// Reserve a separate control surface in laptop and book postures.
/// Closed and fully opened phones use direct touch unless requested.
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

struct LiveDeck: View {
    let pointer: LivePointer
    let header: VideoHeader
    let send: (ControlPacket) -> Void
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        GeometryReader { proxy in
            let tall = proxy.size.height >= 239 && !type.isAccessibilitySize
            let showButtons = proxy.size.height >= 138
            VStack(spacing: 9) {
                if tall {
                    HStack(spacing: 8) {
                        Image(systemName: "rectangle.and.hand.point.up.left").foregroundStyle(.tint)
                        Text("Trackpad").font(.headline)
                        Spacer()
                        Button("Center pointer", systemImage: "dot.scope") {
                            pointer.place(.init(x: 0.5, y: 0.5))
                            send(pointer.motion.click(.move))
                        }.labelStyle(.iconOnly).buttonStyle(IconAction())
                            .accessibilityIdentifier("live-pad-center")
                    }.padding(.horizontal, 8)
                }
                ZStack {
                    RoundedRectangle(cornerRadius: 21, style: .continuous)
                        .fill(
                            .linearGradient(
                                colors: [Color(white: 0.16), Color(white: 0.105)],
                                startPoint: .top, endPoint: .bottom)
                        )
                        .overlay {
                            RoundedRectangle(cornerRadius: 21, style: .continuous)
                                .strokeBorder(Color.white.opacity(0.16), lineWidth: 1)
                        }
                    VStack(spacing: 9) {
                        Image(systemName: "hand.point.up.left").font(.title2)
                        if tall {
                            Text("Move with one finger. Scroll with two.").font(.footnote)
                                .multilineTextAlignment(.center)
                        }
                    }.foregroundStyle(Color(white: 0.76)).padding().accessibilityHidden(true).allowsHitTesting(false)
                    LiveTrackpad(pointer: pointer, header: header, send: send)
                }
                if showButtons {
                    HStack(spacing: 8) {
                        padButton("Click", "cursorarrow.click", .click, "live-pad-click")
                        padButton("Right Click", "cursorarrow.click.2", .alternateClick, "live-pad-right")
                    }
                }
            }.padding(.horizontal, 12).padding(.vertical, 5)
        }
    }

    private func padButton(_ label: LocalizedStringKey, _ icon: String, _ kind: ControlPacket.Kind, _ id: String)
        -> some View
    {
        Button {
            send(pointer.motion.click(kind))
        } label: {
            ViewThatFits(in: .horizontal) {
                Text(label).font(.callout.weight(.semibold)).fixedSize()
                Image(systemName: icon)
            }
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(.white.opacity(0.115), in: .rect(cornerRadius: 14))
        }
        .buttonStyle(.plain).accessibilityLabel(Text(label)).accessibilityIdentifier(id)
    }
}
