// Regenerates plugin/icon.png: swift plugin/assets/make-icon.swift plugin/icon.png
import AppKit
import CoreGraphics

// A glossy, pale-blue video camera on transparent background, in the style of
// Buzz's bundled plugin icons (the app draws the tile behind it). 376x376.
let size = 376
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                    space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.translateBy(x: 0, y: CGFloat(size)); ctx.scaleBy(x: 1, y: -1) // top-left origin
ctx.translateBy(x: 188, y: 188); ctx.scaleBy(x: 1.12, y: 1.12); ctx.translateBy(x: -192, y: -188)

func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> CGColor {
    CGColor(colorSpace: cs, components: [r/255, g/255, b/255, a])!
}

// Shapes: body (rounded rect) and lens (rounded wedge).
let body = CGPath(roundedRect: CGRect(x: 62, y: 112, width: 178, height: 152), cornerWidth: 44, cornerHeight: 44, transform: nil)
let lens = CGMutablePath()
lens.move(to: CGPoint(x: 252, y: 168))
lens.addLine(to: CGPoint(x: 300, y: 134))
lens.addQuadCurve(to: CGPoint(x: 322, y: 146), control: CGPoint(x: 322, y: 122))
lens.addLine(to: CGPoint(x: 322, y: 230))
lens.addQuadCurve(to: CGPoint(x: 300, y: 242), control: CGPoint(x: 322, y: 254))
lens.addLine(to: CGPoint(x: 252, y: 208))
lens.addQuadCurve(to: CGPoint(x: 252, y: 168), control: CGPoint(x: 240, y: 188))
lens.closeSubpath()

func fill(_ path: CGPath) {
    // Soft drop shadow for depth.
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: 10), blur: 18, color: color(40, 90, 140, 0.28))
    ctx.addPath(path); ctx.setFillColor(color(190, 220, 248)); ctx.fillPath()
    ctx.restoreGState()
    // Body gradient: near-white at the top to pale blue below.
    ctx.saveGState()
    ctx.addPath(path); ctx.clip()
    let box = path.boundingBox
    let g = CGGradient(colorsSpace: cs, colors: [color(246, 251, 255), color(196, 224, 250), color(160, 200, 240)] as CFArray,
                       locations: [0, 0.55, 1])!
    ctx.drawLinearGradient(g, start: CGPoint(x: box.minX, y: box.minY), end: CGPoint(x: box.minX + box.width * 0.25, y: box.maxY), options: [])
    // Glossy highlight near the top-left.
    let h = CGGradient(colorsSpace: cs, colors: [color(255, 255, 255, 0.85), color(255, 255, 255, 0)] as CFArray, locations: [0, 1])!
    ctx.drawRadialGradient(h, startCenter: CGPoint(x: box.minX + box.width * 0.3, y: box.minY + box.height * 0.22), startRadius: 0,
                           endCenter: CGPoint(x: box.minX + box.width * 0.3, y: box.minY + box.height * 0.22), endRadius: box.width * 0.45, options: [])
    // Inner rim darkening at the bottom edge for volume.
    let rim = CGGradient(colorsSpace: cs, colors: [color(120, 165, 215, 0), color(120, 165, 215, 0.35)] as CFArray, locations: [0.6, 1])!
    ctx.drawLinearGradient(rim, start: CGPoint(x: 0, y: box.minY), end: CGPoint(x: 0, y: box.maxY), options: [])
    ctx.restoreGState()
}
fill(body)
fill(lens)

let image = ctx.makeImage()!
let rep = NSBitmapImageRep(cgImage: image)
let png = rep.representation(using: .png, properties: [:])!
try! png.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
