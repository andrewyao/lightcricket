// Draws the app icon: the favicon's ball, on the outfield.
//   swift ios/Design/make_icon.swift ios/LightCricket/Assets.xcassets/AppIcon.appiconset/AppIcon.png
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let size = 1024
let space = CGColorSpace(name: CGColorSpace.sRGB)!
// The App Store refuses an icon with an alpha channel.
let ctx = CGContext(
    data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0, space: space,
    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!

func rgb(_ hex: Int) -> CGColor {
    let part = { (shift: Int) in CGFloat((hex >> shift) & 0xff) / 255 }
    return CGColor(colorSpace: space, components: [part(16), part(8), part(0), 1])!
}

// Mown stripes.
for i in 0..<8 {
    ctx.setFillColor(rgb(i % 2 == 0 ? 0x2f7a3b : 0x276a32))
    ctx.fill(CGRect(x: i * 128, y: 0, width: 128, height: size))
}

// The favicon's 32-unit square, y down, inset so the ball clears the corners.
let scale: CGFloat = 25
ctx.translateBy(x: 512, y: 512)
ctx.scaleBy(x: scale, y: -scale)
ctx.translateBy(x: -16, y: -16)

let ball = CGRect(x: 1, y: 1, width: 30, height: 30)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 50, color: rgb(0x0b1a14))
ctx.setFillColor(rgb(0xc4261d))
ctx.fillEllipse(in: ball)
ctx.restoreGState()

ctx.addEllipse(in: ball)
ctx.clip()
let leather = CGGradient(
    colorsSpace: space, colors: [rgb(0xf0503f), rgb(0xc4261d), rgb(0x7d120f)] as CFArray, locations: [0, 0.55, 1])!
let light = CGPoint(x: 1 + 0.36 * 30, y: 1 + 0.3 * 30)
ctx.drawRadialGradient(
    leather, startCenter: light, startRadius: 0, endCenter: light, endRadius: 24, options: .drawsAfterEndLocation)

ctx.translateBy(x: 16, y: 16)
ctx.rotate(by: 35 * .pi / 180)
ctx.translateBy(x: -16, y: -16)
ctx.setStrokeColor(rgb(0xf3f1e8))
func line(_ x: CGFloat, _ top: CGFloat, _ bottom: CGFloat, _ width: CGFloat, dash: [CGFloat]) {
    ctx.setLineWidth(width)
    ctx.setLineDash(phase: 0, lengths: dash)
    ctx.move(to: CGPoint(x: x, y: top))
    ctx.addLine(to: CGPoint(x: x, y: bottom))
    ctx.strokePath()
}
line(16, 1, 31, 2, dash: [])
line(11.5, 4.5, 27.5, 1.8, dash: [1.8, 1.9])
line(20.5, 4.5, 27.5, 1.8, dash: [1.8, 1.9])

let file = CGImageDestinationCreateWithURL(out as CFURL, UTType.png.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(file, ctx.makeImage()!, nil)
guard CGImageDestinationFinalize(file) else { fatalError("could not write \(out.path)") }
