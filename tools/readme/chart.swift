// chart <spec.json> <light|dark> <out.png>: the README's row of numbers
// under the hero (numbers.json, kind "tiles"), or plain bars (kind "bars"),
// drawn as GitHub shows them: on a transparent ground, in the system's font,
// at 2x. The measured cards are cards.swift's, the processes diagram.swift's:
//   swiftc -O tools/readme/chart.swift -o chart
//   ./chart tools/readme/numbers.json dark docs/images/numbers-dark.png
//
// spec: {"kind": "bars", "width": 880, "panels": [{"title", "unit", "better",
//         "rows": [{"name", "value", "label"}]}]}
//    or {"kind": "tiles", "width": 880, "tiles": [{"value", "unit", "caption"}]}
// The first row of every panel is Moonship's: it alone is drawn in ink.
import AppKit

let args = CommandLine.arguments
let spec = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: args[1]))) as! [String: Any]
let dark = args[2] == "dark"
let out = args[3]

func hex(_ h: UInt32) -> NSColor {
    NSColor(srgbRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1)
}
// GitHub's own text colors, light and dark; the brand's ink for Moonship.
let primary = dark ? hex(0xE6EDF3) : hex(0x1F2328)
let secondary = dark ? hex(0x9198A1) : hex(0x59636E)
let ink = dark ? hex(0x5B86FF) : hex(0x4F7DFF)
let peer = dark ? hex(0x6E7681) : hex(0x8B949E)
let rule = dark ? hex(0x2A3038) : hex(0xE3E7EB)

func font(_ size: CGFloat, _ weight: NSFont.Weight, digits: Bool = false) -> NSFont {
    digits ? NSFont.monospacedDigitSystemFont(ofSize: size, weight: weight) : NSFont.systemFont(ofSize: size, weight: weight)
}

/// Draws `s` with its top left at (x, y), y down; returns its size.
@discardableResult
func text(_ s: String, _ x: CGFloat, _ y: CGFloat, _ f: NSFont, _ c: NSColor, right: Bool = false, width: CGFloat? = nil) -> CGSize {
    let para = NSMutableParagraphStyle()
    para.lineBreakMode = .byWordWrapping
    para.lineSpacing = 2
    let a = NSAttributedString(string: s, attributes: [.font: f, .foregroundColor: c, .paragraphStyle: para, .kern: f.pointSize >= 20 ? -0.4 : 0])
    let size = width.map { a.boundingRect(with: CGSize(width: $0, height: 400), options: [.usesLineFragmentOrigin]).size } ?? a.size()
    let at = CGPoint(x: right ? x - size.width : x, y: y)
    if let w = width { a.draw(with: CGRect(origin: at, size: CGSize(width: w, height: size.height + 4)), options: [.usesLineFragmentOrigin]) } else { a.draw(at: at) }
    return size
}

/// A bar from its baseline at x: square there, 4 pt round at its end.
func bar(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ c: NSColor) {
    let r = min(4, w / 2, h / 2)
    let p = NSBezierPath()
    p.move(to: CGPoint(x: x, y: y))
    p.line(to: CGPoint(x: x + w - r, y: y))
    p.appendArc(withCenter: CGPoint(x: x + w - r, y: y + r), radius: r, startAngle: 270, endAngle: 360)
    p.line(to: CGPoint(x: x + w, y: y + h - r))
    p.appendArc(withCenter: CGPoint(x: x + w - r, y: y + h - r), radius: r, startAngle: 0, endAngle: 90)
    p.line(to: CGPoint(x: x, y: y + h))
    p.close()
    c.setFill()
    p.fill()
}

let W = CGFloat(spec["width"] as! Double)
var H: CGFloat = 0
var draw: () -> Void = {}

if spec["kind"] as! String == "bars" {
    let panels = spec["panels"] as! [[String: Any]]
    let cols = 2, gap: CGFloat = 56, rowGap: CGFloat = 36
    let pw = (W - gap * CGFloat(cols - 1)) / CGFloat(cols)
    let labelW: CGFloat = 96, valueW: CGFloat = 70, pitch: CGFloat = 30, barH: CGFloat = 16, head: CGFloat = 54
    let rowsMax = panels.map { ($0["rows"] as! [Any]).count }.max()!
    let ph = head + CGFloat(rowsMax) * pitch
    let lines = (panels.count + cols - 1) / cols
    H = CGFloat(lines) * ph + CGFloat(lines - 1) * rowGap
    draw = {
        for (i, p) in panels.enumerated() {
            let x0 = CGFloat(i % cols) * (pw + gap), y0 = CGFloat(i / cols) * (ph + rowGap)
            text(p["title"] as! String, x0, y0, font(15, .semibold), primary)
            text("\(p["unit"] as! String) · \(p["better"] as! String) is better", x0, y0 + 22, font(12, .regular), secondary)
            let rows = p["rows"] as! [[String: Any]]
            let most = rows.map { $0["value"] as! Double }.max()!
            let span = pw - labelW - valueW
            // The baseline every bar grows from.
            rule.setFill()
            NSRect(x: x0 + labelW - 1, y: y0 + head - 7, width: 1, height: CGFloat(rows.count) * pitch).fill()
            for (j, r) in rows.enumerated() {
                let y = y0 + head + CGFloat(j) * pitch
                let mine = j == 0
                text(r["name"] as! String, x0, y - 1, font(13, mine ? .semibold : .regular), mine ? primary : secondary)
                let w = max(3, CGFloat(r["value"] as! Double / most) * span)
                bar(x0 + labelW, y, w, barH, mine ? ink : peer)
                text(r["label"] as! String, x0 + labelW + w + 8, y - 1, font(13, mine ? .semibold : .regular, digits: true), mine ? primary : secondary)
            }
        }
    }
} else {
    let tiles = spec["tiles"] as! [[String: Any]]
    let gap: CGFloat = 32
    let tw = (W - gap * CGFloat(tiles.count - 1)) / CGFloat(tiles.count)
    H = 112
    draw = {
        for (i, t) in tiles.enumerated() {
            let x = CGFloat(i) * (tw + gap)
            ink.setFill()
            NSBezierPath(roundedRect: NSRect(x: x, y: 0, width: 20, height: 3), xRadius: 1.5, yRadius: 1.5).fill()
            let v = text(t["value"] as! String, x, 14, font(32, .semibold, digits: true), primary)
            text(t["unit"] as! String, x + v.width + 4, 14 + 32 * 0.95 - 17, font(17, .medium), secondary)
            text(t["caption"] as! String, x, 60, font(12.5, .regular), secondary, width: tw)
        }
    }
}

let scale: CGFloat = 2
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(W * scale), pixelsHigh: Int(H * scale), bitsPerSample: 8, samplesPerPixel: 4,
                           hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
rep.size = NSSize(width: W, height: H)
NSGraphicsContext.saveGraphicsState()
let ctx = NSGraphicsContext(bitmapImageRep: rep)!
NSGraphicsContext.current = ctx
// y down, as the layout above is written.
ctx.cgContext.translateBy(x: 0, y: H)
ctx.cgContext.scaleBy(x: 1, y: -1)
let flipped = NSGraphicsContext(cgContext: ctx.cgContext, flipped: true)
NSGraphicsContext.current = flipped
ctx.cgContext.clear(CGRect(x: 0, y: 0, width: W, height: H))
draw()
NSGraphicsContext.restoreGraphicsState()
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
