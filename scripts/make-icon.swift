import AppKit
import Foundation

func render(size: CGFloat, opaqueBackground: Bool, path: String) {
    let image = NSImage(size: NSSize(width: size, height: size))
    image.lockFocus()

    if opaqueBackground {
        let inset = size * 0.06
        let rect = NSRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
        let rounded = NSBezierPath(roundedRect: rect, xRadius: size * 0.22, yRadius: size * 0.22)
        let gradient = NSGradient(colors: [
            NSColor(srgbRed: 0.36, green: 0.55, blue: 1.0, alpha: 1),
            NSColor(srgbRed: 0.55, green: 0.36, blue: 0.96, alpha: 1),
        ])
        gradient?.draw(in: rounded, angle: -60)
    }

    // Paper plane glyph.
    let s = size / 1024.0
    let plane = NSBezierPath()
    plane.move(to: NSPoint(x: 286 * s, y: 706 * s))
    plane.line(to: NSPoint(x: 760 * s, y: 512 * s))
    plane.line(to: NSPoint(x: 286 * s, y: 318 * s))
    plane.line(to: NSPoint(x: 286 * s, y: 466 * s))
    plane.line(to: NSPoint(x: 556 * s, y: 512 * s))
    plane.line(to: NSPoint(x: 286 * s, y: 558 * s))
    plane.close()
    if opaqueBackground {
        NSColor.white.setFill()
    } else {
        NSColor.black.setFill()
    }
    plane.fill()

    image.unlockFocus()

    guard
        let tiff = image.tiffRepresentation,
        let bitmap = NSBitmapImageRep(data: tiff),
        let png = bitmap.representation(using: .png, properties: [:])
    else {
        FileHandle.standardError.write("failed to encode png\n".data(using: .utf8)!)
        exit(1)
    }
    try! png.write(to: URL(fileURLWithPath: path))
    print("wrote \(path)")
}

let args = CommandLine.arguments
let outDir = args.count > 1 ? args[1] : "."
render(size: 1024, opaqueBackground: true, path: "\(outDir)/app-icon.png")
render(size: 44, opaqueBackground: false, path: "\(outDir)/tray.png")
