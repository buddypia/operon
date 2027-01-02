import Foundation

/// How commands are grouped in the searchable command sheet on iOS.
public enum SlashCommandCategory: String, CaseIterable, Equatable, Hashable, Sendable, Identifiable {
    case cliSpecific = "cli_specific"
    case session = "session"
    case tools = "tools"

    public var id: String { rawValue }

    public var title: String {
        title(locale: .current)
    }

    public func title(locale: Locale = .current) -> String {
        switch self {
        case .cliSpecific: return KitL10n.string("CLI 専用・ワークフロー", locale: locale)
        case .session: return KitL10n.string("セッション・履歴", locale: locale)
        case .tools: return KitL10n.string("モデル・設定・ツール", locale: locale)
        }
    }
}

/// A slash command a CLI agent takes in its composer, offered as a one-tap
/// shortcut in the session screen and in the searchable command sheet.
public struct SlashCommand: Equatable, Hashable, Sendable, Identifiable {
    /// What is typed, e.g. `/resume`.
    public let command: String
    /// Short localized label shown under the command.
    public let label: String
    /// Short description shown in the searchable command sheet.
    public let detail: String
    /// Category used for filtering and sectioning in the command sheet.
    public let category: SlashCommandCategory
    /// Extra search terms (English, Japanese, Korean, aliases).
    public let keywords: [String]
    /// Whether this command also appears in the horizontal quick bar.
    public let quickBar: Bool
    /// Whether this command is specific to (or a signature workflow of) its CLI.
    public let cliSpecific: Bool
    /// The command opens a list to choose from with arrow keys and Enter, so the
    /// screen should show the raw terminal after sending it.
    public let opensPicker: Bool
    /// The command expects arguments after it; tapping inserts `"/cmd "` into
    /// the composer instead of sending immediately.
    public let takesArgument: Bool
    /// The command throws away the current conversation; ask before sending.
    public let confirms: Bool

    public var id: String { command }

    public init(
        _ command: String,
        _ label: String,
        detail: String = "",
        category: SlashCommandCategory = .session,
        keywords: [String] = [],
        quickBar: Bool = true,
        cliSpecific: Bool = false,
        opensPicker: Bool = false,
        takesArgument: Bool = false,
        confirms: Bool = false
    ) {
        self.command = command
        self.label = label
        self.detail = detail
        self.category = category
        self.keywords = keywords
        self.quickBar = quickBar
        self.cliSpecific = cliSpecific
        self.opensPicker = opensPicker
        self.takesArgument = takesArgument
        self.confirms = confirms
    }
}

/// The commands people reach for most in each agent CLI, in the order shown.
/// Operon stores Antigravity CLI (`agy`) under agent id `"gemini"`; `"agy"` is
/// accepted as an alias as well. An agent missing here gets no shortcuts.
public enum SlashCommandCatalog {
    private static func cmd(
        _ command: String,
        _ label: String,
        detail: String,
        category: SlashCommandCategory = .session,
        keywords: [String] = [],
        quickBar: Bool = true,
        cliSpecific: Bool = false,
        opensPicker: Bool = false,
        takesArgument: Bool = false,
        confirms: Bool = false,
        locale: Locale
    ) -> SlashCommand {
        SlashCommand(
            command,
            KitL10n.string(label, locale: locale),
            detail: KitL10n.string(detail, locale: locale),
            category: category,
            keywords: keywords,
            quickBar: quickBar,
            cliSpecific: cliSpecific,
            opensPicker: opensPicker,
            takesArgument: takesArgument,
            confirms: confirms
        )
    }

    private static let lists = NSCache<NSString, CommandList>()

    private final class CommandList {
        let commands: [SlashCommand]
        init(_ commands: [SlashCommand]) { self.commands = commands }
    }

    /// The session screen asks each time it is drawn, and every label in a list
    /// is looked up in the string table, so a list is put together once.
    public static func commands(for agent: String, locale: Locale = .current) -> [SlashCommand] {
        let key = "\(KitL10n.resolvedLanguageCode(locale)) \(agent)" as NSString
        if let list = lists.object(forKey: key) { return list.commands }
        let list = CommandList(list(for: agent, locale: locale))
        lists.setObject(list, forKey: key)
        return list.commands
    }

