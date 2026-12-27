// Reproducible UniBenchmark icon master. Run on macOS: swift scripts/generate_icons.swift
import AppKit
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
func output(_ relative: String, _ size: Int, _ rounded: Bool = false, _ foregroundOnly: Bool = false) throws {
    let u = root.appendingPathComponent(relative)
    try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
    let cs = CGColorSpace(name: CGColorSpace.sRGB)!
    let c = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: size*4, space: cs, bitmapInfo: (rounded || foregroundOnly ? CGImageAlphaInfo.premultipliedLast : CGImageAlphaInfo.noneSkipLast).rawValue)!
    c.scaleBy(x: CGFloat(size)/1024, y: CGFloat(size)/1024)
    func color(_ r: CGFloat,_ g: CGFloat,_ b: CGFloat) -> CGColor { CGColor(red:r,green:g,blue:b,alpha:1) }
    let dark = color(0.035,0.075,0.17), blue = color(0.10,0.25,0.43), cyan = color(0.22,0.91,0.88), white = color(0.93,0.98,1)
    if !foregroundOnly {
        c.saveGState()
        let rect = rounded ? CGRect(x:42,y:42,width:940,height:940) : CGRect(x:0,y:0,width:1024,height:1024)
        c.addPath(CGPath(roundedRect:rect,cornerWidth:rounded ? 205 : 0,cornerHeight:rounded ? 205 : 0,transform:nil)); c.clip()
        c.setFillColor(dark); c.fill(CGRect(x:0,y:0,width:1024,height:1024))
        c.setFillColor(blue); c.fillEllipse(in:CGRect(x:-410,y:390,width:1350,height:1150))
        c.restoreGState()
    }
    // Segmented U-shaped gauge: white track with bright rising performance bars.
    // Android adapts this master into a safe-zone foreground with a smaller mark.
    if foregroundOnly { c.translateBy(x:180,y:180); c.scaleBy(x:664/1024.0,y:664/1024.0) }
    c.setStrokeColor(white); c.setLineWidth(68); c.setLineCap(.round); c.setLineJoin(.round)
    c.move(to:CGPoint(x:255,y:700)); c.addLine(to:CGPoint(x:255,y:455))
    c.addCurve(to:CGPoint(x:512,y:225),control1:CGPoint(x:255,y:310),control2:CGPoint(x:365,y:225))
    c.addCurve(to:CGPoint(x:769,y:455),control1:CGPoint(x:659,y:225),control2:CGPoint(x:769,y:310))
    c.addLine(to:CGPoint(x:769,y:700)); c.strokePath()
    for (x,h) in [(385,125),(512,230),(639,345)] {
        c.setFillColor(cyan)
        c.addPath(CGPath(roundedRect:CGRect(x:x-34,y:380,width:68,height:h),cornerWidth:24,cornerHeight:24,transform:nil)); c.fillPath()
    }
    let dest = CGImageDestinationCreateWithURL(u as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest,c.makeImage()!,nil)
    guard CGImageDestinationFinalize(dest) else { throw NSError(domain:"Icon",code:1) }
}
try output("assets/branding/unibenchmark.png",1024)
try output("app/ios/UniBenchmark/Assets.xcassets/AppIcon.appiconset/AppIcon.png",1024)
try output("app/harmonyos/AppScope/resources/base/media/app_icon.png",512)
try output("app/harmonyos/entry/src/main/resources/base/media/icon.png",512)
try output("app/linux/icons/com.localai.unibenchmark.png",256,true)
for (density,size) in [("mdpi",48),("hdpi",72),("xhdpi",96),("xxhdpi",144),("xxxhdpi",192)] {
    try output("app/android/app/src/main/res/mipmap-\(density)/ic_launcher.png",size,true)
    try output("app/android/app/src/main/res/drawable-\(density)/ic_launcher_foreground.png",Int(Double(size)*2.25),false,true)
}
for (name,size) in [("icon_16x16",16),("icon_16x16@2x",32),("icon_32x32",32),("icon_32x32@2x",64),("icon_128x128",128),("icon_128x128@2x",256),("icon_256x256",256),("icon_256x256@2x",512),("icon_512x512",512),("icon_512x512@2x",1024)] {
    try output("assets/branding/UniBenchmark.iconset/\(name).png",size,true)
}
for size in [16,32,48,256] { try output("app/windows/UniBenchmark/Assets/icon-\(size).png",size,true) }

// Package standard PNG-compressed ICNS and multi-resolution Windows ICO.
func be(_ n:Int)->Data { var x=UInt32(n).bigEndian; return Data(bytes:&x,count:4) }
func le16(_ n:Int)->Data { var x=UInt16(n).littleEndian; return Data(bytes:&x,count:2) }
func le32(_ n:Int)->Data { var x=UInt32(n).littleEndian; return Data(bytes:&x,count:4) }
let iconset=root.appendingPathComponent("assets/branding/UniBenchmark.iconset")
var entries=Data()
for (tag,name) in [("icp4","icon_16x16"),("icp5","icon_32x32"),("icp6","icon_32x32@2x"),("ic07","icon_128x128"),("ic08","icon_256x256"),("ic09","icon_512x512"),("ic10","icon_512x512@2x"),("ic11","icon_16x16@2x"),("ic12","icon_32x32@2x"),("ic13","icon_128x128@2x"),("ic14","icon_256x256@2x")] {
    let png=try Data(contentsOf:iconset.appendingPathComponent(name+".png"))
    entries.append(Data(tag.utf8)); entries.append(be(png.count+8)); entries.append(png)
}
var icns=Data("icns".utf8); icns.append(be(entries.count+8)); icns.append(entries)
try icns.write(to:root.appendingPathComponent("assets/branding/UniBenchmark.icns"))
try FileManager.default.removeItem(at:iconset)
let win=root.appendingPathComponent("app/windows/UniBenchmark/Assets")
var ico=le16(0)+le16(1)+le16(4), payload=Data()
for size in [16,32,48,256] {
    let url=win.appendingPathComponent("icon-\(size).png"), png=try Data(contentsOf:url)
    ico.append(contentsOf:[UInt8(size%256),UInt8(size%256),0,0]); ico.append(le16(1)); ico.append(le16(32)); ico.append(le32(png.count)); ico.append(le32(70+payload.count)); payload.append(png)
    try FileManager.default.removeItem(at:url)
}
ico.append(payload); try ico.write(to:win.appendingPathComponent("UniBenchmark.ico"))
