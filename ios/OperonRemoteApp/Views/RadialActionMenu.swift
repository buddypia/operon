import OperonRemoteKit
import SwiftUI

enum FloatingToolCard: Equatable {
    case dpad
    case keys
    case display
}

enum RadialMenuAction: Identifiable, Equatable {
    case dpad
    case keys
    case slash
    case directKeyboard
    case detail
    case display

    var id: String {
        switch self {
        case .dpad: return "dpad"
        case .keys: return "keys"
        case .slash: return "slash"
        case .directKeyboard: return "directKeyboard"
        case .detail: return "detail"
        case .display: return "display"
        }
    }

    var title: String {
        switch self {
        case .dpad: return String(localized: "方向")
        case .keys: return String(localized: "キー")
        case .slash: return String(localized: "コマンド")
        case .directKeyboard: return String(localized: "直接入力")
        case .detail: return String(localized: "差分")
        case .display: return String(localized: "表示")
        }
    }

    /// The fan has room for the short caption only; VoiceOver reads the screen's name.
    var spokenTitle: String { self == .detail ? String(localized: "会話と差分") : title }

    var systemImage: String {
        switch self {
        case .dpad: return "dpad.fill"
        case .keys: return "command"
        case .slash: return "slash.circle"
        case .directKeyboard: return "keyboard"
        case .detail: return "doc.text.magnifyingglass"
        case .display: return "textformat.size"
        }
    }
}

/// Thumb-anchored toggle button for the quarter-circle radial action menu.
struct RadialActionFAB: View {
    let isOpen: Bool
    let hasActiveCard: Bool
    let toggle: () -> Void

    var body: some View {
        let selected = isOpen || hasActiveCard
        Button(action: toggle) {
            ZStack {
                Circle()
                    .fill(selected ? OperonPalette.rowSelected : OperonPalette.control)
                    .frame(width: 44, height: 44)
                    .overlay {
                        Circle()
                            .strokeBorder(selected ? OperonPalette.selectionBorder : OperonPalette.borderSubtle)
                    }
                Image(systemName: "plus")
                    .font(.system(size: 19, weight: .bold))
                    .foregroundStyle(selected ? OperonPalette.textStrong : OperonPalette.text)
                    .rotationEffect(.degrees(isOpen ? 45 : 0))
            }
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(isOpen ? String(localized: "アクションメニューを閉じる") : String(localized: "アクションメニューを開く"))
    }
}

/// Native-feeling quarter-circle fan menu anchored to the bottom-trailing thumb area.
struct RadialActionOverlay: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.verticalSizeClass) private var heightClass
    let actions: [RadialMenuAction]
    let onSelect: (RadialMenuAction) -> Void
    let onDismiss: () -> Void
    @State private var expanded = false

    /// Far enough that the caption of one of five clears the circle below it.
    private let radius: CGFloat = 190
    private let startDegrees: Double = 180
    private let endDegrees: Double = 90

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            OperonPalette.scrim.opacity(expanded ? 0.5 : 0)
                .ignoresSafeArea()
                .onTapGesture(perform: onDismiss)

            ZStack(alignment: .center) {
                ForEach(Array(actions.enumerated()), id: \.element.id) { index, action in
                    let offset = fanOffset(index: index, count: actions.count)
                    Button {
                        onSelect(action)
                    } label: {
                        VStack(spacing: 3) {
                            Image(systemName: action.systemImage)
                                .font(.system(size: 17, weight: .semibold))
                                .foregroundStyle(OperonPalette.text)
                                .frame(width: 46, height: 46)
                                .background(OperonPalette.control, in: Circle())
                                .overlay {
                                    Circle()
                                        .strokeBorder(OperonPalette.border)
                                }
                                .shadow(color: OperonPalette.scrim.opacity(0.4), radius: 6, y: 2)
                            Text(action.title)
                                .font(.caption2.weight(.semibold))
                                .dynamicTypeSize(...DynamicTypeSize.xLarge)
                                .foregroundStyle(OperonPalette.text)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(OperonPalette.bgCard.opacity(0.92), in: Capsule())
                        }
                    }
                    .buttonStyle(.plain)
                    .offset(x: expanded ? offset.width : 0, y: expanded ? offset.height : 0)
                    .scaleEffect(expanded ? 1 : 0.45)
                    .opacity(expanded ? 1 : 0)
                    .animation(
                        reduceMotion
                            ? nil
                            : .spring(response: 0.28, dampingFraction: 0.72)
                                .delay(Double(index) * 0.02),
                        value: expanded
                    )
                    .accessibilityLabel(action.spokenTitle)
                }
            }
            .padding(.trailing, 30)
            .padding(.bottom, 86)
        }
        .onAppear {
            if reduceMotion {
                expanded = true
            } else {
                withAnimation(.spring(response: 0.28, dampingFraction: 0.72)) {
                    expanded = true
                }
            }
        }
    }

    private func fanOffset(index: Int, count: Int) -> CGSize {
        // On its side the phone is not tall enough for the quarter circle.
        if heightClass == .compact {
            return CGSize(width: -64 * CGFloat(count - 1 - index), height: 0)
        }
        guard count > 1 else {
            return CGSize(width: 0, height: -radius)
        }
        let step = (endDegrees - startDegrees) / Double(count - 1)
        let angle = (startDegrees + step * Double(index)) * .pi / 180.0
        return CGSize(
            width: cos(angle) * radius,
            height: -sin(angle) * radius
        )
    }
}

