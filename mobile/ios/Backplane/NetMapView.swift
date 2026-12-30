import SwiftUI
import UIKit

/// A map over the dimmed plot (PlotCanvas puts it above its drawing and redraws it with it), with its source, loads and peak marked: the desktop's
/// netmap.rs, Android's NetMapPaint. Paint only: a touch goes through to the plot. The words and places are PowerModel.swift's.
final class NetMapView: UIView {
    var map: NetMap? { didSet { if map !== oldValue { oldValue?.film?.moved = nil; map?.film?.moved = { [weak self] in self?.setNeedsDisplay() }; read(); setNeedsDisplay() } } }
    /// the size of the legend in the upper right corner, which the names keep off
    var legend = CGSize.zero { didSet { if legend != oldValue { setNeedsDisplay() } } }
    var off: UInt32 = 0, dim: UInt32 = 0, lift = 255
    /// points = micrometres × scale + offset
    var camera: () -> (scale: CGFloat, off: CGPoint) = { (0, .zero) }
    private var paths: [[(Int, CGPath)]] = []
    private var pictures: [UIImage?] = []

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false; isOpaque = false; backgroundColor = .clear; contentMode = .redraw
        isAccessibilityElement = true; accessibilityIdentifier = "data.viewer.map"
    }
    required init?(coder: NSCoder) { nil }

    private func read() {
        accessibilityLabel = map?.head(); accessibilityValue = map?.marks.map(\.text).joined(separator: ", ")
        paths = map?.layers.map { l in l.steps.map { s in
            let p = CGMutablePath()
            for r in s.rings where r.count > 2 { p.addLines(between: r); p.closeSubpath() }
            return (s.color, p)
        } } ?? []
        pictures = map?.layers.map { $0.png.flatMap { UIImage(data: $0) } } ?? []
    }

    /// A film's face at an instant.
    private func picture(_ film: HeatFilm, _ s: Double, back: Bool) -> UIImage? {
        guard let from = CGDataProvider(data: Data(film.pixels(s, back: back)) as CFData),
              let c = CGImage(width: film.nx, height: film.ny, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: film.nx * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                              bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue), provider: from, decode: nil, shouldInterpolate: true, intent: .defaultIntent) else { return nil }
        return UIImage(cgImage: c)
    }

    override func draw(_ rect: CGRect) {
        guard let map, let ctx = UIGraphicsGetCurrentContext() else { return }
        let (scale, at) = camera(); guard scale > 0 else { return }
        let light = traitCollection.userInterfaceStyle == .light
        let colours = (light ? map.light : map.dark).map { UIColor(red: CGFloat($0 >> 16 & 255) / 255, green: CGFloat($0 >> 8 & 255) / 255, blue: CGFloat($0 & 255) / 255, alpha: 1).cgColor }
        ctx.setFillColor(UIColor(BackplaneDesign.view).withAlphaComponent(map.sheet.isEmpty ? 0.72 : 0.43).cgColor); ctx.fill(bounds)
        let film = map.film, now = film.map { $0.seconds($0.way) } ?? 0
        for l in map.shown(off: off, lift: lift) {
            guard let i = map.layers.firstIndex(where: { $0.layer == l.layer }) else { continue }
            ctx.saveGState()
            ctx.translateBy(x: at.x, y: at.y); ctx.scaleBy(x: scale, y: scale)
            let alpha = map.opacity * ((0..<32).contains(l.layer) && dim >> UInt32(l.layer) & 1 == 1 ? 0.25 : 1)
            if let film, let pic = pictures[i], let box = l.box {
                // the instant's colours, cut to the board by the still picture's own edge
                ctx.saveGState(); ctx.clip(to: box); ctx.interpolationQuality = .high; ctx.setAlpha(alpha); ctx.beginTransparencyLayer(auxiliaryInfo: nil)
                picture(film, now, back: map.back(i))?.draw(in: film.box, blendMode: .normal, alpha: 1)
                pic.draw(in: box, blendMode: .destinationIn, alpha: 1)
                ctx.endTransparencyLayer(); ctx.restoreGState()
            } else if let pic = pictures[i], let box = l.box { ctx.interpolationQuality = .high; pic.draw(in: box, blendMode: .normal, alpha: alpha) }
            ctx.setAlpha(alpha)
            for (step, p) in paths[i] { ctx.addPath(p); ctx.setFillColor(colours[step]); ctx.fillPath() }
            ctx.restoreGState()
        }
        // a ring each, its name beside it; the wires' numbers first: the rest goes where they and the wires leave room
        let plain = UIColor(rgb: light ? 0x1b1d21 : 0xeef1f5), bad = UIColor(rgb: light ? 0xc93434 : 0xf06a6a)
        let plate = light ? UIColor(white: 1, alpha: 0.88) : UIColor(rgb: 0x0c0e12).withAlphaComponent(0.86)
        func screen(_ p: CGPoint) -> CGPoint { CGPoint(x: p.x * scale + at.x, y: p.y * scale + at.y) }
        let view = bounds.insetBy(dx: -20, dy: -20)
        let all = (film?.marks(map, now) ?? map.marks).map { (m: $0, p: screen($0.at)) }.filter { view.contains($0.p) }
        let on = all.filter { $0.m.overWire } + all.filter { !$0.m.overWire }
        var taken = on.filter { !$0.m.overWire }.map { let r: CGFloat = $0.m.fault ? 11 : 6; return CGRect(x: $0.p.x - r, y: $0.p.y - r, width: r * 2, height: r * 2) }
        if legend.width > 0 { taken.append(CGRect(x: bounds.width - legend.width - 8, y: 0, width: legend.width + 8, height: legend.height + 8)) }
        if !map.sheet.isEmpty { taken += map.wires.map { CGRect(origin: screen($0.origin), size: CGSize(width: $0.width * scale, height: $0.height * scale)) } }
        let font = UIFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        let names = on.map { x -> CGRect in
            let size = CGSize(width: ceil((x.m.text as NSString).size(withAttributes: [.font: font]).width) + 8, height: 16)
            return x.m.overWire ? NetMap.placeOver(x.p, size, width: bounds.width, taken: &taken) : NetMap.placeName(x.p, size, width: bounds.width, taken: &taken)
        }
        // a name that had to move away is tied to its ring; the ties lie under the rings, the rings under the names
        for (x, r) in zip(on, names) where abs(r.midY - x.p.y) > (x.m.overWire ? 16 : 1) {
            ctx.setLineWidth(1); ctx.setStrokeColor((x.m.bad ? bad : plain).cgColor)
            ctx.move(to: x.p); ctx.addLine(to: CGPoint(x: r.minX > x.p.x ? r.minX : r.maxX, y: r.midY)); ctx.strokePath()
        }
        ctx.setLineWidth(2)
        for x in on where !x.m.overWire {
            let r: CGFloat = x.m.fault ? 9 : 5, box = CGRect(x: x.p.x - r, y: x.p.y - r, width: r * 2, height: r * 2), ink = x.m.bad ? bad : plain
            if !x.m.fault { ctx.setFillColor((x.m.source ? ink : plate).cgColor); ctx.fillEllipse(in: box) }
            ctx.setStrokeColor(ink.cgColor); ctx.strokeEllipse(in: box)
        }
        for (x, r) in zip(on, names) {
            ctx.setFillColor(plate.cgColor); ctx.fill(r)
            (x.m.text as NSString).draw(at: CGPoint(x: r.minX + 4, y: r.midY - font.lineHeight / 2), withAttributes: [.font: font, .foregroundColor: x.m.bad ? bad : plain])
        }
    }
}
private extension UIColor {
    convenience init(rgb: UInt32) { self.init(red: CGFloat(rgb >> 16 & 255) / 255, green: CGFloat(rgb >> 8 & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1) }
}

/// What the map's colours mean: its ramp, foot down, with the hub's numbers beside it.
struct NetMapLegend: View {
    let map: NetMap
    @Environment(\.colorScheme) private var scheme
    var body: some View {
        let colours = scheme == .light ? map.light : map.dark; let tall: CGFloat = 104
        VStack(alignment: .leading, spacing: 2) {
            Text(map.head()).dui(12, weight: .semibold).foregroundStyle(BackplaneDesign.text).lineLimit(2)
            Text(map.of()).dui(11).foregroundStyle(BackplaneDesign.dim).lineLimit(2)
            HStack(alignment: .top, spacing: 6) {
                // each colour's band runs on under the one above it, so no line shows between two
                Canvas { ctx, size in
                    for (i, c) in colours.enumerated() {
                        ctx.fill(Path(CGRect(x: 0, y: 0, width: size.width, height: size.height * (1 - CGFloat(i) / CGFloat(colours.count)))),
                                 with: .color(Color(red: Double(c >> 16 & 255) / 255, green: Double(c >> 8 & 255) / 255, blue: Double(c & 255) / 255)))
                    }
                }.frame(width: 14, height: tall)
                ZStack(alignment: .topLeading) {
                    ForEach(Array(map.legend().enumerated()), id: \.offset) { _, t in
                        Text(t.text).dmono(10).foregroundStyle(BackplaneDesign.text).lineLimit(1).fixedSize().offset(y: tall * (1 - t.at) - 7)
                    }
                }.frame(height: tall, alignment: .topLeading)
            }.padding(.vertical, 7)
        }
        .padding(.horizontal, 8).padding(.vertical, 6).frame(maxWidth: 190, alignment: .leading).fixedSize()
        .background(BackplaneDesign.raised.opacity(0.94), in: RoundedRectangle(cornerRadius: DRadius.control))
        .overlay(RoundedRectangle(cornerRadius: DRadius.control).strokeBorder(BackplaneDesign.line, lineWidth: 1))
        .allowsHitTesting(false).accessibilityElement(children: .combine).accessibilityIdentifier("data.viewer.map.legend")
    }
}
