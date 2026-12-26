# Operon

**Mac で動かす AI コーディングエージェントを 1 つのウィンドウにまとめ、どれがあなたを待っているかをいつでも示します。**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-black.svg)](#要件)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)

[English](README.md) · [한국어](README.ko.md) · 日本語 · マニュアル: [EN](docs/MANUAL.md) · [KO](docs/MANUAL.ko.md) · [JA](docs/MANUAL.ja.md)

---

Operon は、Claude Code、Codex CLI、Antigravity CLI、OpenCode、Grok Build と任意のカスタム
エージェントを、すべてのプロジェクトにわたって実行・監視する Rust 製のネイティブ macOS アプリです。
エージェントは 1 つずつ専用の `tmux` セッションで動くので、アプリを終了しても作業は続き、
どのターミナルからでも attach できます。

Operon にはテレメトリもアカウントもクラウドサービスもありません。画面は日本語・英語・韓国語に
対応しています。

![Operon のホーム: 全プロジェクトのセッションを要対応・実行中・アイドルで一覧](docs/images/01-home.png)

## Operon の強み

- **待っているエージェントがすぐわかる。** 作業中のエージェントと、質問で止まっているエージェントを
  見分けます。待っている数はツールバーと Dock アイコンに表示し、`⌘J` で最も長く待っているものを開きます。
- **作業が途切れない。** Operon を終了してもエージェントは動き続けます。クラッシュや Mac の再起動の
  あとは、開いていたタブが保存済みの会話ごと戻ります。
- **並列でも衝突しない。** 1 つの依頼を、Claude Code・Codex・Antigravity・OpenCode・Grok Build のうち
  2 つ以上に同時に渡せます。それぞれが専用の git worktree とブランチで作業するので、結果を比べて選んだものを
  マージできます。
- **コミットの前に確かめられる。** 差分をハンク単位でステージ・破棄し、行に書いたメモを 1 通にまとめて
  エージェントへ送り返せます。コミット、push、PR の作成まで同じ画面で行えます。force push はありません。
- **会話を別の CLI へ引き継げる。** Claude Code の会話を Codex など、ほかの組み込みエージェントで
  続けられます。引き継ぐ内容の作成にモデルは使いません。
- **iPhone から操作できる。** 自分で用意したリレーを通るエンドツーエンド暗号化の接続で、プロンプトに答え、
  ライブのターミナルに入力できます。既定ではオフです。
- **プランの残量がわかる。** アカウントごとの残量をツールバーに表示します。手元のファイルから
  読み取るので、通信は発生しません。

## スクリーンショット

画面に写っているプロジェクト・セッション・エージェントの出力・使用量はデモです。

| | |
| --- | --- |
| ![許可プロンプトで待っている Claude Code セッション。セッションの列とサイドパネル付き](docs/images/02-needs-you.png) | ![同じプロジェクトの 2 つのエージェントを分割したタブグループで並べた画面](docs/images/07-split.png) |
| **要対応** — 許可待ちのプロンプトを検出し、そのセッションを要対応に数えます。 | **並べて見る** — タブを端へドラッグすると、最大 4 つのペインを同時に見られます。 |
| ![単語単位の強調と、ハンクごとのステージ・破棄がある作業ツリーの差分](docs/images/04-diff.png) | ![新しいセッションのシート: エージェント、並走、アカウント、モデル、依頼、作業場所](docs/images/06-new-session.png) |
| **差分レビュー** — ハンクを 1 つずつステージ・破棄できます。 | **新しいセッション**（`⌘N`）— エージェント・アカウント・モデルを選び、依頼にはテンプレート・GitHub Issue・`@` コンテキストを使えます。 |
| ![専用の git worktree で動く Claude Code セッション。ライブのターミナルとファイルツリー](docs/images/03-session-claude.png) | ![すべての操作とそのキーが並ぶ検索・操作パレット](docs/images/05-palette.png) |
| **ライブセッション** — 本物の tmux ターミナルの横に、ファイル・会話・変更。 | **検索・操作**（`⌘K`）— 操作・セッション・プロジェクト・ファイル・シンボルを検索。 |

## 要件

| 要件 | 補足 |
| --- | --- |
| macOS 12 以降 | Apple Silicon または Intel |
| Rust ツールチェーン | ソースからビルドする場合だけ必要: [rustup](https://rustup.rs/) でインストール |
| tmux | セッションの起動に必須: `brew install tmux` |
| エージェント CLI 1 つ以上 | `PATH` にある `claude`・`codex`・`agy`・`opencode`・`grok`、または任意のコマンド |
| gh（任意） | PR と Issue の機能に使用 |

## はじめかた

[Releases](https://github.com/buddypia/operon/releases) から `Operon-<version>-macos-universal.zip` を
ダウンロードして展開し、`Operon.app` を `/Applications` に移します。まだ Apple の公証を受けて
いないため、初回の起動は macOS に止められます。**システム設定 → プライバシーとセキュリティ** を
開き、**このまま開く** を押してください。

ソースから起動することもできます。

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

初回の画面には tmux とエージェント CLI の準備状況が表示され、足りないものがあれば設定手順を
開けます。`⌘O` でプロジェクトのフォルダを追加し、`⌘N` でセッションを始めてください。
セッションの記録を使えるのは同時に 1 つの Operon だけなので、ソースから起動する前に
インストール済みの Operon を終了してください。逆の場合も同じです。

`dist/Operon.app` を作るときは `bash scripts/package-macos.sh` を実行します
（[詳細](#ビルドとリリースチャネル)）。

## 対応エージェント

| エージェント | コマンド | 状態の取得元 | Handoff 元 | Handoff 先 | 残量表示 | アカウント |
| --- | --- | --- | :---: | :---: | :---: | --- |
| Claude Code | `claude` | フック | ✓ | ✓ | ✓ | プラン・API |
| Codex CLI | `codex` | フック | ✓ | ✓ | ✓ | プラン・API |
| Antigravity CLI | `agy` | フック | ✓ | ✓ | ✓ | API |
| Grok Build | `grok` | フック | — | ✓ | — | プラン・API |
| OpenCode | `opencode` | 画面 | — | ✓ | — | プラン・API |
| カスタム | 任意のコマンド | 画面 | — | — | — | — |

フックは、設定でオンにしたときに Operon が各 CLI の設定ファイルへ追加する小さな項目です。作業中・
待機中・完了を CLI が直接知らせます。オフにすると、追加した項目だけを取り除きます。フックがないときは
ターミナルの画面から状態を判定します。

## 機能

ここでは要点だけを紹介します。日々の使い方は[ユーザーマニュアル](docs/MANUAL.ja.md)にあります。

### セッションと監視

- **1 つの列にすべてを並べる。** プロジェクト、プロジェクトのグループ、実行中のセッションを
  ドラッグ＆ドロップで整理できます。要対応のセッションは、待ち時間の長い順にプロジェクトより上へ
  固定され、その場で 1 行の返信を送れます。
- **絞り込み。** セッションの列の見出しにある **要対応**・**実行中**・**アイドル** の 3 つのトグルに
  件数が表示されます。その下の切り替えで CLI ごとにも絞り込めます。
- **ネイティブのターミナル。** マウスでの選択、`⌘C`、`⌘F` でのスクロールバック検索に対応します。
  リンクはブラウザで、ファイルのパスは該当行をエディタで開けます。
- **起動の設定を選べる。** モデル、権限モード、推論の強さ、スイッチを、その CLI 自身の一覧から
  選びます。権限の確認を省くオプションは、同意しないと起動できません。
- **順番待ちと一斉送信。** 別のセッションが終わってから開始する予約と、チェックを付けたアイドル中の
  エージェントへの 1 行の送信ができます。
- **自動復元。** タブを開いているセッションがクラッシュすると、自動で再開します。クラッシュが続くときは
  15・30・60・120・240 秒の間隔で再試行し、それでも戻らなければ停止して知らせます。
- **稼働メーター。** Claude Code と Codex のセッションについて、コンテキストの使用率、プロンプト
  キャッシュの命中率、API 換算の推定コストを表示します。ホームでは直近 7 日間を比べられます。
- **CLI ごとに複数のアカウント。** 仕事用と個人用のログインを分け、プロジェクトやグループに
  割り当てられます。API キーは macOS のキーチェーンか環境変数から読みます。
- **キーの変更。** ショートカットは `keybindings.json` で変えられます。`⌘K` には、すべての操作が
  現在のキーと一緒に並びます。

### Git・レビュー・worktree

- **読みやすい差分。** 変わった単語を強調し、左右 2 列か 1 列で表示します。比べるリビジョンの選択と、
  行ごとのコミットの表示（注釈）もできます。
- **エージェントへのメモ。** 差分の行にメモを書き、プロジェクトのメモすべてをファイル名と行番号付きで
  実行中のエージェントへ一度に送れます。相手がターンの途中なら送りません。
- **選んだファイルだけをコミット。** メッセージは自分で書くか、手元の CLI に下書きさせます。リモートが
  先に進んでいるときは push を止めます。
- **worktree の作成からマージまで。** メインラインから作成し、`.operon/setup.sh` で準備し、
  `.operon/run.sh` で実行し、`git merge --no-ff` でマージします。競合したらマージを取り消します。
- **チェックポイント。** 状態フックがオンなら、worktree のセッションで依頼を送るたびにファイルの
  スナップショットを残します。直近 5 件のどれにでも戻せます。
- **`gh` による GitHub 連携。** PR を作成し、レビューと CI の状態を確認し、Issue からセッションを
  始められます。
- **フォルダごとの開発サーバー。** セッションのフォルダが使っているポートと、そのサーバーを起動した
  セッションを表示します。サーバーの停止もここからできます。
- **内蔵エディタ。** シンタックスハイライトと Markdown の表示に対応します。開いたあとにエージェントが
  書き換えたファイルには、上書き保存できません。

### CLI をまたぐ Handoff

- Claude Code・Codex・Antigravity の会話を、組み込みのどのエージェントにも引き継げます。同じ CLI に
  複製することもできます。元の会話は変わりません。
- 引き継ぐのは最初の依頼、最近のやり取り、直近 3 件のツール結果です。ツール結果はエラーの行を残して
  1 件 1,000 文字以内に縮めます。決まった規則で作るので、モデルの呼び出しもトークンの消費もありません。
- 過去の会話を元の CLI で再開でき、手元にある Claude と Codex の履歴を全文検索できます。

### プロジェクトのナレッジ（オプトイン）

- プロジェクトの会話から、決定、原因と修正、手順、注意点を短いノートにまとめます。ノートには元の会話への
  リンクと、検証済みか未確認かの区別が付きます。
- 意味による検索は [EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2) を使い、Mac の
  GPU で動きます（ダウンロードは 310 MB を 1 回）。要約には普段使っている CLI を 1 日 30 回まで
  呼び出します。
- 新しい Claude Code と Codex のセッションには、最大 10 件のノートのタイトルを渡します。エージェントは
  `Operon knowledge search "query" --json` で残りを検索できます。

### iPhone とモバイルからのリモート接続（オプトイン）

- **クライアントは 2 種類。** Xcode でビルドするネイティブの [iPhone アプリ](ios/README.md)（iOS 17
  以降）と、自分のリレーが配信するモバイル Web アプリがあります。
- **できること。** グループ・プロジェクト・セッションを Mac と同じ順で見て、プロンプトに答え、スラッシュ
  コマンドを 1 タップで送り、カラー表示のターミナルに入力できます。フル操作の権限があれば、セッションの
  開始とアーカイブもできます。
- **iPhone・iPad アプリでは**、Mac で選んだアイコンと色を目印にプロジェクトやグループを探せます。
  状態と CLI で絞り込み、タブをタップしてセッションを切り替えます。幅の広い iPad では一覧を会話の横に表示できます。
- **通信の保護。** Mac はポート 443 への外向きの接続だけを使います。内容は P-256 と AES-256-GCM で
  エンドツーエンドに暗号化し、ペアリングには 300 秒で期限が切れる 1 回限りの QR コードを使います。
  既知の形式に一致する API キーやトークンは、Mac から送る前に伏せます
  （[プロトコル](docs/REMOTE_PROTOCOL.md)）。
- **権限の管理。** 読み取り専用、対話と承認、フル操作の 3 段階から選べます。端末ごとの無効化と、
  全接続の緊急停止もできます。
- **自分のリレー。** `cd relay && npm install && npx cf login && npm run deploy` で Cloudflare Workers に
  デプロイします（[リレーのガイド](relay/README.md)）。

### エージェントがエージェントに指示する

Operon のセッションで動くエージェントは、同じプロジェクトのほかのセッションを一覧し、画面を読み、
依頼を送り、完了を待てます。

```sh
"$OPERON_EXECUTABLE" agents list
"$OPERON_EXECUTABLE" agents send <ID> "テストを実行して、失敗を報告して"
"$OPERON_EXECUTABLE" agents wait <ID>
```

送れる相手は、ターンを終えたか、まだ最初の依頼を受けていないエージェントだけです。この制限は誤操作を
防ぐもので、セキュリティの境界ではありません。`agents send` を許可されたエージェントは、ほかの
エージェントにその権限で作業させられます
（[マニュアル](docs/MANUAL.ja.md#エージェントがエージェントに指示する)）。

### 安全装置と上限

- セッションの記録を使える Operon のプロセスは同時に 1 つだけです。更新は不可分に行い、新しい
  バージョンが書いた記録には手を加えません。
- タブを閉じてもエージェントは動き続けます。セッションやプロジェクトを一覧から外しても、あなたのファイルは
  削除しません。
- 大きな入力には上限があり、達したときは画面に表示します。フォルダ選択が読むのは 1 フォルダにつき最大
  5,000 項目です。128 KiB を超えるファイルは 8 MiB まで読み取り専用で開き、長い差分には省略したことを
  示します。
- テーマはハイコントラストを含む 3 種類です。文字のコントラストが WCAG 2.1 AA を満たすことを自動テストで
  確かめています（[`DESIGN.md`](DESIGN.md)）。

## ビルドとリリースチャネル

```sh
bash scripts/package-macos.sh
```

お使いの Mac のアーキテクチャ向けに `dist/Operon.app` をビルドし、検証してから一度に入れ替えます。
直前の正常なビルドは、戻せるように残します。`--universal` を付けると、Apple Silicon と Intel の両方で
動くアプリになります。ダウンロード版は、変更を取り込むたびに CI がこの方法で作っています
（[リリースの手順](CONTRIBUTING.ja.md#メンテナー向け)）。バンドルは ad-hoc 署名です。ほかの Mac で警告なしに
開けるようにするには、Apple の Developer ID 証明書と公証が必要です。

### canary と stable の切り替え

普段使うビルドを `/Applications/Operon Stable.app` に置いたまま、新しい変更を `dist/Operon.app` で
試せます。

```sh
bash scripts/operon-channel.sh status            # HEAD・実行中のプロセス・両方のビルドを表示
bash scripts/operon-channel.sh canary --build    # dist/Operon.app を作って切り替える
bash scripts/operon-channel.sh stable            # stable に戻す
bash scripts/operon-channel.sh stable --promote  # 検証した canary を新しい stable にする
bash scripts/operon-channel.sh stable --rollback # 1 つ前の stable に戻す
```

セッションは `tmux` で動いているので、切り替え中も止まりません。

### 開発ビルドを stable と並べて使う

canary と stable はバンドル ID・データフォルダ・`tmux` サーバーが共通なので、同時に動かせるのは
どちらか 1 つです。開発ビルドは別のアプリなので、どちらとも並べて起動できます。

| | Stable | 開発 |
| --- | --- | --- |
| バンドル | `Operon.app`（`local.operon`） | `Operon Dev.app`（`local.operon.dev`） |
| データ | `~/Library/Application Support/com.local.operon/` | `~/Library/Application Support/com.local.operon-dev/` |
| `tmux` サーバー | 既定のサーバー | `tmux -L operon-dev` |

```sh
bash scripts/operon-channel.sh dev --build   # dist/Operon Dev.app を作って開く
bash scripts/package-macos.sh --dev          # 開発用バンドルのビルドだけを行う
OPERON_CHANNEL=dev cargo run                 # バンドルせずに開発用データで起動
```

開発ビルドは、専用のプロジェクト・セッション・設定・ペアリングを持つ空の状態から始まります。フックを
オンにした stable がインストールされている間は、共有のフック設定を変更しません。開発ビルドのセッションの
状態は、その場合も開発ビルドに届きます。

## プライバシー

- **Operon 本体**はテレメトリを送らず、アカウントも必要としません。データは
  `~/Library/Application Support/com.local.operon/` に保存します。
- **エージェントは別のツール**で、プロジェクトの内容を提供元に送ることがあります。起動する前に、各
  エージェントの権限とサンドボックスのモードを確認してください。
- **Handoff のアーカイブ**には元の会話がそのまま入るので、機密性の高いプロンプト、ツールの出力、コードを
  含むことがあります。読めるのはあなたの macOS アカウントだけで、最後に使ってから 7 日で削除します。
- **プロジェクトのナレッジ**は Operon のデータフォルダに保存し、リポジトリには書き込みません。モデルは
  huggingface.co から 1 回だけダウンロードします。要約の対象に選んだやり取りは、要約する CLI の提供元に
  送られます。
- **リモート接続**の接続先は、設定したリレーの URL だけです。リレーに届くのは暗号文と、転送先を決めるための
  ハッシュで、内容は読めません。

## ドキュメント

| ドキュメント | 内容 |
| --- | --- |
| [ユーザーマニュアル](docs/MANUAL.ja.md) | 日々の使い方、ショートカット、設定、データの保存場所、トラブルシューティング |
| [iPhone アプリ](ios/README.md) | 機能と、Xcode でのインストール方法 |
| [リレー](relay/README.md) | 自分のリレーのデプロイと運用 |
| [リモートプロトコル](docs/REMOTE_PROTOCOL.md) | 暗号化とメッセージの形式 |
| [変更履歴](CHANGELOG.md) | リリースごとの変更 |

## コントリビュート

Issue、Pull Request、翻訳を歓迎します。[CONTRIBUTING.ja.md](CONTRIBUTING.ja.md) と
[行動規範](CODE_OF_CONDUCT.md)をご覧ください。脆弱性は [SECURITY.md](SECURITY.md) の手順で非公開で
報告してください。ドキュメントを変えるときは [README.md](README.md)・[README.ko.md](README.ko.md)・
[README.ja.md](README.ja.md) の内容をそろえてください。

## ライセンス

[MIT License](LICENSE) で公開しています。

同梱しているサードパーティの素材には、それぞれのライセンスが適用されます
（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。`assets/agent-icons/` のエージェントのアイコンは
各権利者の商標で、MIT License の**対象外**です。[Phosphor Icons](https://phosphoricons.com) には
[MIT License](assets/fonts/LICENSE-PHOSPHOR.txt)、
[Sarasa Gothic](https://github.com/be5invis/Sarasa-Gothic) には
[SIL Open Font License 1.1](assets/fonts/LICENSE-SARASA.txt) が適用されます。
