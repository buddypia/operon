import OperonRemoteKit
import UIKit

/// Lays out the terminal's text for its text view, and draws it for
/// `TerminalRowCanvas`. The text view draws in tiles, and draws every tile on
/// screen again whatever changed, so its own drawing is left out.
final class TerminalLayoutManager: NSLayoutManager {
    /// Where the text view draws: a drag preview, drawn elsewhere, is kept.
    var leftOutOrigin: CGPoint?

    override func drawBackground(forGlyphRange glyphs: NSRange, at origin: CGPoint) {
        guard origin != leftOutOrigin else { return }
        super.drawBackground(forGlyphRange: glyphs, at: origin)
    }

    override func drawGlyphs(forGlyphRange glyphs: NSRange, at origin: CGPoint) {
        guard origin != leftOutOrigin else { return }
        super.drawGlyphs(forGlyphRange: glyphs, at: origin)
    }

    func drawRow(_ glyphs: NSRange, at origin: CGPoint) {
        super.drawBackground(forGlyphRange: glyphs, at: origin)
        super.drawGlyphs(forGlyphRange: glyphs, at: origin)
    }
}

/// Draws the rows on screen, each once, in a layer of its own. A row that stays
/// the same keeps its layer, which at most moves.
final class TerminalRowCanvas: UIView {
    private let layout: TerminalLayoutManager
    private let container: NSTextContainer
    /// Where the text starts, in the coordinates of the text view.
    private let textOrigin: CGPoint
    private var shown: TerminalFrame = .empty
    private var fontSize: Double = 0
    private var rowLayers: [RowLayer] = []
    private var emptyRowHeight: CGFloat?

    /// Glyphs may reach a little out of their line.
    private static let bleed: CGFloat = 2
    /// A row larger than this is drawn in part, and again once the screen
    /// reaches the next part: no layer may be larger than a texture.
    private static let windowSide: CGFloat = 1024

