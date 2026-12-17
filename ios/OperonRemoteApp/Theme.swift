import SwiftUI

enum OperonPalette {
    static let bgWindow = Color(red: 0x1B / 255, green: 0x1B / 255, blue: 0x1B / 255)
    static let bgCard = Color(red: 0x1E / 255, green: 0x1E / 255, blue: 0x1E / 255)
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

    static func stateColor(for state: String) -> Color {
        switch state.lowercased() {
        case "waiting", "approval":
            return warning
        case "working", "running", "active":
            return info
        case "done", "completed", "idle", "ready":
            return success
        case "error", "failed":
            return danger
        default:
            return textMuted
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
