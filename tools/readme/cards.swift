// cards <spec.json> <light|dark> <out.png>: the README's measured figures,
// as cards a reader takes in at a glance: a plain question, the answer in
// words, then the bars or dots that show it. Drawn on a transparent ground,
// in the system's font, at 2x, in GitHub's own colors for each theme.
//
// spec: {"width": 880, "columns": 2, "cards": [card...]}
//   card: {"eyebrow", "headline", "claim", "kind": "bars" | "dots",
//          "rows": [{"name", "value", "label"}]}           bars
//          "rows": [{"name", "alive", "of", "label"}]}      dots
// The first row of every card is Moonship's: it alone is drawn in ink.
import AppKit

let args = CommandLine.arguments
let spec = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: args[1]))) as! [String: Any]
let dark = args[2] == "dark"

func hex(_ h: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: a)
}
let primary = dark ? hex(0xF0F3F6) : hex(0x1F2328)
let secondary = dark ? hex(0x9198A1) : hex(0x59636E)
let ink = dark ? hex(0x5B86FF) : hex(0x4F7DFF)
let inkDeep = dark ? hex(0x3F63E0) : hex(0x3A62F0)
let inkText = dark ? hex(0x8AA8FF) : hex(0x2F5BE0)
let peer = dark ? hex(0x6E7681) : hex(0x8B949E)
let card = dark ? hex(0x151B23) : hex(0xF6F8FA)
let edge = dark ? hex(0x2A313C) : hex(0xE1E6EB)
let hollow = dark ? hex(0x3D444D) : hex(0xC8D0D8)

func font(_ size: CGFloat, _ weight: NSFont.Weight, digits: Bool = false) -> NSFont {
    digits ? NSFont.monospacedDigitSystemFont(ofSize: size, weight: weight) : NSFont.systemFont(ofSize: size, weight: weight)
}

@discardableResult
func text(_ s: String, _ x: CGFloat, _ y: CGFloat, _ f: NSFont, _ c: NSColor, kern: CGFloat = 0, right: Bool = false) -> CGSize {
    let a = NSAttributedString(string: s, attributes: [.font: f, .foregroundColor: c, .kern: kern])
    let size = a.size()
    a.draw(at: CGPoint(x: right ? x - size.width : x, y: y))
    return size
}

func bar(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ c: NSColor, _ deep: NSColor? = nil) {
    let r = min(5, w / 2, h / 2)
    let p = NSBezierPath()
    p.move(to: CGPoint(x: x, y: y))
    p.line(to: CGPoint(x: x + w - r, y: y))
    p.appendArc(withCenter: CGPoint(x: x + w - r, y: y + r), radius: r, startAngle: 270, endAngle: 360)
    p.line(to: CGPoint(x: x + w, y: y + h - r))
    p.appendArc(withCenter: CGPoint(x: x + w - r, y: y + h - r), radius: r, startAngle: 0, endAngle: 90)
    p.line(to: CGPoint(x: x, y: y + h))
    p.close()
    if let deep {
        NSGradient(starting: deep, ending: c)!.draw(in: p, angle: 0)
    } else {
        c.setFill()
        p.fill()
    }
}

let W = CGFloat(spec["width"] as! Double)
let cols = spec["columns"] as! Int
let cards = spec["cards"] as! [[String: Any]]
let gap: CGFloat = 16, pad: CGFloat = 24
let cw = (W - gap * CGFloat(cols - 1)) / CGFloat(cols)
let rowsMost = cards.map { ($0["rows"] as! [Any]).count }.max()!
let pitch: CGFloat = 34
let head: CGFloat = 94
let ch = pad + head + CGFloat(rowsMost) * pitch + pad - 8
let lines = (cards.count + cols - 1) / cols
let H = CGFloat(lines) * ch + CGFloat(lines - 1) * gap

func drawCard(_ c: [String: Any], _ x0: CGFloat, _ y0: CGFloat) {
    let box = NSBezierPath(roundedRect: NSRect(x: x0 + 0.5, y: y0 + 0.5, width: cw - 1, height: ch - 1), xRadius: 14, yRadius: 14)
    card.setFill(); box.fill()
    edge.setStroke(); box.lineWidth = 1; box.stroke()
    let x = x0 + pad
    var y = y0 + pad
    text((c["eyebrow"] as! String).uppercased(), x, y, font(11, .semibold), secondary, kern: 0.8)
    y += 22
    text(c["headline"] as! String, x, y, font(21, .semibold), primary, kern: -0.3)
    y += 32
    text(c["claim"] as! String, x, y, font(13, .medium), inkText)
    y = y0 + pad + head
    let rows = c["rows"] as! [[String: Any]]
    let labelW: CGFloat = 104, valueW: CGFloat = 78
    let span = cw - 2 * pad - labelW - valueW
    if c["kind"] as! String == "bars" {
        let most = rows.map { $0["value"] as! Double }.max()!
        for (j, r) in rows.enumerated() {
            let mine = j == 0, ry = y + CGFloat(j) * pitch
            text(r["name"] as! String, x, ry, font(13, mine ? .semibold : .regular), mine ? primary : secondary)
            let w = max(4, CGFloat(r["value"] as! Double / most) * span)
            bar(x + labelW, ry + 1, w, 16, mine ? ink : peer, mine ? inkDeep : nil)
            text(r["label"] as! String, x + labelW + w + 10, ry, font(13, mine ? .semibold : .regular, digits: true), mine ? primary : secondary)
        }
    } else {
        // One dot a program: filled if it still runs, hollow if it ended.
        let most = rows.map { $0["of"] as! Int }.max()!
        let step = span / CGFloat(most), d = min(step * 0.6, 9)
        for (j, r) in rows.enumerated() {
            let mine = j == 0, ry = y + CGFloat(j) * pitch
            text(r["name"] as! String, x, ry, font(13, mine ? .semibold : .regular), mine ? primary : secondary)
            let alive = r["alive"] as! Int, of = r["of"] as! Int
            for k in 0..<of {
                let dot = NSBezierPath(ovalIn: NSRect(x: x + labelW + CGFloat(k) * step, y: ry + 9 - d / 2, width: d, height: d))
                if k < alive { (mine ? ink : peer).setFill(); dot.fill() } else { hollow.setStroke(); dot.lineWidth = 1.5; dot.stroke() }
            }
            text(r["label"] as! String, x + labelW + CGFloat(of) * step + 8, ry, font(13, mine ? .semibold : .regular, digits: true), mine ? primary : secondary)
        }
    }
}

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
for (i, c) in cards.enumerated() {
    drawCard(c, CGFloat(i % cols) * (cw + gap), CGFloat(i / cols) * (ch + gap))
}
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[3]))
