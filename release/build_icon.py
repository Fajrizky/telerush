#!/usr/bin/env python3
"""Generate macOS AppIcon.icns for TeleRush offline using Swift + iconutil.

Renders the exact vector geometry of "The Swift Transcript" from
docs/branding/telerush-icon.svg across all 10 macOS HIG .iconset sizes.
"""

import argparse
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUTPUT = ROOT / "docs/branding/AppIcon.icns"

# Standard macOS .iconset entries from BRANDING.md §3C.
ICONSET_SIZES = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]

SWIFT_RENDERER = r'''
import AppKit
import CoreGraphics
import Foundation

func srgb(_ hex: UInt32, alpha: CGFloat = 1.0) -> CGColor {
    let r = CGFloat((hex >> 16) & 0xFF) / 255.0
    let g = CGFloat((hex >> 8) & 0xFF) / 255.0
    let b = CGFloat(hex & 0xFF) / 255.0
    return CGColor(colorSpace: CGColorSpaceCreateDeviceRGB(), components: [r, g, b, alpha])!
}

func renderIcon(size: Int, to url: URL) throws {
    let space = CGColorSpaceCreateDeviceRGB()
    guard let ctx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: 0,
        space: space,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        throw NSError(domain: "TeleRushIcon", code: 1, userInfo: [NSLocalizedDescriptionKey: "Failed to create CGContext"])
    }

    let fsize = CGFloat(size)
    ctx.clear(CGRect(x: 0, y: 0, width: fsize, height: fsize))
    ctx.setShouldAntialias(true)
    ctx.setAllowsAntialiasing(true)

    // Transform into SVG 1024x1024 top-left coordinate system.
    ctx.translateBy(x: 0, y: fsize)
    ctx.scaleBy(x: fsize / 1024.0, y: -fsize / 1024.0)

    // Squircle base: rect (100, 100, 824, 824), rx=186, vertical gradient #151B1B -> #183D38.
    let squircleRect = CGRect(x: 100, y: 100, width: 824, height: 824)
    let squirclePath = CGPath(roundedRect: squircleRect, cornerWidth: 186, cornerHeight: 186, transform: nil)
    ctx.saveGState()
    ctx.addPath(squirclePath)
    ctx.clip()
    let bgColors = [srgb(0x151B1B), srgb(0x183D38)] as CFArray
    let bgGrad = CGGradient(colorsSpace: space, colors: bgColors, locations: [0.0, 1.0])!
    ctx.drawLinearGradient(
        bgGrad,
        start: CGPoint(x: 0, y: 100),
        end: CGPoint(x: 0, y: 924),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )
    ctx.restoreGState()

    // Inner rim highlight: rect (106, 106, 812, 812), rx=180, stroke #71DECB at 0.18 alpha, width 5.
    let rimRect = CGRect(x: 106, y: 106, width: 812, height: 812)
    let rimPath = CGPath(roundedRect: rimRect, cornerWidth: 180, cornerHeight: 180, transform: nil)
    ctx.saveGState()
    ctx.addPath(rimPath)
    ctx.setStrokeColor(srgb(0x71DECB, alpha: 0.18))
    ctx.setLineWidth(5.0)
    ctx.strokePath()
    ctx.restoreGState()

    // Upper gliding blade (The Rush Blade): polygon (274,474), (756,282), (710,362), (274,536).
    let blade = CGMutablePath()
    blade.move(to: CGPoint(x: 274, y: 474))
    blade.addLine(to: CGPoint(x: 756, y: 282))
    blade.addLine(to: CGPoint(x: 710, y: 362))
    blade.addLine(to: CGPoint(x: 274, y: 536))
    blade.closeSubpath()
    ctx.saveGState()
    ctx.addPath(blade)
    ctx.clip()
    let bladeColors = [srgb(0x68D5C2), srgb(0x7EE8D6)] as CFArray
    let bladeGrad = CGGradient(colorsSpace: space, colors: bladeColors, locations: [0.0, 1.0])!
    ctx.drawLinearGradient(
        bladeGrad,
        start: CGPoint(x: 274, y: 536),
        end: CGPoint(x: 756, y: 282),
        options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
    )
    ctx.restoreGState()

    // Lower T-stem & parallel transcript wing (The Transcript Stem): solid #F1F5F4.
    let stem = CGMutablePath()
    stem.move(to: CGPoint(x: 402, y: 516))
    stem.addLine(to: CGPoint(x: 662, y: 412))
    stem.addLine(to: CGPoint(x: 616, y: 494))
    stem.addLine(to: CGPoint(x: 478, y: 549))
    stem.addLine(to: CGPoint(x: 478, y: 722))
    stem.addLine(to: CGPoint(x: 402, y: 752))
    stem.closeSubpath()
    ctx.saveGState()
    ctx.addPath(stem)
    ctx.setFillColor(srgb(0xF1F5F4))
    ctx.fillPath()
    ctx.restoreGState()

    guard let image = ctx.makeImage() else {
        throw NSError(domain: "TeleRushIcon", code: 2, userInfo: [NSLocalizedDescriptionKey: "Failed to create CGImage"])
    }
    let rep = NSBitmapImageRep(cgImage: image)
    rep.size = NSSize(width: size, height: size)
    guard let png = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "TeleRushIcon", code: 3, userInfo: [NSLocalizedDescriptionKey: "Failed to encode PNG"])
    }
    try png.write(to: url, options: .atomic)
}

let args = CommandLine.arguments
guard args.count == 2 else {
    fputs("usage: render_icon <iconset-dir>\n", stderr)
    exit(2)
}
let outDir = URL(fileURLWithPath: args[1], isDirectory: true)
let entries: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]
for (name, size) in entries {
    try renderIcon(size: size, to: outDir.appendingPathComponent(name))
}
'''


def validate_output_path(output):
    path = Path(output).expanduser().absolute()
    if path.suffix != ".icns":
        raise ValueError(f"Output path must end with .icns: {path}")
    return path


def build_icon(output):
    target = validate_output_path(output)
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="telerush-icon-") as temporary:
        staging = Path(temporary)
        script = staging / "render_icon.swift"
        iconset = staging / "AppIcon.iconset"
        temp_icns = staging / "AppIcon.icns"
        iconset.mkdir()
        script.write_text(SWIFT_RENDERER, encoding="utf-8")
        subprocess.run(
            ["/usr/bin/swift", str(script), str(iconset)],
            check=True,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        subprocess.run(
            ["/usr/bin/iconutil", "-c", "icns", str(iconset), "-o", str(temp_icns)],
            check=True,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        if not temp_icns.is_file() or temp_icns.read_bytes()[:4] != b"icns":
            raise ValueError("Generated file is not a valid .icns archive")
        temp_icns.replace(target)
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", default=str(DEFAULT_OUTPUT))
    args = parser.parse_args()
    try:
        print(build_icon(args.output))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"icon error: {error}\n")


if __name__ == "__main__":
    main()
