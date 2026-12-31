import OperonRemoteKit
import SwiftUI

/// The dark tokens of DESIGN.md, under the same meaning as on the Mac.
enum OperonPalette {
    private static func rgb(_ hex: Int) -> Color {
        Color(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255)
    }

    static let bgWindow = rgb(0x1B1B1B)
    static let bgCard = rgb(0x1E1E1E)
    static let rowSelected = rgb(0x383838)
    /// The line around a choice that is on.
    static let selectionBorder = rgb(0xDCDCDC)
    static let calm = rgb(0x7EC4B0)
    /// Fill of chips, badges and resting controls. Muted text does not
    /// read on it (4.2:1): use `text` there.
    static let control = rgb(0x3C3C3C)
    static let bgTerminal = rgb(0x0A0C10)
    static let fgTerminal = rgb(0xCED4DE)
    /// Card outlines and rules.
    static let borderSubtle = rgb(0x3C3C3C)
    /// Outline of a text field, which has to stand out from its card.
    static let border = rgb(0x767676)
    static let textStrong = rgb(0xF2F2F2)
    static let text = rgb(0xCDCDCD)
    static let textMuted = rgb(0xA0A0A0)
    static let textFaint = rgb(0x999999)
    static let accent = rgb(0xFF9438)
    /// Ink on a filled accent or status colour.
    static let onAccent = rgb(0x1A1004)
    static let success = rgb(0x37D2A1)
    static let info = rgb(0x78AFFF)
    static let warning = rgb(0xF6BB37)
    static let danger = rgb(0xEE6666)
    static let sand = rgb(0xB49678)
    /// Dims what is behind a floating panel.
    static let scrim = Color.black.opacity(0xDC / 255)

    /// The colour of a session's own state, the one the Mac draws it in.
    static func stateColor(_ state: String) -> Color {
        switch state {
        case "stopping", "waiting", "blocked", "queued": return warning
        case "starting", "ready": return info
        case "working", "running": return success
        case "idle", "not-started", "at-prompt": return calm
        case "failed": return danger
        case "lost": return sand
        default: return textFaint
        }
    }

    /// The colour of a group of states: the three tiles and the counts in a
    /// folder row.
    static func bucketColor(_ bucket: SessionStatusBucket) -> Color {
        switch bucket {
        case .waiting: return warning
        case .error: return danger
        case .working: return success
        case .done, .notStarted: return calm
        }
    }
}

enum OperonRadius {
    static let control: CGFloat = 6
    static let card: CGFloat = 10
}

struct OperonCardStyle: ViewModifier {
    var borderColor: Color = OperonPalette.borderSubtle

    func body(content: Content) -> some View {
        content
            .padding(14)
            .background(OperonPalette.bgCard)
            .overlay(
                RoundedRectangle(cornerRadius: OperonRadius.card, style: .continuous)
                    .stroke(borderColor, lineWidth: 1)
            )
            .clipShape(RoundedRectangle(cornerRadius: OperonRadius.card, style: .continuous))
    }
}

/// The system's bordered button at the height a finger needs (44pt with the
/// padding the system adds). Every bordered button of the app is this one. Its
/// words are `text`, which reads on every fill; a colour in the fill says that
/// the button stops, refuses, approves or needs a second look. The filled one
/// starts the work of a screen or answers a question.
struct TargetButtonStyle: PrimitiveButtonStyle {
    var fill = OperonPalette.textMuted
    var filled = false
    var selected = false

