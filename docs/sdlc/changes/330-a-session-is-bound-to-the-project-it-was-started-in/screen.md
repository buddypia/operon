# Screen: the 未分類 group and moving a session between projects

The session column at its default width, 280 px.

## Before

```
┌─ セッション一覧 ─────────── ＋  履歴 ┐
│ [要対応 1] [実行中 2] [アイドル 3]   │
│ (Codex)(Claude)(Antigravity)(その他) │
│                                      │
│ ▸ operon          ●1 ●2      5件  ＋ │
│     ⠿ ◆ 330 spec を書く        3分   │
│     ⠿ ▣ ターミナル 2           12分  │
│ ▸ astra-event               2件  ＋ │
└──────────────────────────────────────┘
   a row drags only among operon's rows
```

## After — the group, empty

```
┌─ セッション一覧 ─────────── ＋  履歴 ┐
│ [要対応 1] [実行中 2] [アイドル 3]   │
│ (Codex)(Claude)(Antigravity)(その他) │
│                                      │
│ ▸ 未分類                    0件  ＋ │  ← always first; not draggable
│ ▸ operon          ●1 ●2      5件  ＋ │
│ ▸ astra-event               2件  ＋ │
└──────────────────────────────────────┘
 hover on 未分類: プロジェクトに属さないセッション · ホームフォルダで動きます
```

## After — the ＋ of 未分類

```
│ ▾ 未分類                    0件 [＋]│
│   ┌──────────────────────┐          │
│   │ ▣ ターミナル          │          │
│   │ ✳ Claude Code         │          │
│   │ ◎ Codex               │          │
│   │ ✦ Antigravity  未準備（設定で確認）│  ← disabled when not installed
│   └──────────────────────┘          │
```

A choice opens the session at `~` in a pane at once; the row appears under
未分類, which unfolds.

## After — dragging a row onto another project

```
│ ▾ 未分類                    1件  ＋ │
│     ⠿ ▣ ターミナル 1   ← dragged     │
│ ╭────────────────────────────────╮ │
│ │ ▸ operon        ●1 ●2   5件  ＋ │ │  ← 2 px accent outline
│ ╰────────────────────────────────╯ │
│ ▸ astra-event               2件  ＋ │
        pointer hint: operon に移動
```

Released: the row is listed under operon (which unfolds), its tab opens in
operon's workspace, and the notice reads 「ターミナル 1 を operon に移しました。」.
Dropped among its own group's rows, the existing insertion line reorders.

## After — the row menu

```
│     ⠿ ✳ 330 spec を書く   ··· │
│        ┌────────────────────┐  │
│        │ 名前を変更          │  │
│        │ worktree            │  │
│        │ 未読にする          │  │
│        │ プロジェクトへ移動 ▸ ├──┬──────────────┐
│        │ 停止                │  │ 未分類       │
│        │ セッションを削除    │  │ astra-event  │
│        └────────────────────┘  └──────────────┘
```

## States

- A worktree session: no outline appears on other blocks; 「プロジェクトへ移動」
  still lists projects, and a choice gives 「worktree で動いているセッションは移せません。」.
- Home folder not found: the ＋ menu's entries are disabled, hover
  「ホームフォルダが見つかりません」.
- A long project name in the outline truncates as headings already do.
