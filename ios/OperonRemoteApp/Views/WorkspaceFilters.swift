import OperonRemoteKit
import SwiftUI

extension WorkspaceStatus {
    var label: String {
        switch self {
        case .needsYou: return String(localized: "要対応")
        case .busy: return String(localized: "実行中")
        case .idle: return String(localized: "アイドル")
        }
    }

    var bucket: SessionStatusBucket {
        switch self {
        case .needsYou: return .waiting
        case .busy: return .working
        case .idle: return .done
        }
    }
}

struct WorkspaceFilters: View {
    @Binding var filter: WorkspaceFilter
    let column: WorkspaceColumn
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(spacing: 8) {
            let layout = typeSize.isAccessibilitySize
                ? AnyLayout(VStackLayout(spacing: 6))
                : AnyLayout(HStackLayout(spacing: 6))
            layout {
                ForEach(WorkspaceStatus.allCases, id: \.self) { status in
                    statusButton(status)
                }
            }
            ViewThatFits(in: .horizontal) {
                agentButtons
                ScrollView(.horizontal, showsIndicators: false) { agentButtons }
            }
            if filter.isActive {
                HStack {
                    Text("\(column.matchCount) 件のセッション")
                        .font(.subheadline.monospacedDigit())
                        .foregroundStyle(OperonPalette.textMuted)
                    Spacer()
                    Button {
                        change { filter = WorkspaceFilter() }
                    } label: {
                        Label("クリア", systemImage: "xmark.circle.fill")
                            .font(.subheadline.weight(.medium))
                            .frame(minHeight: 44)
                    }
                    .foregroundStyle(OperonPalette.accent)
                }
                .transition(.opacity)
            }
        }
        .buttonStyle(.plain)
    }

    private func statusButton(_ status: WorkspaceStatus) -> some View {
        let selected = filter.statuses.contains(status)
        let count = column.counts[status, default: 0]
        let color = OperonPalette.bucketColor(status.bucket)
        return Button {
            change { filter.statuses.formSymmetricDifference([status]) }
        } label: {
            VStack(spacing: 3) {
                HStack(spacing: 5) {
                    Image(systemName: status.bucket.symbol)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(color)
                    Text("\(count)")
                        .font(.headline.monospacedDigit())
                        .contentTransition(reduceMotion ? .identity : .numericText())
                }
                Text(status.label)
                    .font(.caption.weight(.medium))
            }
            .padding(.vertical, 7)
            .frame(maxWidth: .infinity, minHeight: 44)
            .foregroundStyle(selected ? color : OperonPalette.text)
            .background(selected ? color.opacity(0.14) : OperonPalette.control,
                        in: RoundedRectangle(cornerRadius: OperonRadius.card))
            .overlay {
                RoundedRectangle(cornerRadius: OperonRadius.card)
                    .strokeBorder(selected ? color : OperonPalette.borderSubtle, lineWidth: selected ? 1.5 : 1)
            }
            .contentShape(Rectangle())
        }
        .accessibilityLabel("\(status.label)、\(count) 件")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var agentButtons: some View {
        HStack(spacing: 2) {
            ForEach(WorkspaceAgent.allCases, id: \.self) { agent in
                let selected = filter.agents.contains(agent)
                let label = agent == .other ? String(localized: "その他") : agentLabel(agent.rawValue)
                Button {
                    change { filter.agents.formSymmetricDifference([agent]) }
                } label: {
                    Group {
                        if agent == .other {
                            Image(systemName: "ellipsis")
                                .font(.body.weight(.bold))
                                .foregroundStyle(OperonPalette.text)
                        } else {
                            AgentMark(agent: agent.rawValue, size: 24)
                        }
                    }
                    .opacity(!filter.agents.isEmpty && !selected ? 0.45 : 1)
                    .frame(minWidth: 44, maxWidth: .infinity, minHeight: 44)
                    .background(selected ? OperonPalette.rowSelected : .clear,
                                in: RoundedRectangle(cornerRadius: OperonRadius.control))
                    .overlay {
                        if selected {
                            RoundedRectangle(cornerRadius: OperonRadius.control).strokeBorder(OperonPalette.border)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .accessibilityLabel(label)
                .accessibilityAddTraits(selected ? .isSelected : [])
                .help(label)
            }
        }
        .padding(3)
        .background(OperonPalette.bgCard, in: RoundedRectangle(cornerRadius: OperonRadius.card))
        .overlay { RoundedRectangle(cornerRadius: OperonRadius.card).strokeBorder(OperonPalette.borderSubtle) }
    }

    private func change(_ update: () -> Void) {
        withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.2), update)
    }
}
