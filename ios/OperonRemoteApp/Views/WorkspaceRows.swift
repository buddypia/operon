import OperonRemoteKit
import SwiftUI

/// The disclosure folds in place. The name opens project tools or the group,
/// just as on Mac, with a separate hit area for each action.
struct WorkspaceHeading: View {
    let name: String
    let appearance: RemoteAppearance?
    let fallback: String
    let counts: SessionStatusCounts
    let caption: String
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
            .accessibilityLabel("\(name) を\(expanded ? "折りたたむ" : "展開する")")
            Button(action: open) {
                FolderStatusRow(name: name, appearance: appearance, fallback: fallback,
                                counts: counts, caption: caption, selected: selected)
                    .contentShape(Rectangle())
            }
            .accessibilityHint("詳細を開きます")
        }
        .buttonStyle(.plain)
        .overlay(alignment: .leading) {
            if let accent = appearance?.accent {
                Capsule().fill(accent).frame(width: 3, height: 32).allowsHitTesting(false)
            }
        }
    }
}

struct FolderStatusRow: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let name: String
    let appearance: RemoteAppearance?
    let fallback: String
    let counts: SessionStatusCounts
    let caption: String
    var selected = false

    var body: some View {
        HStack(spacing: 10) {
            WorkspaceMark(appearance: appearance, fallback: fallback)
            VStack(alignment: .leading, spacing: 4) {
                Text(name)
                    .font(.body.weight(.semibold))
                    .foregroundStyle(selected ? OperonPalette.accent : OperonPalette.text)
                    .lineLimit(typeSize.isAccessibilitySize ? nil : 2)
                    .truncationMode(.middle)
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) {
                        Text(caption)
                        chips
                    }
                    if counts.total > 0 { chips }
                    Text(caption)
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

    private var chips: some View {
        HStack(spacing: 8) {
            ForEach(counts.nonEmpty, id: \.bucket) { entry in
                HStack(spacing: 3) {
                    Image(systemName: entry.bucket.symbol)
                    Text("\(entry.count)").monospacedDigit()
                }
                .font(.caption.weight(.medium))
                .foregroundStyle(OperonPalette.bucketColor(entry.bucket))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(entry.bucket.label) \(entry.count) 件")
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
    @EnvironmentObject private var manager: RemoteConnectionManager
    @EnvironmentObject private var router: AppRouter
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
                .tint(.gray)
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
                .tint(archived ? .blue : .indigo)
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
                .foregroundStyle(OperonPalette.text)
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(OperonPalette.textMuted)
                    .lineLimit(typeSize.isAccessibilitySize ? nil : 1)
                    .truncationMode(.middle)
                if let summary, !summary.isEmpty {
                    Text(summary)
                        .font(.caption)
                        .foregroundStyle(OperonPalette.warning)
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
        .background(selected ? OperonPalette.rowSelected : .clear, in: RoundedRectangle(cornerRadius: 8))
        .overlay(alignment: .leading) {
            if selected { Capsule().fill(OperonPalette.accent).frame(width: 3, height: 32) }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var status: some View {
        VStack(alignment: .trailing, spacing: 2) {
            Text(session.stateLabel)
                .foregroundStyle(selected && session.bucket == .error
                                 ? OperonPalette.text : OperonPalette.bucketColor(session.bucket))
            if session.state == "working", let start = session.working_since {
                TimelineView(.periodic(from: Date(timeIntervalSince1970: Double(start)), by: 60)) { tick in
                    if let elapsed = session.workingTime(at: tick.date) {
                        Text(elapsed).monospacedDigit().foregroundStyle(OperonPalette.textMuted)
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
        if let pct = session.context_percent { parts.append("ctx \(pct)%") }
        return parts.joined(separator: " · ")
    }
}
