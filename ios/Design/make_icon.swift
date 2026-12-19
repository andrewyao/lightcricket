// Run "swift ios/Design/make_icon.swift" after replacing the 1024px iPhone artwork.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let ios = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
let source = ios.appending(path: "LightCricket/Assets.xcassets/AppIcon.appiconset/AppIcon.png")
let mac = ios.appending(path: "Mac/Assets.xcassets/AppIcon.appiconset")
let favicon = ios.deletingLastPathComponent().appending(path: "crates/client/favicon.png")
guard let file = CGImageSourceCreateWithURL(source as CFURL, nil),
    let artwork = CGImageSourceCreateImageAtIndex(file, 0, nil),
    artwork.width == 1024, artwork.height == 1024,
    [.none, .noneSkipFirst, .noneSkipLast].contains(artwork.alphaInfo)
else { fatalError("Expected an opaque 1024 × 1024 RGB icon at \(source.path)") }

func canvas(_ size: Int) -> CGContext {
    let ctx = CGContext(
        data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.interpolationQuality = .high
    return ctx
}

func write(_ image: CGImage, size: Int, to url: URL) {
    let ctx = canvas(size)
    ctx.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
    let output = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(output, ctx.makeImage()!, nil)
    guard CGImageDestinationFinalize(output) else { fatalError("Could not write \(url.path)") }
}

write(artwork, size: 64, to: favicon)

// Mac icons include their own rounded tile and shadow. Render once before downsampling.
let ctx = canvas(1024)
let bounds = CGRect(x: 100, y: 100, width: 824, height: 824)
let tile = CGPath(roundedRect: bounds, cornerWidth: 185, cornerHeight: 185, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -10), blur: 20, color: CGColor(gray: 0, alpha: 0.3))
ctx.addPath(tile)
ctx.fillPath()
ctx.restoreGState()
ctx.addPath(tile)
ctx.clip()
ctx.draw(artwork, in: bounds)
let icon = ctx.makeImage()!
for size in [16, 32, 64, 128, 256, 512, 1024] {
    write(icon, size: size, to: mac.appending(path: "\(size).png"))
}