    private static func list(for agent: String, locale: Locale) -> [SlashCommand] {
        switch agent {
        case "gemini", "agy":
            return [
                // CLI-specific & workflow (Antigravity CLI / agy)
                cmd(
                    "/swarm", "スウォーム",
                    detail: "複数エージェントで並列作業・検証を実行",
                    category: .cliSpecific,
                    keywords: ["multi", "agent", "parallel", "board", "並列", "チーム", "스웜", "병렬"],
                    quickBar: true, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/goal", "ゴール実行",
                    detail: "目標を達成・検証するまで自律的に継続",
                    category: .cliSpecific,
                    keywords: ["autonomous", "loop", "until", "done", "自律", "目標", "골", "목표"],
                    quickBar: true, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/teamwork", "チームワーク",
                    detail: "大規模・長期プロジェクト向けエージェントチームを起動",
                    category: .cliSpecific,
                    keywords: ["team", "project", "multi", "大規模", "チーム", "팀워크", "팀"],
                    quickBar: true, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/plan", "計画",
                    detail: "実装前に調査・設計してレビュー可能な計画を作成",
                    category: .cliSpecific,
                    keywords: ["design", "spec", "planning", "設計", "계획", "플랜"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/grill-me", "ヒアリング",
                    detail: "推奨回答付きの質問で要件・設計を詰める",
                    category: .cliSpecific,
                    keywords: ["interview", "question", "align", "質問", "要件", "인터뷰", "질문"],
                    quickBar: true, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/boost", "ブースト",
                    detail: "複雑な課題に深い推論とマルチエージェント連携を適用",
                    category: .cliSpecific,
                    keywords: ["deep", "reasoning", "orchestrator", "推論", "難題", "부스트"],
                    quickBar: true, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/browser", "ブラウザ操作",
                    detail: "Web 閲覧・UI 確認・スクショを専用サブエージェントで実行",
                    category: .cliSpecific,
                    keywords: ["web", "chrome", "ui", "test", "ウェブ", "브라우저"],
                    quickBar: false, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/schedule", "スケジュール",
                    detail: "指定時刻や定期間隔で同じ会話を自動実行",
                    category: .cliSpecific,
                    keywords: ["cron", "timer", "recurring", "定期", "タイマー", "스케줄", "예약"],
                    quickBar: false, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/learn", "学習・保存",
                    detail: "修正や知見を再利用可能なスキル・ルールとして抽出",
                    category: .cliSpecific,
                    keywords: ["skill", "rule", "memory", "スキル", "ルール", "학습"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                // Session & history
                cmd(
                    "/compact", "圧縮",
                    detail: "会話履歴を要約してコンテキスト容量を解放",
                    category: .session,
                    keywords: ["compress", "summary", "context", "要約", "압축", "요약"],
                    quickBar: true, locale: locale
                ),
                cmd(
                    "/resume", "再開",
                    detail: "過去のセッションを選択して再開",
                    category: .session,
                    keywords: ["continue", "history", "session", "履歴", "재개", "이어하기"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/rewind", "巻き戻し",
                    detail: "前のターンやチェックポイントまで会話・変更を戻す",
                    category: .session,
                    keywords: ["rollback", "undo", "checkpoint", "戻す", "되돌리기"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/clear", "クリア",
                    detail: "会話をリセットして新規コンテキストで開始",
                    category: .session,
                    keywords: ["new", "reset", "新規", "リセット", "초기화", "클리어"],
                    quickBar: true, confirms: true, locale: locale
                ),
                // Model, settings & tools
                cmd(
                    "/model", "モデル",
                    detail: "使用する AI モデルを切り替え",
                    category: .tools,
                    keywords: ["llm", "switch", "neon", "helium", "carbon", "모델"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/effort", "推論強度",
                    detail: "思考レベル（low〜max）を調整",
                    category: .tools,
                    keywords: ["thinking", "reasoning", "level", "思考", "추론"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/mode", "実行モード",
                    detail: "エージェントの実行・承認モードを変更",
                    category: .tools,
                    keywords: ["auto", "plan", "accept", "モード", "모드"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/usage", "使用量",
                    detail: "5 時間・週次のクォータと利用状況を表示",
                    category: .tools,
                    keywords: ["quota", "limit", "stats", "枠", "사용량", "한도"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/artifact", "アーティファクト",
                    detail: "生成された計画書・成果物を確認",
                    category: .tools,
                    keywords: ["review", "doc", "plan", "成果物", "아티팩트"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/mcp", "MCP",
                    detail: "MCP サーバーの接続状態とツールを管理",
                    category: .tools,
                    keywords: ["server", "tool", "integration", "サーバー"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/skills", "スキル",
                    detail: "読み込み済みのスキル一覧を表示",
                    category: .tools,
                    keywords: ["workflow", "plugin", "一覧", "스킬"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/permissions", "権限",
                    detail: "ツール実行の許可ルールを確認・変更",
                    category: .tools,
                    keywords: ["allow", "deny", "security", "許可", "권한"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/credits", "クレジット",
                    detail: "個人用 AI クレジット残量を確認",
                    category: .tools,
                    keywords: ["billing", "balance", "残高", "크레딧"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/help", "ヘルプ",
                    detail: "利用可能なコマンドとショートカットを表示",
                    category: .tools,
                    keywords: ["shortcut", "docs", "一覧", "도움말"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
            ]
        case "claude":
            return [
                // Quick-bar classics first (preserving order)
                cmd(
                    "/resume", "再開",
                    detail: "過去のセッションを選択して再開",
                    category: .session,
                    keywords: ["continue", "history", "session", "履歴", "재개"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/rewind", "巻き戻し",
                    detail: "前のチェックポイントまで会話・コードを戻す",
                    category: .session,
                    keywords: ["rollback", "undo", "checkpoint", "戻す", "되돌리기"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/clear", "クリア",
                    detail: "会話をリセットして新規コンテキストで開始",
                    category: .session,
                    keywords: ["new", "reset", "新規", "リセット", "초기화"],
                    quickBar: true, confirms: true, locale: locale
                ),
                cmd(
                    "/compact", "圧縮",
                    detail: "会話履歴を要約してコンテキストを節約",
                    category: .session,
                    keywords: ["compress", "summary", "要約", "압축"],
                    quickBar: true, locale: locale
                ),
                cmd(
                    "/context", "コンテキスト",
                    detail: "現在のコンテキスト使用量の内訳を表示",
                    category: .tools,
                    keywords: ["tokens", "window", "usage", "トークン", "컨텍스트"],
                    quickBar: true, locale: locale
                ),
                cmd(
                    "/model", "モデル",
                    detail: "使用する Claude モデルを切り替え",
                    category: .tools,
                    keywords: ["opus", "sonnet", "haiku", "llm", "모델"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/usage", "使用量",
                    detail: "レート制限と利用状況を表示",
                    category: .tools,
                    keywords: ["cost", "quota", "limit", "コスト", "사용량"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                // CLI-specific & workflow
                cmd(
                    "/plan", "計画",
                    detail: "変更前に実装計画を作成するプランモードへ移行",
                    category: .cliSpecific,
                    keywords: ["design", "planning", "設計", "계획"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/review", "レビュー",
                    detail: "現在のコード差分をレビューして問題点を抽出",
                    category: .cliSpecific,
                    keywords: ["code-review", "diff", "audit", "差分", "리뷰"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/effort", "推論強度",
                    detail: "思考・推論の深さ（low〜max）を設定",
                    category: .cliSpecific,
                    keywords: ["thinking", "reasoning", "level", "思考", "추론"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/fast", "高速モード",
                    detail: "高速応答モードのオン・オフを切り替え",
                    category: .cliSpecific,
                    keywords: ["speed", "toggle", "速度", "빠름"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/tasks", "タスク一覧",
                    detail: "バックグラウンド実行中・完了済みタスクを確認",
                    category: .cliSpecific,
                    keywords: ["background", "subagent", "jobs", "ジョブ", "태스크"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/branch", "会話分岐",
                    detail: "現在のコンテキストから別ブランチへ分岐",
                    category: .cliSpecific,
                    keywords: ["split", "experiment", "分岐", "분기"],
                    quickBar: false, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/fork", "フォーク",
                    detail: "現在のセッションを複製して別セッション化",
                    category: .cliSpecific,
                    keywords: ["clone", "duplicate", "複製", "포크"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/memory", "メモリ",
                    detail: "CLAUDE.md や自動メモリを確認・編集",
                    category: .cliSpecific,
                    keywords: ["claude.md", "rules", "instructions", "規約", "메모리"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                // Tools & diagnostics
                cmd(
                    "/permissions", "権限",
                    detail: "ツール実行の自動許可ルールを設定・確認",
                    category: .tools,
                    keywords: ["allow", "deny", "security", "許可", "권한"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/mcp", "MCP",
                    detail: "MCP サーバーと外部ツールを管理",
                    category: .tools,
                    keywords: ["server", "tool", "サーバー"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/skills", "スキル",
                    detail: "利用可能なカスタムスキル一覧を確認",
                    category: .tools,
                    keywords: ["workflow", "一覧", "스킬"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/cost", "コスト",
                    detail: "セッションのトークン消費量・費用を表示",
                    category: .tools,
                    keywords: ["usage", "price", "tokens", "費用", "비용"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/doctor", "診断",
                    detail: "インストール環境や設定の異常を診断",
                    category: .tools,
                    keywords: ["health", "check", "debug", "チェック", "진단"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/init", "初期化",
                    detail: "リポジトリ用の CLAUDE.md を生成",
                    category: .tools,
                    keywords: ["claude.md", "setup", "作成", "초기화"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/help", "ヘルプ",
                    detail: "コマンド一覧とヘルプを表示",
                    category: .tools,
                    keywords: ["docs", "shortcut", "一覧", "도움말"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
            ]
        case "codex":
            return [
                // CLI-specific & workflow
                cmd(
                    "/plan", "計画",
                    detail: "実装前に手順と設計を整理するプランモード",
                    category: .cliSpecific,
                    keywords: ["design", "planning", "設計", "계획"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/review", "レビュー",
                    detail: "変更内容のコードレビューを実行",
                    category: .cliSpecific,
                    keywords: ["audit", "check", "diff", "チェック", "리뷰"],
                    quickBar: true, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/diff", "差分",
                    detail: "未追跡ファイルを含む Git 差分を表示",
                    category: .cliSpecific,
                    keywords: ["git", "changes", "変更", "차이"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/fast", "高速モード",
                    detail: "処理速度重視の Fast モードを切り替え",
                    category: .cliSpecific,
                    keywords: ["speed", "toggle", "速度", "빠름"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/agent", "エージェント",
                    detail: "サブエージェントや並列動作を確認・切替",
                    category: .cliSpecific,
                    keywords: ["subagent", "switch", "並列", "에이전트"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/fork", "フォーク",
                    detail: "現在の会話を独立した別スレッドへ分岐",
                    category: .cliSpecific,
                    keywords: ["branch", "split", "分岐", "포크"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/mention", "ファイル指定",
                    detail: "参照させたいファイルやフォルダを会話に添付",
                    category: .cliSpecific,
                    keywords: ["file", "path", "attach", "参照", "파일"],
                    quickBar: false, cliSpecific: true, takesArgument: true, locale: locale
                ),
                cmd(
                    "/personality", "応答スタイル",
                    detail: "Codex の口調・応答スタイルを選択",
                    category: .cliSpecific,
                    keywords: ["tone", "style", "口調", "스타일"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                // Session & history
                cmd(
                    "/resume", "再開",
                    detail: "過去のセッションを選択して再開",
                    category: .session,
                    keywords: ["continue", "history", "履歴", "재개"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/new", "新規チャット",
                    detail: "現在の会話を閉じて新しいチャットを開始",
                    category: .session,
                    keywords: ["clear", "reset", "新規", "초기화", "새채팅"],
                    quickBar: true, confirms: true, locale: locale
                ),
                cmd(
                    "/compact", "圧縮",
                    detail: "会話履歴を要約してコンテキストを圧縮",
                    category: .session,
                    keywords: ["compress", "summary", "要約", "압축"],
                    quickBar: true, locale: locale
                ),
                // Tools & configuration
                cmd(
                    "/model", "モデル",
                    detail: "モデルと推論強度（reasoning effort）を変更",
                    category: .tools,
                    keywords: ["effort", "llm", "switch", "推論", "모델"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/permissions", "権限",
                    detail: "書き込み権限と承認ポリシーを切り替え",
                    category: .tools,
                    keywords: ["sandbox", "approval", "policy", "承認", "권한"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/status", "状態",
                    detail: "モデル・コンテキスト残量・レート制限を表示",
                    category: .tools,
                    keywords: ["quota", "usage", "info", "使用量", "상태"],
                    quickBar: true, locale: locale
                ),
                cmd(
                    "/mcp", "MCP",
                    detail: "MCP サーバー接続状態とツールを確認",
                    category: .tools,
                    keywords: ["server", "tool", "サーバー"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/skills", "スキル",
                    detail: "利用可能なスキル一覧を表示",
                    category: .tools,
                    keywords: ["workflow", "一覧", "스킬"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/init", "初期化",
                    detail: "プロジェクトに AGENTS.md の雛形を作成",
                    category: .tools,
                    keywords: ["agents.md", "setup", "作成", "초기화"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/debug-config", "設定診断",
                    detail: "適用中の config.toml レイヤーと環境を表示",
                    category: .tools,
                    keywords: ["config", "toml", "check", "診断", "설정"],
                    quickBar: false, locale: locale
                ),
            ]
        case "opencode":
            return [
                // CLI-specific & workflow
                cmd(
                    "/undo", "元に戻す",
                    detail: "直前の応答と関連するファイル変更を取り消す",
                    category: .cliSpecific,
                    keywords: ["revert", "rollback", "取消", "되돌리기"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/redo", "やり直し",
                    detail: "取り消した応答とファイル変更を復元",
                    category: .cliSpecific,
                    keywords: ["restore", "復元", "다시하기"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/timeline", "タイムライン",
                    detail: "会話内のステップやプロンプト履歴へジャンプ",
                    category: .cliSpecific,
                    keywords: ["history", "jump", "履歴", "타임라인"],
                    quickBar: true, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/agent", "エージェント",
                    detail: "Build / Plan / Ask などのエージェントを切替",
                    category: .cliSpecific,
                    keywords: ["mode", "build", "plan", "切替", "에이전트"],
                    quickBar: true, cliSpecific: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/review", "レビュー",
                    detail: "未コミット変更のコードレビューを実行",
                    category: .cliSpecific,
                    keywords: ["diff", "check", "audit", "差分", "리뷰"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/share", "共有リンク",
                    detail: "現在の会話の共有 URL を生成",
                    category: .cliSpecific,
                    keywords: ["url", "link", "publish", "共有", "공유"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/export", "書き出し",
                    detail: "会話を Markdown 形式でエクスポート",
                    category: .cliSpecific,
                    keywords: ["markdown", "save", "保存", "내보내기"],
                    quickBar: false, cliSpecific: true, locale: locale
                ),
                // Session & history
                cmd(
                    "/sessions", "再開",
                    detail: "保存済みセッションを検索して切り替え",
                    category: .session,
                    keywords: ["resume", "continue", "list", "履歴", "세션", "재개"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/new", "新しいセッション",
                    detail: "コンテキストをクリアして新しいセッションを開始",
                    category: .session,
                    keywords: ["clear", "reset", "新規", "초기화", "새세션"],
                    quickBar: true, confirms: true, locale: locale
                ),
                cmd(
                    "/compact", "圧縮",
                    detail: "セッション履歴を要約してトークンを節約",
                    category: .session,
                    keywords: ["summarize", "compress", "要約", "압축"],
                    quickBar: true, locale: locale
                ),
                // Tools & configuration
                cmd(
                    "/models", "モデル",
                    detail: "プロバイダと AI モデルを選択して切り替え",
                    category: .tools,
                    keywords: ["model", "llm", "provider", "모델"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/status", "状態",
                    detail: "接続状態やトークン使用量を表示",
                    category: .tools,
                    keywords: ["info", "usage", "使用量", "상태"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/mcp", "MCP",
                    detail: "MCP サーバーと連携ツールを管理",
                    category: .tools,
                    keywords: ["server", "tool", "サーバー"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/init", "初期化",
                    detail: "リポジトリを解析して AGENTS.md を作成・更新",
                    category: .tools,
                    keywords: ["agents.md", "setup", "作成", "초기화"],
                    quickBar: false, locale: locale
                ),
                cmd(
                    "/help", "ヘルプ",
                    detail: "キー割り当てとコマンド一覧を表示",
                    category: .tools,
                    keywords: ["docs", "keybind", "一覧", "도움말"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
            ]
        case "grok":
            return [
                // CLI-specific & workflow
                cmd(
                    "/plan", "計画",
                    detail: "実装前に Markdown 計画を確認・承認するモード",
                    category: .cliSpecific,
                    keywords: ["design", "planning", "設計", "계획"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/review", "レビュー",
                    detail: "変更内容やコードのレビューを実行",
                    category: .cliSpecific,
                    keywords: ["diff", "audit", "check", "チェック", "리뷰"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/diff", "差分",
                    detail: "未コミットの変更差分を表示",
                    category: .cliSpecific,
                    keywords: ["git", "changes", "変更", "차이"],
                    quickBar: true, cliSpecific: true, locale: locale
                ),
                cmd(
                    "/effort", "推論強度",
                    detail: "モデルの推論レベルを調整",
                    category: .cliSpecific,
                    keywords: ["reasoning", "thinking", "思考", "추론"],
                    quickBar: false, cliSpecific: true, opensPicker: true, locale: locale
                ),
                // Session & history
                cmd(
                    "/resume", "再開",
                    detail: "保存済みの過去セッションを選択して再開",
                    category: .session,
                    keywords: ["continue", "history", "履歴", "재개"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/clear", "クリア",
                    detail: "現在の会話をクリアして新しいセッションを開始",
                    category: .session,
                    keywords: ["new", "reset", "新規", "초기화", "클리어"],
                    quickBar: true, confirms: true, locale: locale
                ),
                cmd(
                    "/compact", "圧縮",
                    detail: "会話履歴を圧縮してコンテキスト容量を解放",
                    category: .session,
                    keywords: ["compress", "summary", "要約", "압축"],
                    quickBar: true, locale: locale
                ),
                // Tools & configuration
                cmd(
                    "/model", "モデル",
                    detail: "使用する Grok モデルを選択して切り替え",
                    category: .tools,
                    keywords: ["llm", "switch", "모델"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/permissions", "権限",
                    detail: "自動承認・確認ポリシーを確認・変更",
                    category: .tools,
                    keywords: ["allow", "auto", "policy", "承認", "권한"],
                    quickBar: true, opensPicker: true, locale: locale
                ),
                cmd(
                    "/status", "状態",
                    detail: "認証・モデル・ターン数・使用量を表示",
                    category: .tools,
                    keywords: ["info", "usage", "使用量", "상태"],
                    quickBar: true, locale: locale
                ),
                cmd(
                    "/mcp", "MCP",
                    detail: "MCP サーバーの接続状態とツールを管理",
                    category: .tools,
                    keywords: ["server", "tool", "サーバー"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/skills", "スキル",
                    detail: "利用可能なスキル一覧を確認",
                    category: .tools,
                    keywords: ["workflow", "一覧", "스킬"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
                cmd(
                    "/help", "ヘルプ",
                    detail: "コマンドとショートカットの一覧を表示",
                    category: .tools,
                    keywords: ["docs", "shortcut", "一覧", "도움말"],
                    quickBar: false, opensPicker: true, locale: locale
                ),
            ]
        default:
            return []
        }
    }

    /// The subset displayed in the horizontal quick bar above the composer.
    public static func quickCommands(for agent: String, locale: Locale = .current) -> [SlashCommand] {
        commands(for: agent, locale: locale).filter(\.quickBar)
    }

    /// Case-insensitive multi-token search across command name (with or without
    /// leading `/`), localized label, description, and multilingual keywords.
    public static func search(_ query: String, for agent: String, locale: Locale = .current) -> [SlashCommand] {
        let all = commands(for: agent, locale: locale)
        let tokens = query
            .lowercased()
            .split(whereSeparator: { $0.isWhitespace })
            .map(String.init)
        guard !tokens.isEmpty else { return all }
        return all.filter { cmd in
            let bareCommand = cmd.command.hasPrefix("/")
                ? String(cmd.command.dropFirst())
                : cmd.command
            let haystack = (
                [cmd.command, bareCommand, cmd.label, cmd.detail, cmd.category.title(locale: locale)]
                + cmd.keywords
            )
            .joined(separator: " ")
            .lowercased()
            return tokens.allSatisfy { haystack.contains($0) }
        }
    }

    /// Groups commands into non-empty sections in `SlashCommandCategory.allCases` order.
    public static func grouped(_ commands: [SlashCommand]) -> [(category: SlashCommandCategory, commands: [SlashCommand])] {
        SlashCommandCategory.allCases.compactMap { category in
            let matching = commands.filter { $0.category == category }
            return matching.isEmpty ? nil : (category, matching)
        }
    }

    /// Builds composer text for inserting `command` without losing an existing draft.
    public static func composeText(for command: SlashCommand, existing: String) -> String {
        let prefix = "\(command.command) "
        let trimmed = existing.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return prefix
        }
        if trimmed == command.command || trimmed.hasPrefix(prefix) {
            return existing
        }
        return prefix + trimmed
    }
}
