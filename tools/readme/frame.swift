// Puts a frame of the App in a macOS window: rounded corners, the traffic
// lights, a hairline edge and a soft shadow, on a clear backdrop, scaled to
// `width` pixels across the window.
//
// swift tools/readme/frame.swift <in.png> <out.png> <dark|light> <width> [x y w h]
//
// With a rectangle, in points from the window's top left, only that part.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let args = CommandLine.arguments
let (input, output, dark, width) = (args[1], args[2], args[3] != "light", Double(args[4])!)
let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: input) as CFURL, nil)!
var image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
if args.count == 9 {
    let r = args[5...8].map { Double($0)! * 2 }
    image = image.cropping(to: CGRect(x: r[0], y: r[1], width: r[2], height: r[3]))!
}
let scale = width / Double(image.width)
let (w, h) = (Double(image.width) * scale, Double(image.height) * scale)
// One point of the window, in pixels out: the frame is at 2x.
let pt = 2.0 * scale
let pad = 60.0 * pt
let canvas = CGContext(
    data: nil, width: Int(w + 2 * pad), height: Int(h + 2 * pad), bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
canvas.interpolationQuality = .high
let window = CGRect(x: pad, y: pad, width: w, height: h)
let radius = 16.0 * pt
let shape = CGPath(roundedRect: window, cornerWidth: radius, cornerHeight: radius, transform: nil)

canvas.saveGState()
canvas.setShadow(offset: CGSize(width: 0, height: -18 * pt), blur: 50 * pt, color: CGColor(gray: 0, alpha: dark ? 0.55 : 0.30))
canvas.addPath(shape)
canvas.setFillColor(CGColor(gray: 0, alpha: 1))
canvas.fillPath()
canvas.restoreGState()

canvas.saveGState()
canvas.addPath(shape)
canvas.clip()
canvas.draw(image, in: window)
canvas.restoreGState()

// The edge AppKit draws round a window.
canvas.addPath(CGPath(roundedRect: window.insetBy(dx: 0.5 * pt, dy: 0.5 * pt), cornerWidth: radius, cornerHeight: radius, transform: nil))
canvas.setStrokeColor(CGColor(gray: dark ? 1 : 0, alpha: dark ? 0.16 : 0.14))
canvas.setLineWidth(1 * pt)
canvas.strokePath()

// The traffic lights, on the line of the Sidebar's head.
let colors: [(Double, Double, Double)] = [(1.0, 0.373, 0.341), (0.996, 0.737, 0.180), (0.157, 0.784, 0.251)]
for (i, (r, g, b)) in colors.enumerated() {
    let center = CGPoint(x: pad + (20 + 20 * Double(i)) * pt, y: pad + h - 16 * pt)
    let d = 13 * pt
    let dot = CGRect(x: center.x - d / 2, y: center.y - d / 2, width: d, height: d)
    canvas.setFillColor(CGColor(srgbRed: r, green: g, blue: b, alpha: 1))
    canvas.fillEllipse(in: dot)
    canvas.setStrokeColor(CGColor(gray: 0, alpha: 0.18))
    canvas.setLineWidth(0.5 * pt)
    canvas.strokeEllipse(in: dot.insetBy(dx: 0.25 * pt, dy: 0.25 * pt))
}

let out = CGImageDestinationCreateWithURL(URL(fileURLWithPath: output) as CFURL, UTType.png.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(out, canvas.makeImage()!, nil)
CGImageDestinationFinalize(out)
