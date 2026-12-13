import SwiftUI
import UIKit

extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(
            red: CGFloat((rgb >> 16) & 255) / 255,
            green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }
}

extension Color {
    init(rgb: UInt32) { self.init(uiColor: UIColor(rgb: rgb)) }
}

/// The same moon, ring, and warm point of light as the app icon, built in
/// vectors so it stays sharp from the Sidebar to the opened display.
struct MoonMark: View {
    var body: some View {
        Canvas { context, size in
            let scale = min(size.width / 200, size.height / 150)
            context.translateBy(x: size.width / 2, y: size.height / 2)
            context.scaleBy(x: scale, y: scale)
            context.rotate(by: .degrees(-21))
            let orbit = CGRect(x: -96, y: -27, width: 192, height: 54)
            context.stroke(Path(ellipseIn: orbit), with: .color(Color(rgb: 0x9eabf7)), lineWidth: 7)
            let sphere = Path(ellipseIn: CGRect(x: -53, y: -53, width: 106, height: 106))
            context.fill(
                sphere,
                with: .linearGradient(
                    Gradient(colors: [
                        Color(rgb: 0xfafaff), Color(rgb: 0xd4dbff), Color(rgb: 0x8c9cdf),
                    ]), startPoint: CGPoint(x: -10, y: -47), endPoint: CGPoint(x: 20, y: 48)))
            context.stroke(sphere, with: .color(.white.opacity(0.4)), lineWidth: 1.5)
            for (x, y, r) in [(-25.0, -19.0, 11.0), (12, -29, 5), (31, -8, 3.5), (12, 11, 14), (-22, 18, 6)] {
                context.fill(
                    Path(ellipseIn: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r)),
                    with: .color(Color(rgb: 0x6672b6).opacity(0.19)))
            }
            let near = Path { path in
                path.move(to: CGPoint(x: -96, y: 0))
                path.addCurve(
                    to: CGPoint(x: 96, y: 0), control1: CGPoint(x: -96, y: 36), control2: CGPoint(x: 96, y: 36))
            }
            context.stroke(near, with: .color(Color(rgb: 0xe7eaff)), style: StrokeStyle(lineWidth: 7, lineCap: .round))
            let ship = Path(ellipseIn: CGRect(x: -68, y: 14, width: 12, height: 12))
            context.drawLayer { glow in
                glow.addFilter(.shadow(color: .orange, radius: 10))
                glow.fill(ship, with: .color(Color(rgb: 0xffdfa1)))
            }
            context.fill(ship, with: .color(Color(rgb: 0xfff4d7)))
        }
        .aspectRatio(4 / 3, contentMode: .fit)
        .accessibilityHidden(true)
    }
}