/// Floating D-Pad + quick navigation card shown on demand from the radial menu.
struct FloatingNavigationPadCard: View {
    let hasSideways: Bool
    let canRemoteScroll: Bool
    let isOnline: Bool
    let onNavigate: (NavigationPad.Key) -> Void
    let onQuickKey: (ApprovalAction, String) -> Void
    let onRemoteScroll: (Int16) -> Void
    let onScrollToBottom: () -> Void
    let onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("方向キー・操作", systemImage: "dpad.fill")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(OperonPalette.text)
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.body)
                        .foregroundStyle(OperonPalette.textMuted)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("方向キーを閉じる")
            }

            HStack(spacing: 12) {
                NavigationPad(hasSideways: hasSideways, press: onNavigate)
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 6) {
                        quickButton("Space", .space)
                        quickButton("Esc", .escape)
                    }
                    HStack(spacing: 6) {
                        quickButton("Tab", .tab)
                        quickButton("⇧Tab", .backTab)
                    }
                    quickButton("^C", .ctrlC, OperonPalette.danger)
                        .accessibilityLabel("中断（Ctrl+C）")
                    if canRemoteScroll {
                        HStack(spacing: 6) {
                            Button {
                                onRemoteScroll(5)
                            } label: {
                                Label("上", systemImage: "arrow.up")
                                    .font(.caption.weight(.semibold))
                            }
                            .buttonRepeatBehavior(.enabled)
                            .buttonStyle(.target)

                            Button {
                                onRemoteScroll(-5)
                            } label: {
                                Label("下", systemImage: "arrow.down")
                                    .font(.caption.weight(.semibold))
                            }
                            .buttonRepeatBehavior(.enabled)
                            .buttonStyle(.target)

                            Button {
                                onScrollToBottom()
                            } label: {
                                Image(systemName: "arrow.down.to.line")
                                    .font(.caption.weight(.semibold))
                            }
                            .buttonStyle(.target)
                            .accessibilityLabel("最新へ")
                        }
                    }
                }
                Spacer(minLength: 0)
            }
            .disabled(!isOnline)
        }
        .padding(10)
        .background(OperonPalette.bgCard)
        .overlay(alignment: .top) {
            Rectangle().fill(OperonPalette.borderSubtle).frame(height: 1)
        }
    }

    private func quickButton(
        _ title: String,
        _ action: ApprovalAction,
        _ tint: Color = OperonPalette.textMuted
    ) -> some View {
        Button {
            onQuickKey(action, title)
        } label: {
            // Beside the pad there is little room, and a key name must not wrap.
            Text(title).lineLimit(1).fixedSize()
        }
        .font(.caption.weight(.semibold))
        .buttonStyle(.target(tint))
    }
}

/// Floating display/zoom/copy controls card shown on demand from the radial menu.
struct FloatingDisplayCard: View {
    @Binding var fontSize: Double
    @Binding var wrapLines: Bool
    let hasOutput: Bool
    let canCopy: Bool
    let onCopyAll: () -> Void
    let onOpenDetail: () -> Void
    let onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("表示・コピー", systemImage: "textformat.size")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(OperonPalette.text)
                Spacer()
                Button(action: onClose) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.body)
                        .foregroundStyle(OperonPalette.textMuted)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("表示設定を閉じる")
            }

            HStack(spacing: 10) {
                HStack(spacing: 6) {
                    Button {
                        fontSize = max(6, fontSize - 1)
                    } label: {
                        Image(systemName: "minus.magnifyingglass")
                    }
                    .buttonStyle(.target)
                    .accessibilityLabel("文字を小さく")

                    Text("\(Int(fontSize.rounded()))pt")
                        .font(.caption.monospaced().weight(.semibold))
                        .foregroundStyle(OperonPalette.text)
                        .frame(minWidth: 36)

                    Button {
                        fontSize = min(20, fontSize + 1)
                    } label: {
                        Image(systemName: "plus.magnifyingglass")
                    }
                    .buttonStyle(.target)
                    .accessibilityLabel("文字を大きく")
                }

                Button("折り返し") { wrapLines.toggle() }
                    .font(.caption.weight(.semibold))
                    .buttonStyle(.target(selected: wrapLines))

                Spacer()
            }

            HStack(spacing: 8) {
                Button(action: onCopyAll) {
                    Label("出力をコピー", systemImage: "doc.on.doc")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.target)
                .disabled(!canCopy || !hasOutput)

                Button(action: onOpenDetail) {
                    Label("会話と差分", systemImage: "doc.text.magnifyingglass")
                        .font(.caption.weight(.semibold))
                }
                .buttonStyle(.target)

                Spacer()
            }
        }
        .padding(10)
        .background(OperonPalette.bgCard)
        .overlay(alignment: .top) {
            Rectangle().fill(OperonPalette.borderSubtle).frame(height: 1)
        }
    }
}