    init(layout: TerminalLayoutManager, container: NSTextContainer, textOrigin: CGPoint) {
        self.layout = layout
        self.container = container
        self.textOrigin = textOrigin
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isAccessibilityElement = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    /// The layout manager holds the text of `frame` from now on.
    func show(_ frame: TerminalFrame, fontSize: Double) {
        if self.fontSize != fontSize {
            self.fontSize = fontSize
            forgetRows()
        }
        shown = frame
    }

    /// For when the lines are broken in another way.
    func forgetRows() {
        emptyRowHeight = nil
        for layer in rowLayers { layer.row = nil }
    }

    /// Brings the layers in line with the part of the text that is on screen.
    func draw(visible: CGRect) {
        var held: [ObjectIdentifier: [RowLayer]] = [:]
        var spare: [RowLayer] = []
        for layer in rowLayers.reversed() {
            if let row = layer.row {
                held[ObjectIdentifier(row), default: []].append(layer)
            } else {
                spare.append(layer)
            }
        }
        var used: [RowLayer] = []
        var toDraw: [(layer: RowLayer, characters: NSRange)] = []
        let scale = traitCollection.displayScale

        forEachRow(in: visible) { row, characters, top, height in
            let layer = held[ObjectIdentifier(row)]?.popLast()
            let size = layer?.rowSize ?? self.size(of: characters)
            height = size.height
            let origin = CGPoint(x: self.textOrigin.x, y: self.textOrigin.y + top)
            let window = Self.window(around: visible.offsetBy(dx: -origin.x, dy: -origin.y), in: size)
            guard !window.isEmpty else {
                if let layer { spare.append(layer) }
                return
            }
            let frame = Self.pixelAligned(
                window.offsetBy(dx: origin.x, dy: origin.y).insetBy(dx: -Self.bleed, dy: -Self.bleed),
                scale: scale
            )
            let inFrame = CGPoint(x: origin.x - frame.minX, y: origin.y - frame.minY)
            let place = layer ?? RowLayer()
            if layer == nil || !place.holds(window: window, at: inFrame, scale: scale) {
                place.row = row
                place.rowSize = size
                place.window = window
                place.rowOrigin = inFrame
                place.contentsScale = scale
                toDraw.append((place, characters))
            }
            if place.frame != frame { place.frame = frame }
            used.append(place)
        }

        // A layer no row needs takes the next one that has none.
        spare += held.values.joined()
        for (index, item) in toDraw.enumerated() where item.layer.superlayer == nil {
            guard let old = spare.popLast() else {
                layer.addSublayer(item.layer)
                continue
            }
            old.take(over: item.layer)
            if let at = used.firstIndex(where: { $0 === item.layer }) { used[at] = old }
            toDraw[index].layer = old
        }
        for layer in spare { layer.removeFromSuperlayer() }
        rowLayers = used

        traitCollection.performAsCurrent {
            for (layer, characters) in toDraw {
                let glyphs = layout.glyphRange(forCharacterRange: characters, actualCharacterRange: nil)
                let origin = CGPoint(x: textOrigin.x - layer.frame.minX, y: textOrigin.y - layer.frame.minY)
                layer.paint = { [layout] in layout.drawRow(glyphs, at: origin) }
                layer.setNeedsDisplay()
                layer.displayIfNeeded()
                layer.paint = nil
            }
        }
    }

    /// The rows from the top of `visible` to its bottom. `body` says how high
    /// the row is, and so where the next one starts.
    private func forEachRow(
        in visible: CGRect,
        _ body: (_ row: TerminalRow, _ characters: NSRange, _ top: CGFloat, _ height: inout CGFloat) -> Void
    ) {
        guard !shown.rows.isEmpty, !visible.isEmpty, layout.numberOfGlyphs > 0 else { return }
        let above = CGPoint(x: 0, y: max(0, visible.minY - textOrigin.y))
        let firstGlyph = layout.glyphIndex(for: above, in: container)
        var index = shown.rowIndex(at: layout.characterIndexForGlyph(at: firstGlyph))
        let firstCharacter = shown.characters(ofRow: index).location
        var top = layout.lineFragmentRect(
            forGlyphAt: layout.glyphIndexForCharacter(at: firstCharacter),
            effectiveRange: nil
        ).minY
        let bottom = visible.maxY - textOrigin.y
        while index < shown.rows.count, top < bottom {
            let row = shown.rows[index]
            var height: CGFloat = 0
            if row.length == 0 {
                height = emptyRowHeight ?? size(of: NSRange(location: shown.characters(ofRow: index).location, length: 1)).height
                emptyRowHeight = height
            } else {
                body(row, shown.characters(ofRow: index), top, &height)
            }
            top += height
            index += 1
        }
    }

    private func size(of characters: NSRange) -> CGSize {
        let glyphs = layout.glyphRange(forCharacterRange: characters, actualCharacterRange: nil)
        var size = CGSize(width: layout.boundingRect(forGlyphRange: glyphs, in: container).maxX, height: 0)
        layout.enumerateLineFragments(forGlyphRange: glyphs) { line, used, _, _, _ in
            size.width = max(size.width, used.maxX)
            size.height += line.height
        }
        return size
    }

    private static func window(around visible: CGRect, in size: CGSize) -> CGRect {
        let left = (visible.minX / windowSide).rounded(.down) * windowSide
        let right = (visible.maxX / windowSide).rounded(.up) * windowSide
        let top = (visible.minY / windowSide).rounded(.down) * windowSide
        let bottom = (visible.maxY / windowSide).rounded(.up) * windowSide
        let window = CGRect(x: left, y: top, width: right - left, height: bottom - top)
        let inside = window.intersection(CGRect(origin: .zero, size: size))
        return inside.isNull ? .zero : inside
    }

    private static func pixelAligned(_ rect: CGRect, scale: CGFloat) -> CGRect {
        let left = (rect.minX * scale).rounded(.down) / scale
        let top = (rect.minY * scale).rounded(.down) / scale
        let right = (rect.maxX * scale).rounded(.up) / scale
        let bottom = (rect.maxY * scale).rounded(.up) / scale
        return CGRect(x: left, y: top, width: right - left, height: bottom - top)
    }
}

private final class RowLayer: CALayer {
    /// Nil once what is drawn here is out of date.
    var row: TerminalRow?
    var rowSize: CGSize = .zero
    /// The part of the row that is drawn.
    var window: CGRect = .zero
    /// Where the row starts in this layer. It changes only when the row moves
    /// by a part of a pixel, and then has to be drawn again to stay sharp.
    var rowOrigin: CGPoint = .zero
    var paint: (() -> Void)?

    override func action(forKey event: String) -> CAAction? { nil }

    override func draw(in context: CGContext) {
        UIGraphicsPushContext(context)
        paint?()
        UIGraphicsPopContext()
    }

    func holds(window: CGRect, at origin: CGPoint, scale: CGFloat) -> Bool {
        self.window == window
            && abs(rowOrigin.x - origin.x) < 0.01
            && abs(rowOrigin.y - origin.y) < 0.01
            && contentsScale == scale
    }

    func take(over other: RowLayer) {
        row = other.row
        rowSize = other.rowSize
        window = other.window
        rowOrigin = other.rowOrigin
        contentsScale = other.contentsScale
        frame = other.frame
    }
}
