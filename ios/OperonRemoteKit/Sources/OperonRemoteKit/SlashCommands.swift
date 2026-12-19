import Foundation

/// A slash command a CLI agent takes in its composer, offered as a one-tap
/// shortcut in the session screen.
public struct SlashCommand: Equatable, Hashable, Sendable, Identifiable {
    /// What is typed, e.g. `/resume`.
    public let command: String
    /// Short Japanese label shown under the command.
    public let label: String
    /// The command opens a list to choose from with arrow keys and Enter, so the
    /// screen should show the raw terminal after sending it.
    public let opensPicker: Bool
    /// The command throws away the current conversation; ask before sending.
    public let confirms: Bool

    public var id: String { command }

    public init(_ command: String, _ label: String, opensPicker: Bool = false, confirms: Bool = false) {
        self.command = command
        self.label = label
        self.opensPicker = opensPicker
        self.confirms = confirms
    }
}

/// The commands people reach for most in each agent CLI, in the order shown.
/// Names were checked against the installed CLIs (Claude Code 2.1, Codex 0.179,
/// Gemini CLI 0.74, OpenCode 2.5). An agent missing here gets no shortcuts.
public enum SlashCommandCatalog {
    public static func commands(for agent: String) -> [SlashCommand] {
        switch agent {
        case "claude":
            return [
                SlashCommand("/resume", "再開", opensPicker: true),
                SlashCommand("/rewind", "巻き戻し", opensPicker: true),
                SlashCommand("/clear", "クリア", confirms: true),
                SlashCommand("/compact", "圧縮"),
                SlashCommand("/context", "コンテキスト"),
                SlashCommand("/model", "モデル", opensPicker: true),
                SlashCommand("/usage", "使用量", opensPicker: true),
            ]
        case "codex":
            return [
                SlashCommand("/resume", "再開", opensPicker: true),
                SlashCommand("/new", "新規チャット", confirms: true),
                SlashCommand("/compact", "圧縮"),
                SlashCommand("/diff", "差分"),
                SlashCommand("/review", "レビュー", opensPicker: true),
                SlashCommand("/model", "モデル", opensPicker: true),
                SlashCommand("/permissions", "権限", opensPicker: true),
                SlashCommand("/status", "状態"),
            ]
        case "gemini":
            return [
                SlashCommand("/resume", "再開", opensPicker: true),
                SlashCommand("/rewind", "巻き戻し", opensPicker: true),
                SlashCommand("/clear", "クリア", confirms: true),
                SlashCommand("/compress", "圧縮"),
                SlashCommand("/restore", "復元"),
                SlashCommand("/model", "モデル", opensPicker: true),
                SlashCommand("/stats", "統計"),
            ]
        case "opencode":
            return [
                SlashCommand("/sessions", "再開", opensPicker: true),
                SlashCommand("/undo", "元に戻す"),
                SlashCommand("/redo", "やり直し"),
                SlashCommand("/new", "新規セッション", confirms: true),
                SlashCommand("/compact", "圧縮"),
                SlashCommand("/models", "モデル", opensPicker: true),
                SlashCommand("/timeline", "タイムライン", opensPicker: true),
            ]
        default:
            return []
        }
    }
}
