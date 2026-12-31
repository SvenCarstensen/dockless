// Draw the package mark in the bottom left of the native Installer sidebar.
import AppKit

let directory = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
for dark in [false, true] {
    let image = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: 146, pixelsHigh: 110,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    let graphics = NSGraphicsContext(bitmapImageRep: image)!
    NSGraphicsContext.current = graphics
    let ctx = graphics.cgContext
    ctx.clear(CGRect(x: 0, y: 0, width: 146, height: 110))
    func face(_ color: UInt32, _ points: [(Int, Int)]) {
        ctx.setFillColor(
            red: CGFloat(color >> 16) / 255, green: CGFloat(color >> 8 & 255) / 255,
            blue: CGFloat(color & 255) / 255, alpha: 1)
        ctx.beginPath()
        ctx.addLines(between: points.map { CGPoint(x: $0.0, y: $0.1) })
        ctx.closePath()
        ctx.fillPath()
    }
    face(dark ? 0x94DAFF : 0x67C3FD, [(39, 72), (72, 90), (105, 72), (72, 54)])
    face(dark ? 0x509EF5 : 0x327BEE, [(39, 68), (70, 51), (70, 17), (39, 34)])
    face(dark ? 0x346BE6 : 0x214DCC, [(74, 51), (105, 68), (105, 34), (74, 17)])
    face(dark ? 0xE2F8FF : 0xDCFAFF, [(53, 80), (60, 84), (93, 66), (86, 62)])
    face(0xB0E8FF, [(86, 58), (93, 62), (93, 50), (86, 46)])
    NSGraphicsContext.restoreGraphicsState()
    let output = directory.appendingPathComponent(dark ? "Dark.png" : "Light.png")
    try image.representation(using: .png, properties: [:])!.write(to: output)
}
