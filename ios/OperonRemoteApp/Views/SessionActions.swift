import OperonRemoteKit
import SwiftUI

/// A choice in a session's menu that is asked about before it is sent.
enum SessionPrompt: Equatable {
    case rename(RemoteSessionEntry)
    case stop(RemoteSessionEntry)
    case restart(RemoteSessionEntry)

    var session: RemoteSessionEntry {
        switch self {
        case .rename(let session), .stop(let session), .restart(let session): return session
        }
    }

    var isRename: Bool {
        if case .rename = self { return true }
        return false
    }
}

/// The rows of a session's menu, one list for its tab, its row and the toolbar
/// (change 434). Draws nothing where the Mac would refuse every one of them.
struct SessionActionItems: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    let session: RemoteSessionEntry
    @Binding var prompt: SessionPrompt?
    var onArchived: () -> Void = {}

    var body: some View {
        if manager.canManageSessions {
            ForEach(
                SessionAction.available(for: session, archived: manager.isArchived(session.id)),
                id: \.self,
                content: button
            )
        }
    }

    @ViewBuilder
    private func button(_ action: SessionAction) -> some View {
        switch action {
        case .rename:
            Button { prompt = .rename(session) } label: {
                Label("名前を変更", systemImage: "pencil")
            }
        case .archive:
            Button {
                manager.setArchived(true, sessionId: session.id) { result in
                    if case .success = result { onArchived() }
                }
            } label: {
                Label("アーカイブ", systemImage: "archivebox")
            }
        case .unarchive:
            Button { manager.setArchived(false, sessionId: session.id) } label: {
                Label("一覧に戻す", systemImage: "tray.and.arrow.up")
            }
        case .restart:
            Button { prompt = .restart(session) } label: {
                Label("セッションを再起動", systemImage: "arrow.clockwise")
            }
        case .stop:
            Button(role: .destructive) { prompt = .stop(session) } label: {
                Label("セッションを停止", systemImage: "stop.circle")
            }
        }
    }
}

extension View {
    /// Asks what `SessionActionItems` left in `prompt`, and sends the answer.
    func sessionPrompts(
        _ prompt: Binding<SessionPrompt?>,
        onStopped: @escaping (String) -> Void = { _ in }
    ) -> some View {
        modifier(SessionPrompts(prompt: prompt, onStopped: onStopped))
    }
}

private struct SessionPrompts: ViewModifier {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Binding var prompt: SessionPrompt?
    let onStopped: (String) -> Void
    @State private var name = ""

    func body(content: Content) -> some View {
        content
            .onChange(of: prompt) { _, next in
                if case .rename(let session) = next { name = session.name }
            }
            .alert("名前を変更", isPresented: isPresented { $0.isRename }, presenting: prompt) { prompt in
                TextField("セッション名", text: $name)
                Button("変更") { manager.renameSession(prompt.session.id, to: name) }
                Button("キャンセル", role: .cancel) {}
            }
            .alert(confirmTitle, isPresented: isPresented { !$0.isRename }, presenting: prompt) { prompt in
                if case .restart(let session) = prompt {
                    Button("再起動") { manager.restartSession(session.id) }
                } else {
                    Button("停止", role: .destructive) {
                        let id = prompt.session.id
                        manager.stopSession(id) { result in
                            if case .success = result { onStopped(id) }
                        }
                    }
                }
                Button("キャンセル", role: .cancel) {}
            } message: { prompt in
                if case .restart(let session) = prompt {
                    Text("「\(session.name)」を Mac 側で再起動します。")
                } else {
                    Text("「\(prompt.session.name)」の Mac 上の tmux プロセスを終了します。作業フォルダのファイルは保持されます。")
                }
            }
    }

    private var confirmTitle: String {
        if case .restart = prompt { return String(localized: "セッションを再起動しますか？") }
        return String(localized: "セッションを停止しますか？")
    }

    private func isPresented(_ matches: @escaping (SessionPrompt) -> Bool) -> Binding<Bool> {
        Binding(
            get: { prompt.map(matches) ?? false },
            set: { if !$0 { prompt = nil } }
        )
    }
}
