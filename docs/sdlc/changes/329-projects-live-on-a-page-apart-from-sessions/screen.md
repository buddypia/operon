# Screen: a project's detail beside the session column

The window at 1280px. The toolbar loses its プロジェクト tab; the session
page's centre shows either the terminals (as today), 「履歴」 (as today), or a
project's detail (new, moved from the projects page).

## 1. Toolbar — before and after

```
Before:
│ ◆ Operon   [⌂ ホーム] [▣ プロジェクト] [◉ セッション]      [検索・操作] [新しいセッション ⌘N] ⚙ │
After:
│ ◆ Operon   [⌂ ホーム] [◉ セッション]                       [検索・操作] [新しいセッション ⌘N] ⚙ │
```

セッション is the current tab on the terminals and on a project's detail.

## 2. A project's detail (a name clicked in the column, ⌘2, the palette)

```
┌─ column 260px ──────────────┬─ centre ──────────────────────────────────────────────┐
│ プロジェクト        履歴 [+] │ ターミナルに戻る                                       │ ← quiet button
│ [要対応 2][実行中 1][アイドル]│                                                       │
│ [Codex][Claude][Agy][その他] │ operon                                  [削除…] [↗]   │ ← header as today
│ ▾ operon       ⚠2 ▶1   [+]  │ ~/dev/buddypia/operon                                  │
│ ──────────────────────────── │ 概要  変更 3  worktree 2  PR 1  ファイル  エージェント設定  ナレッジ │
│   ◉ ログイン画面を直す       │ ───────────────────────────────────────────────────── │
│   ◉ テストを足す             │ (the chosen tab's content, as today; scrolls here)    │
│ ▸ astra-event        ●3 [+] │                                                       │
└──────────────────────────────┴───────────────────────────────────────────────────────┘
```

- The name of the project shown is in the strong ink in the column, as the
  chosen project is today.
- No inspector docks on the right while the detail shows, as under 「履歴」.
- 「ターミナルに戻る」, a session row, or the toolbar's セッション: the
  terminals come back, on this project's tabs.
- The ファイル tab takes the centre edge to edge (tree beside text), as it took
  the window before.
- The breadcrumb 「← プロジェクト / operon」 is gone.

## 3. The column's menus

```
│ プロジェクト        履歴 [+] │
│                ┌────────────────────────┐
│                │ 新しいセッション…       │
│                │ プロジェクトを追加…     │
│                │ ワークスペースをスキャン… │  ← new item, also on empty-space right-click
│                └────────────────────────┘

│ ▸ astra-event        ●3 [+] │   (right-click on the name)
│  ┌────────────────────┐
│  │ セッションを開始     │
│  │ プロジェクトを追加…  │
│  │ プロジェクトを削除   │  ← new item: opens the detail with the confirmation below
│  └────────────────────┘
```

Removal confirmation, in the detail, unchanged:

```
│ ┃ このプロジェクトを Operon から削除しますか？                        │ ← danger edge
│ ┃ 記録だけを削除します。ファイル・ブランチ・worktree は残ります。      │
│ ┃ [Operon から削除] [キャンセル]                                      │
```

After removal: the terminals (`セッション`), notice in the corner
「プロジェクトの記録を削除しました。ファイルは残っています。」. Refused while
sessions run: the notice 「実行中のセッションを停止または完了してください。」 and
the detail stays.

## 4. No project yet (first launch)

```
┌─ column ─────────────────────┬─ centre ───────────────────────────────────────┐
│ プロジェクト        履歴 [+] │                    ◆                           │
│ プロジェクトがありません     │      まずはプロジェクトを開いてください         │
│ [ プロジェクトを追加… ]      │  フォルダを選ぶと、その中で AI を起動できます。 │
│                              │       [ プロジェクトフォルダを選択… ]           │
│                              │       [ ワークスペースをスキャン… ]             │
│                              │  Finder からフォルダをここにドラッグ… · ⌘O      │
│                              │  ┌ 最初のセッションを始める前に ────────────┐  │
│                              │  │ ✓ tmux  セッション実行に必須             │  │
│                              │  │ ✗ コーディングエージェント …             │  │
│                              │  └──────────────────────────────────────────┘  │
└──────────────────────────────┴────────────────────────────────────────────────┘
```

The 「パスを手入力」 disclosure under it is gone.

## Gone

The projects page's card list (name, path, Finder, ×, right-click) and its
header 「プロジェクト — 開くか、フォルダをこのウィンドウにドロップしてください。」
with 「フォルダを選択…」 and 「ワークスペースをスキャン…」: adding is the column's
+ and ⌘O, scanning the column's +, Finder the detail's ↗, removal the heading's
right-click and the detail's 「削除…」.

## Unchanged

The terminals, 「履歴」, the column's rows, filters, drag and drop, folding, the
seven tabs' contents, the home page.
