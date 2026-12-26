import OperonRemoteKit
import SwiftUI

enum OperonPalette {
    static let bgWindow = Color(red: 0x1B / 255, green: 0x1B / 255, blue: 0x1B / 255)
    static let bgCard = Color(red: 0x1E / 255, green: 0x1E / 255, blue: 0x1E / 255)
    static let rowSelected = Color(white: 0x38 / 255)
    static let calm = Color(red: 0x7E / 255, green: 0xC4 / 255, blue: 0xB0 / 255)
    static let bgElevated = Color(red: 0x25 / 255, green: 0x27 / 255, blue: 0x2C / 255)
    static let bgTerminal = Color(red: 0x0A / 255, green: 0x0C / 255, blue: 0x10 / 255)
    static let fgTerminal = Color(red: 0xCE / 255, green: 0xD4 / 255, blue: 0xDE / 255)
    static let border = Color(red: 0x2C / 255, green: 0x2E / 255, blue: 0x33 / 255)
    static let text = Color(red: 0xEC / 255, green: 0xEF / 255, blue: 0xF4 / 255)
    static let textMuted = Color(red: 0x9B / 255, green: 0xA3 / 255, blue: 0xB0 / 255)
    static let accent = Color(red: 0xFF / 255, green: 0x94 / 255, blue: 0x38 / 255)
    static let success = Color(red: 0x37 / 255, green: 0xD2 / 255, blue: 0xA1 / 255)
    static let info = Color(red: 0x78 / 255, green: 0xAF / 255, blue: 0xFF / 255)
    static let warning = Color(red: 0xF6 / 255, green: 0xBB / 255, blue: 0x37 / 255)
    static let danger = Color(red: 0xEE / 255, green: 0x66 / 255, blue: 0x66 / 255)

    static func bucketColor(_ bucket: SessionStatusBucket) -> Color {
        switch bucket {
        case .waiting: return warning
        case .error: return danger
        case .working: return success
        case .done: return calm
        case .notStarted: return textMuted
        }
    }
}

struct OperonCardStyle: ViewModifier {
    var borderColor: Color = OperonPalette.border

    func body(content: Content) -> some View {
        content
            .padding(14)
            .background(OperonPalette.bgCard)
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .stroke(borderColor, lineWidth: 1)
            )
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

extension View {
    func operonCard(borderColor: Color = OperonPalette.border) -> some View {
        modifier(OperonCardStyle(borderColor: borderColor))
    }
}

/// A pane colour as a terminal shows it (change 358): the 16 ANSI colours,
/// the 6×6×6 cube and the grey ramp of the 256-colour palette, or 24-bit.
func terminalColor(_ color: TerminalColor) -> Color {
    func rgb(_ r: Int, _ g: Int, _ b: Int) -> Color {
        Color(red: Double(r) / 255, green: Double(g) / 255, blue: Double(b) / 255)
    }
    switch color {
    case .rgb(let r, let g, let b):
        return rgb(Int(r), Int(g), Int(b))
    case .indexed(let index):
        let ansi: [(Int, Int, Int)] = [
            (0x1D, 0x1F, 0x24), (0xEE, 0x66, 0x66), (0x37, 0xD2, 0xA1), (0xF6, 0xBB, 0x37),
            (0x78, 0xAF, 0xFF), (0xC6, 0x8A, 0xF0), (0x4F, 0xC8, 0xD8), (0xCE, 0xD4, 0xDE),
            (0x6B, 0x72, 0x80), (0xFF, 0x8A, 0x8A), (0x6E, 0xE7, 0xB7), (0xFF, 0xD8, 0x6B),
            (0xA5, 0xC8, 0xFF), (0xE0, 0xB0, 0xFF), (0x8A, 0xE6, 0xF0), (0xFF, 0xFF, 0xFF),
        ]
        let i = Int(index)
        if i < 16 {
            let c = ansi[i]
            return rgb(c.0, c.1, c.2)
        }
        if i < 232 {
            let cube = i - 16
            let level = { (v: Int) in v == 0 ? 0 : 55 + v * 40 }
            return rgb(level(cube / 36), level((cube / 6) % 6), level(cube % 6))
        }
        let grey = 8 + (i - 232) * 10
        return rgb(grey, grey, grey)
    }
}
