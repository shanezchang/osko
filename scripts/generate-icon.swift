#!/usr/bin/env swift
import AppKit
import CoreGraphics
import Foundation

// Generates the Osko macOS AppIcon (.iconset PNGs):
// Swiss Bauhaus warm archival ivory squircle + asymmetric golden-ratio ink-black load curve
// + subtle warm-stone time-selection band + calibrated bottom ruler + vermilion peak registration dot.

guard CommandLine.arguments.count >= 2 else {
    fputs("Usage: generate-icon.swift <output.iconset>\n", stderr)
    exit(1)
}

let outputDir = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)

let specs: [(String, Int)] = [
    ("icon_16x16", 16), ("icon_16x16@2x", 32),
    ("icon_32x32", 32), ("icon_32x32@2x", 64),
    ("icon_128x128", 128), ("icon_128x128@2x", 256),
    ("icon_256x256", 256), ("icon_256x256@2x", 512),
    ("icon_512x512", 512), ("icon_512x512@2x", 1024)
]

let cs = CGColorSpaceCreateDeviceRGB()

func rgba(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> CGColor {
    CGColor(colorSpace: cs, components: [r, g, b, a])!
}

/// Approximates Apple's macOS continuous superellipse squircle (n ≈ 4.65).
func appleSquirclePath(in rect: CGRect, steps: Int = 260) -> CGPath {
    let path = CGMutablePath()
    let cx = rect.midX
    let cy = rect.midY
    let rx = rect.width / 2.0
    let ry = rect.height / 2.0
    let exp: Double = 2.0 / 4.65

    for i in 0...steps {
        let theta = (Double(i) / Double(steps)) * 2.0 * Double.pi
        let ct = cos(theta)
        let st = sin(theta)
        let x = cx + rx * CGFloat(copysign(pow(abs(ct), exp), ct))
        let y = cy + ry * CGFloat(copysign(pow(abs(st), exp), st))
        if i == 0 {
            path.move(to: CGPoint(x: x, y: y))
        } else {
            path.addLine(to: CGPoint(x: x, y: y))
        }
    }
    path.closeSubpath()
    return path
}

let paperLight = rgba(0.964, 0.960, 0.938, 1.0)
let paperMid = rgba(0.953, 0.949, 0.925, 1.0)
let paperEdge = rgba(0.935, 0.930, 0.906, 1.0)
let inkColor = rgba(0.085, 0.088, 0.092, 1.0)
let vermilion = rgba(0.895, 0.255, 0.135, 1.0)
let bandGray = rgba(0.865, 0.860, 0.835, 0.72)

for (name, px) in specs {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: px,
        pixelsHigh: px,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!

    guard let nsCtx = NSGraphicsContext(bitmapImageRep: rep) else { continue }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = nsCtx
    let ctx = nsCtx.cgContext
    ctx.interpolationQuality = .high
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let scale = CGFloat(px) / 1024.0
    ctx.scaleBy(x: scale, y: scale)

    // macOS HIG standard icon tile: 824x824 centered inside 1024x1024
    let bodyRect = CGRect(x: 100, y: 100, width: 824, height: 824)
    let squircle = appleSquirclePath(in: bodyRect)

    // 1. Native Dock soft drop shadow
    ctx.saveGState()
    ctx.setShadow(offset: CGSize(width: 0, height: -14), blur: 26, color: rgba(0, 0, 0, 0.28))
    ctx.addPath(squircle)
    ctx.setFillColor(paperMid)
    ctx.fillPath()
    ctx.restoreGState()

    // 2. Clipped Swiss archival ivory body
    ctx.saveGState()
    ctx.addPath(squircle)
    ctx.clip()

    let paperGrad = CGGradient(
        colorsSpace: cs,
        colors: [paperLight, paperMid, paperEdge] as CFArray,
        locations: [0.0, 0.55, 1.0]
    )!
    ctx.drawLinearGradient(
        paperGrad,
        start: CGPoint(x: 340, y: bodyRect.maxY),
        end: CGPoint(x: 700, y: bodyRect.minY),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )

    // Coordinate transform from 0..1024 full-bleed design space into 824x824 bodyRect
    ctx.saveGState()
    ctx.translateBy(x: bodyRect.minX, y: bodyRect.minY)
    ctx.scaleBy(x: bodyRect.width / 1024.0, y: bodyRect.height / 1024.0)

    // Subtle vertical warm-stone selection band framing the golden-ratio peak (echoes Timeline brush)
    ctx.setFillColor(bandGray)
    ctx.fill(CGRect(x: 564, y: 120, width: 206, height: 784))

    // Minimalist architectural ruler baseline along bottom
    let baseY: CGFloat = 238
    ctx.setStrokeColor(inkColor)
    ctx.setLineWidth(8)
    ctx.move(to: CGPoint(x: 118, y: baseY))
    ctx.addLine(to: CGPoint(x: 906, y: baseY))
    ctx.strokePath()

    for i in 0...8 {
        let x = 118 + CGFloat(i) * (788.0 / 8.0)
        let isMajor = (i == 0 || i == 4 || i == 8)
        ctx.setLineWidth(isMajor ? 7 : 5)
        ctx.move(to: CGPoint(x: x, y: baseY))
        ctx.addLine(to: CGPoint(x: x, y: baseY - (isMajor ? 36 : 22)))
        ctx.strokePath()
    }

    // Crisp vertical reticle hairline anchored through golden-ratio peak (x = 668)
    ctx.setStrokeColor(rgba(0.085, 0.088, 0.092, 0.45))
    ctx.setLineWidth(4.5)
    ctx.move(to: CGPoint(x: 668, y: 840))
    ctx.addLine(to: CGPoint(x: 668, y: baseY - 32))
    ctx.strokePath()

    // Bold asymmetric Swiss cubic-Bézier telemetry wave
    let wave = CGMutablePath()
    wave.move(to: CGPoint(x: 118, y: 356))
    wave.addCurve(to: CGPoint(x: 296, y: 446), control1: CGPoint(x: 192, y: 356), control2: CGPoint(x: 234, y: 446))
    wave.addCurve(to: CGPoint(x: 452, y: 332), control1: CGPoint(x: 358, y: 446), control2: CGPoint(x: 396, y: 332))
    wave.addCurve(to: CGPoint(x: 668, y: 734), control1: CGPoint(x: 534, y: 332), control2: CGPoint(x: 582, y: 734))
    wave.addCurve(to: CGPoint(x: 906, y: 372), control1: CGPoint(x: 754, y: 734), control2: CGPoint(x: 814, y: 372))

    ctx.addPath(wave)
    ctx.setStrokeColor(inkColor)
    ctx.setLineWidth(42)
    ctx.setLineCap(.round)
    ctx.setLineJoin(.round)
    ctx.strokePath()

    // Crisp isolation halo (exact opaque composite of bandGray over paperMid) + iconic Swiss vermilion dot
    let rOuter: CGFloat = 68
    let rDot: CGFloat = 52
    ctx.setFillColor(rgba(0.890, 0.885, 0.860, 1.0))
    ctx.fillEllipse(in: CGRect(x: 668 - rOuter, y: 734 - rOuter, width: rOuter * 2, height: rOuter * 2))
    ctx.setFillColor(vermilion)
    ctx.fillEllipse(in: CGRect(x: 668 - rDot, y: 734 - rDot, width: rDot * 2, height: rDot * 2))

    ctx.restoreGState()

    // 3. Subtle macOS 27 inner top specular glass rim highlight
    let innerRim = appleSquirclePath(in: bodyRect.insetBy(dx: 3.5, dy: 3.5))
    ctx.addPath(innerRim)
    ctx.replacePathWithStrokedPath()
    ctx.clip()
    let rimGrad = CGGradient(
        colorsSpace: cs,
        colors: [rgba(1, 1, 1, 0.55), rgba(1, 1, 1, 0.16), rgba(1, 1, 1, 0.04)] as CFArray,
        locations: [0.0, 0.45, 1.0]
    )!
    ctx.drawLinearGradient(rimGrad, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 100), options: [])
    ctx.restoreGState()

    // 4. Crisp outer 2.5px hairline definition
    ctx.addPath(squircle)
    ctx.setStrokeColor(rgba(0, 0, 0, 0.15))
    ctx.setLineWidth(2.5)
    ctx.strokePath()

    NSGraphicsContext.restoreGraphicsState()

    let targetURL = outputDir.appendingPathComponent("\(name).png")
    try rep.representation(using: .png, properties: [:])!.write(to: targetURL)
}

print("Generated Osko 6C Swiss iconset at \(outputDir.path)")
