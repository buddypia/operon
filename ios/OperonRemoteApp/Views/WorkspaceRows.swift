import OperonRemoteKit
import SwiftUI

/// What a heading holds. The sentence is looked up where it is drawn.
enum WorkspaceCaption: Equatable {
    case projects(Int)
    case sessions(Int)

    var text: LocalizedStringKey {
        switch self {
        case .projects(let count): return "\(count) プロジェクト"
        case .sessions(let count): return "\(count) セッション"
        }
    }
}

/// The disclosure folds in place. The name opens project tools or the group,
/// just as on Mac, with a separate hit area for each action.
struct WorkspaceHeading: View {
    let name: String
    let appearance: RemoteAppearance?
    let fallback: String
    let counts: [WorkspaceStatus: Int]
    let caption: WorkspaceCaption
    let expanded: Bool
    let canFold: Bool
    let selected: Bool
    let toggle: () -> Void
    let open: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            Button(action: toggle) {
                Image(systemName: "chevron.right")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(OperonPalette.textMuted)
                    .rotationEffect(.degrees(expanded ? 90 : 0))
                    .opacity(canFold ? 1 : 0)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .disabled(!canFold)
            .accessibilityHidden(!canFold)
            .accessibilityLabel(
                expanded
                    ? String(localized: "\(name) を折りたたむ")
                    : String(localized: "\(name) を展開する")
            )
            Button(action: open) {
                FolderStatusRow(name: name, appearance: appearance, fallback: fallback,
                                counts: counts, caption: caption, selected: selected)
                    .contentShape(Rectangle())
            }
            .accessibilityHint("詳細を開きます")
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
        .buttonStyle(.plain)
        .padding(.trailing, 8)
        // Outlined as on the Mac: the selection fill stays the session row's.
        .overlay {
            if selected {
                RoundedRectangle(cornerRadius: OperonRadius.card)
                    .strokeBorder(OperonPalette.border, lineWidth: 1)
                    .allowsHitTesting(false)
            }
        }
        .overlay(alignment: .leading) {
            if let accent = appearance?.accent {
                Capsule().fill(accent).frame(width: 3, height: 32).allowsHitTesting(false)
            }
        }
    }
}

/// The home list makes every heading again when any session changes. What the
/// buttons do follows from the rest, so that is what is compared.
extension WorkspaceHeading: Equatable {
    nonisolated static func == (lhs: WorkspaceHeading, rhs: WorkspaceHeading) -> Bool {
        lhs.name == rhs.name && lhs.appearance == rhs.appearance && lhs.fallback == rhs.fallback
            && lhs.counts == rhs.counts && lhs.caption == rhs.caption && lhs.expanded == rhs.expanded
            && lhs.canFold == rhs.canFold && lhs.selected == rhs.selected
    }
}

struct FolderStatusRow: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let name: String
    let appearance: RemoteAppearance?
    let fallback: String
    let counts: [WorkspaceStatus: Int]
    let caption: WorkspaceCaption
    var selected = false

    var body: some View {
        HStack(spacing: 10) {
            WorkspaceMark(appearance: appearance, fallback: fallback)
            VStack(alignment: .leading, spacing: 4) {
                Text(name)
                    .font(.body.weight(.semibold))
                    .foregroundStyle(selected ? OperonPalette.accent : OperonPalette.textStrong)
                    .lineLimit(typeSize.isAccessibilitySize ? nil : 2)
                    .truncationMode(.middle)
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) {
                        Text(caption.text)
                        chips
                    }
                    if !counted.isEmpty { chips }
                    Text(caption.text)
                }
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Image(systemName: "chevron.right")
                .font(.caption2.weight(.semibold))
                .foregroundStyle(OperonPalette.textMuted)
                .accessibilityHidden(true)
        }
        .padding(.vertical, 6)
        .frame(minHeight: 50)
        .accessibilityElement(children: .combine)
    }

    private var counted: [WorkspaceStatus] {
        WorkspaceStatus.allCases.filter { counts[$0, default: 0] > 0 }
    }

    private var chips: some View {
        HStack(spacing: 8) {
            ForEach(counted, id: \.self) { status in
                let count = counts[status, default: 0]
                HStack(spacing: 3) {
                    Image(systemName: status.bucket.symbol)
                    Text("\(count)").monospacedDigit()
                }
                .font(.caption.weight(.medium))
                .foregroundStyle(OperonPalette.bucketColor(status.bucket))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(status.label) \(count) 件")
            }
        }
    }
}

struct WorkspaceTitle: View {
    let name: String
    let appearance: RemoteAppearance?
    let fallback: String