    func makeBody(configuration: Configuration) -> some View {
        let button = Button(role: configuration.role, action: configuration.trigger) {
            configuration.label.frame(minWidth: 20, minHeight: 30)
        }
        if filled {
            button.buttonStyle(.borderedProminent)
                .tint(fill)
                .modifier(ButtonInk(ink: OperonPalette.onAccent))
        } else {
            button.buttonStyle(.bordered)
                .tint(fill)
                .modifier(ButtonInk(ink: selected ? OperonPalette.textStrong : OperonPalette.text))
                .overlay {
                    if selected { Capsule().strokeBorder(OperonPalette.selectionBorder) }
                }
                .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }
}

extension PrimitiveButtonStyle where Self == TargetButtonStyle {
    static var target: Self { Self() }
    static func target(_ fill: Color) -> Self { Self(fill: fill) }
    /// A key that stays down.
    static func target(selected: Bool) -> Self { Self(selected: selected) }
    static var prominentTarget: Self { Self(fill: OperonPalette.accent, filled: true) }
    static func prominentTarget(_ fill: Color) -> Self { Self(fill: fill, filled: true) }
    /// An answer to an agent's question: a refusal is quiet and red, as 「拒否」
    /// is, and every other answer is filled.
    static func answer(_ option: PromptOption) -> Self {
        let words = option.label.lowercased()
        if words.hasPrefix("no") || words.contains("拒否") || words.contains("deny") || words.contains("cancel") || words.contains("거부") || words.contains("취소") {
            return .target(OperonPalette.danger)
        }
        return .prominentTarget(option.index == 1 || option.selected ? OperonPalette.success : OperonPalette.accent)
    }
}

extension UIFont {
    /// The monospaced face at the size Dynamic Type gives `style`.
    static func monospaced(_ style: TextStyle) -> UIFont {
        .monospacedSystemFont(ofSize: preferredFont(forTextStyle: style).pointSize, weight: .regular)
    }
}

/// Ink of a button. A disabled one is drawn grey, where neither ink would read
/// as at rest.
private struct ButtonInk: ViewModifier {
    @Environment(\.isEnabled) private var isEnabled
    let ink: Color

    func body(content: Content) -> some View {
        content.foregroundStyle(isEnabled ? ink : OperonPalette.textMuted)
    }
}

/// A text field on a card, at the height a finger needs: the outline takes the
/// touch, not only the line of text inside it.
private struct OperonField: ViewModifier {
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        content
            .focused($focused)
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .frame(minHeight: 44)
            .background(OperonPalette.bgWindow, in: RoundedRectangle(cornerRadius: OperonRadius.control))
            .overlay(
                RoundedRectangle(cornerRadius: OperonRadius.control)
                    .strokeBorder(OperonPalette.border, lineWidth: 1)
            )
            .contentShape(Rectangle())
            .onTapGesture { focused = true }
    }
}

/// A word that tells one row of a list from another. A colour is for the one
/// that needs a second look.
struct RowBadge: View {
    private let label: Text
    var color: Color?

    init(title: LocalizedStringKey, color: Color? = nil) {
        self.label = Text(title)
        self.color = color
    }

    init(verbatim: String, color: Color? = nil) {
        self.label = Text(verbatim: verbatim)
        self.color = color
    }

    var body: some View {
        label
            .font(.caption2.weight(.semibold))
            .foregroundStyle(color ?? OperonPalette.text)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(color?.opacity(0.14) ?? OperonPalette.control, in: Capsule())
    }
}

extension View {
    func operonField() -> some View {
        modifier(OperonField())
    }

    func operonCard(borderColor: Color = OperonPalette.borderSubtle) -> some View {
        modifier(OperonCardStyle(borderColor: borderColor))
    }

    /// A small capsule in a band or floating over what it acts on. It is drawn
    /// smaller than the 44pt that takes the touch; its button is `.plain`.
    func pillLabel(fill: Color = OperonPalette.control, ink: Color = OperonPalette.text) -> some View {
        padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(fill, in: Capsule())
            .foregroundStyle(ink)
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
    }

    /// The same capsule as one of several choices.
    func pillLabel(selected: Bool) -> some View {
        padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(selected ? OperonPalette.rowSelected : OperonPalette.control, in: Capsule())
            .overlay {
                if selected { Capsule().strokeBorder(OperonPalette.selectionBorder) }
            }
            .foregroundStyle(selected ? OperonPalette.textStrong : OperonPalette.text)
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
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
            (0x7B, 0x84, 0x94), (0xEE, 0x66, 0x66), (0x37, 0xD2, 0xA1), (0xF6, 0xBB, 0x37),
            (0x78, 0xAF, 0xFF), (0xC1, 0x84, 0xFC), (0x3A, 0xCD, 0xDE), (0xCE, 0xD4, 0xDE),
            (0xA6, 0xAE, 0xBC), (0xFF, 0x80, 0x80), (0x68, 0xE8, 0xB1), (0xFF, 0xD2, 0x61),
            (0x97, 0xC4, 0xFF), (0xD5, 0xA8, 0xFF), (0x64, 0xE1, 0xEF), (0xF5, 0xF7, 0xFA),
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
