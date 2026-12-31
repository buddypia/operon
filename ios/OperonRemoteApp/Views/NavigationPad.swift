import SwiftUI

/// Enter and the arrow keys, always in the same place: under the right thumb,
/// outside anything that scrolls. They are the keys a CLI's list needs, and in
/// one scrolling row with twenty others each press began with looking for them
/// (change 396).
struct NavigationPad: View {
    enum Key {
        case up, down, left, right, enter
    }

    /// The remote permission without raw keys has no ← and →.
    var hasSideways = true
    let press: (Key) -> Void

    /// Apple's smallest comfortable target.
    static let keySize: CGFloat = 44
    static let gap: CGFloat = 5
    static let height = keySize * 2 + gap

    var body: some View {
        HStack(spacing: Self.gap) {
            if hasSideways {
                arrow("arrow.left", "左", .left).padding(.top, Self.keySize + Self.gap)
            }
            VStack(spacing: Self.gap) {
                arrow("arrow.up", "上", .up)
                arrow("arrow.down", "下", .down)
            }
            if hasSideways {
                arrow("arrow.right", "右", .right).padding(.top, Self.keySize + Self.gap)
            }
            Button { press(.enter) } label: {
                VStack(spacing: 3) {
                    Image(systemName: "return").font(.title3.weight(.bold))
                    Text("Enter").font(.caption2.weight(.semibold))
                }
            }
            .buttonStyle(PadKeyStyle(width: 64, height: Self.height, prominent: true))
            .accessibilityLabel("Enter")
        }
    }

    private func arrow(_ symbol: String, _ label: LocalizedStringKey, _ key: Key) -> some View {
        Button { press(key) } label: {
            Image(systemName: symbol).font(.body.weight(.semibold))
        }
        .buttonRepeatBehavior(.enabled)
        .buttonStyle(PadKeyStyle(width: Self.keySize, height: Self.keySize, prominent: false))
        .accessibilityLabel(label)
    }
}

private struct PadKeyStyle: ButtonStyle {
    let width: CGFloat
    let height: CGFloat
    let prominent: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(prominent ? OperonPalette.onAccent : OperonPalette.text)
            .frame(width: width, height: height)
            .background(
                prominent ? OperonPalette.accent : OperonPalette.control,
                in: RoundedRectangle(cornerRadius: OperonRadius.control)
            )
            .contentShape(Rectangle())
            .opacity(configuration.isPressed ? 0.55 : 1)
    }
}
