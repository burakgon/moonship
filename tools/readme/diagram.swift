// diagram <spec.json> <light|dark> <out.png>: boxes in a row, joined by
// two-way arrows, each with a role, a name and a few words: how Moonship's
// processes hold a Terminal's programs. Transparent ground, system font, 2x.
//
// spec: {"width": 880, "boxes": [{"eyebrow", "title", "body", "ink": bool}]}
import AppKit

let args = CommandLine.arguments
let spec = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: args[1]))) as! [String: Any]
let dark = args[2] == "dark"

func hex(_ h: UInt32) -> NSColor {
    NSColor(srgbRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1)
}
let primary = dark ? hex(0xF0F3F6) : hex(0x1F2328)
let secondary = dark ? hex(0x9198A1) : hex(0x59636E)
let ink = dark ? hex(0x5B86FF) : hex(0x4F7DFF)
let inkText = dark ? hex(0x8AA8FF) : hex(0x2F5BE0)
let card = dark ? hex(0x151B23) : hex(0xF6F8FA)
let inkCard = dark ? hex(0x16213F) : hex(0xEDF2FF)
let edge = dark ? hex(0x2A313C) : hex(0xE1E6EB)
let arrow = dark ? hex(0x545D68) : hex(0xAEB6BF)

func font(_ size: CGFloat, _ weight: NSFont.Weight) -> NSFont { NSFont.systemFont(ofSize: size, weight: weight) }

func text(_ s: String, _ x: CGFloat, _ y: CGFloat, _ f: NSFont, _ c: NSColor, width: CGFloat, kern: CGFloat = 0) {
    let para = NSMutableParagraphStyle()
    para.lineSpacing = 3
    let a = NSAttributedString(string: s, attributes: [.font: f, .foregroundColor: c, .paragraphStyle: para, .kern: kern])
    a.draw(with: CGRect(x: x, y: y, width: width, height: 400), options: [.usesLineFragmentOrigin])
}

let W = CGFloat(spec["width"] as! Double)
let boxes = spec["boxes"] as! [[String: Any]]
let gap: CGFloat = 34, pad: CGFloat = 18, H: CGFloat = 164
let bw = (W - gap * CGFloat(boxes.count - 1)) / CGFloat(boxes.count)

let scale: CGFloat = 2
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(W * scale), pixelsHigh: Int(H * scale), bitsPerSample: 8, samplesPerPixel: 4,
                           hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
rep.size = NSSize(width: W, height: H)
NSGraphicsContext.saveGraphicsState()
let base = NSGraphicsContext(bitmapImageRep: rep)!
base.cgContext.translateBy(x: 0, y: H)
base.cgContext.scaleBy(x: 1, y: -1)
NSGraphicsContext.current = NSGraphicsContext(cgContext: base.cgContext, flipped: true)
base.cgContext.clear(CGRect(x: 0, y: 0, width: W, height: H))
for (i, b) in boxes.enumerated() {
    let x = CGFloat(i) * (bw + gap)
    let mine = b["ink"] as? Bool ?? false
    let box = NSBezierPath(roundedRect: NSRect(x: x + 0.5, y: 0.5, width: bw - 1, height: H - 1), xRadius: 14, yRadius: 14)
    (mine ? inkCard : card).setFill(); box.fill()
    (mine ? ink : edge).setStroke(); box.lineWidth = mine ? 1.5 : 1; box.stroke()
    text((b["eyebrow"] as! String).uppercased(), x + pad, pad, font(10.5, .semibold), mine ? inkText : secondary, width: bw - 2 * pad, kern: 0.8)
    text(b["title"] as! String, x + pad, pad + 20, font(19, .semibold), primary, width: bw - 2 * pad, kern: -0.2)
    text(b["body"] as! String, x + pad, pad + 54, font(12.5, .regular), secondary, width: bw - 2 * pad)
    if i + 1 < boxes.count {
        // A two-way arrow between this box and the next.
        let y = H / 2, a = x + bw + 6, z = x + bw + gap - 6
        let p = NSBezierPath()
        p.move(to: CGPoint(x: a + 5, y: y)); p.line(to: CGPoint(x: z - 5, y: y))
        p.move(to: CGPoint(x: a + 6, y: y - 4)); p.line(to: CGPoint(x: a + 1, y: y)); p.line(to: CGPoint(x: a + 6, y: y + 4))
        p.move(to: CGPoint(x: z - 6, y: y - 4)); p.line(to: CGPoint(x: z - 1, y: y)); p.line(to: CGPoint(x: z - 6, y: y + 4))
        p.lineWidth = 1.6; p.lineCapStyle = .round; p.lineJoinStyle = .round
        arrow.setStroke(); p.stroke()
    }
}
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[3]))