    var body: some View {
        HStack(spacing: 8) {
            WorkspaceMark(appearance: appearance, fallback: fallback, size: 28)
            Text(name)
                .font(.headline)
                .lineLimit(1)
                .truncationMode(.middle)
        }
    }
}

struct SessionLink: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(AppRouter.self) private var router
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let session: RemoteSessionEntry
    var inColumn = false
    @State private var showingPinInfo = false
    @State private var prompt: SessionPrompt?

    var body: some View {
        let archived = manager.isArchived(session.id)
        let pinned = session.pinned && !archived
        Button {
            if inColumn {
                router.path = [.session(session.id)]
            } else {
                router.open(.session(session.id))
            }
        } label: {
            SessionRow(session: session, selected: router.currentSessionId == session.id)
        }
        .buttonStyle(.plain)
        .contextMenu { SessionActionItems(session: session, prompt: $prompt) }
        .sessionPrompts($prompt)
        .swipeActions(edge: .trailing, allowsFullSwipe: !pinned) {
            if manager.permissionMode.allowsFullControl && pinned {
                Button { showingPinInfo = true } label: {
                    Label("ピン留め中", systemImage: "pin.fill")
                }
                .tint(OperonPalette.control)
            } else if manager.permissionMode.allowsFullControl {
                Button {
                    withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.22)) {
                        manager.setArchived(!archived, sessionId: session.id)
                    }
                } label: {
                    if archived {
                        Label("一覧に戻す", systemImage: "tray.and.arrow.up")
                    } else {
                        Label("アーカイブ", systemImage: "archivebox")
                    }
                }
                .disabled(!manager.phase.isOnline)
                .tint(OperonPalette.control)
            }
        }
        .alert("ピン留め中のセッションです", isPresented: $showingPinInfo) {
            Button("閉じる", role: .cancel) {}
        } message: {
            Text("アーカイブするには、Mac でピン留めを解除してください。")
        }
    }
}

struct SessionRow: View {
    @Environment(RemoteConnectionManager.self) private var manager
    @Environment(\.dynamicTypeSize) private var typeSize
    let session: RemoteSessionEntry
    let selected: Bool
    var summary: String?

    var body: some View {
        HStack(spacing: 12) {
            SessionMark(session: session)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 5) {
                    if session.pinned {
                        Image(systemName: "pin.fill").font(.caption2)
                            .accessibilityLabel("ピン留め中")
                    }
                    if session.unread {
                        Circle().fill(OperonPalette.accent).frame(width: 7, height: 7)
                            .accessibilityLabel("未読")
                    }
                    Text(session.name)
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(typeSize.isAccessibilitySize ? nil : 2)
                        .truncationMode(.middle)
                }
                .foregroundStyle(OperonPalette.textStrong)
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(secondaryInk)
                    .lineLimit(typeSize.isAccessibilitySize ? nil : 1)
                    .truncationMode(.middle)
                if let summary, !summary.isEmpty {
                    Text(summary)
                        .font(.caption)
                        .foregroundStyle(selected ? OperonPalette.text : OperonPalette.warning)
                        .lineLimit(2)
                }
                if typeSize.isAccessibilitySize { status }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !typeSize.isAccessibilitySize { status }
        }
        .padding(.vertical, 6)
        .padding(.horizontal, 8)
        .frame(minHeight: 48)
        .background(selected ? OperonPalette.rowSelected : .clear, in: RoundedRectangle(cornerRadius: OperonRadius.control))
        .overlay(alignment: .leading) {
            if selected { Capsule().fill(OperonPalette.accent).frame(width: 3, height: 32) }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// Muted and coloured words do not read on the selection.
    private var secondaryInk: Color {
        selected ? OperonPalette.text : OperonPalette.textMuted
    }

    private var status: some View {
        VStack(alignment: .trailing, spacing: 2) {
            Text(session.stateLabel)
                .foregroundStyle(selected ? OperonPalette.text : OperonPalette.stateColor(session.state))
            if let live = manager.session(session.id), live.state == "working", let start = live.working_since {
                TimelineView(.periodic(from: Date(timeIntervalSince1970: Double(start)), by: 60)) { tick in
                    if let elapsed = live.workingTime(at: tick.date) {
                        Text(elapsed).monospacedDigit().foregroundStyle(secondaryInk)
                    }
                }
            }
        }
        .font(.caption.weight(.medium))
        .fixedSize(horizontal: true, vertical: false)
    }

    private var subtitle: String {
        var parts = [agentLabel(session.agent)]
        if let branch = session.branch, !branch.isEmpty { parts.append(branch) }
        if let pct = manager.session(session.id)?.context_percent { parts.append(String(localized: "ctx \(Int(pct))%")) }
        return parts.joined(separator: " · ")
    }
}
