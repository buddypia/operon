[English](CONTRIBUTING.md) | 日本語 | [한국어](CONTRIBUTING.ko.md)

# Operon へのコントリビュート

コントリビュートをご検討いただきありがとうございます。Issue、Pull Request、
翻訳のいずれも歓迎します。English / 한국어 / 日本語のどれで書いていただいても
構いません。

## 開発環境

- macOS（Apple Silicon または Intel）
- [rustup](https://rustup.rs/) で導入した Rust
- Xcode Command Line Tools と CMake（`xcode-select --install`、`brew install cmake`）。端末内で動く
  埋め込みライブラリをソースからビルドするためです
- `tmux`（セッションの起動に必要。一部のテストも tmux 関連のロジックを実行します）
- 起動経路を手動で確かめる場合は、agent CLI を 1 つ以上（`claude`、`codex`、`agy`、`opencode`、`grok`）

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

ローカルのセッションインデックスを保持できるインスタンスは同時に 1 つだけです。
ソースから実行するときはインストール済みのビルドを終了してください（その逆も同様です）。

## PR を出す前に

CI と同じ検査を実行してください。

```sh
cargo fmt --check
cargo clippy --locked -- -D warnings
cargo test --locked
```

6 件のテストは、認証済みの `codex`、`claude`、`agy` と `tmux` が手元に必要なため
`#[ignore]` されています。これらは CLI 間の復元を end-to-end で確かめる唯一の
テストで、CI では実行できません。変更が復元や共有セッションアーカイブに触れる
場合は、ローカルで実行し、その旨を PR に書いてください。

```sh
cargo test --locked -- --ignored
```

`relay/` や `ios/` を変更した場合、CI は次の検査も実行します（Node 22.18 以降と Xcode が必要です）。

```sh
(cd relay && npm ci --ignore-scripts && npm run typecheck && npm test)
swift test --package-path ios/OperonRemoteKit
```

`Cargo.lock` の変更は意図したものに限り、可能な限り無関係な変更とは分けてください。

このリポジトリは公開なので、個人のホームフォルダ、マシン名、メールアドレス、リレー、
Apple の Team を示すファイルも CI が拒否します。push の前に
`python3 scripts/check-public.py` で確かめられます。自分だけが知る非公開の語も防ぎたい
ときは `git config --add operon.privateWord <語>` を実行してください。設定は手元の
clone にだけ残ります。

## 自動で動くもの

- **Pull Request の CI。** fork からの PR では、このリポジトリへの push と同じジョブが、
  読み取り専用のトークンで動きます。初めての方の実行は、メンテナーが許可するまで GitHub が
  保留します。*Judge the landing merge* の結果は、この場合は助言です。求められる変更記録は
  メンテナーが書きます。GitHub のランナー不足で失敗した実行は、自動でやり直されます。
- **Claude Code と Codex のフック。** このフォルダを開くと、Claude Code は
  `.claude/settings.json` を、Codex は `.codex/hooks.json` を読み込みます。フックには
  `node`・`jq`・`python3` が必要です。作業を git worktree で行うこと
  （`make wt.new BR=feature/<task>`）を求め、生成物への書き込みを拒否します。Claude Code
  では、commit の前に検査を実行し、レビューゲートを
  `.git/hooks/reference-transaction` に置きます。このゲートは、規模のある commit に
  変更記録（`python3 scripts/change.py new`）がなければ拒否します。不要なら、この
  ファイルを消してください。
- **それ以外にはありません。** エディタと git だけを使う場合、手元では何も動きません。
  言語など自分だけの設定は、git が無視する `.claude/settings.local.json` に書いてください。

## Pull request の進め方

1. 変更用の branch を作成します。`main` に直接 commit しないでください。
2. 変更を加え、前節の検査を実行します。
3. PR を開き、[PR テンプレート](.github/PULL_REQUEST_TEMPLATE.md)を埋めます。
   パイプラインの成果物へのリンク（省いた場合はその理由）、チェックリスト、
   UI の変更ならスクリーンショットを添えてください。
4. レビューに対応し、自動検査（`cargo fmt --check`、`cargo clippy --locked -- -D warnings`、
   `cargo test --locked`）がすべて通ることを確認します。merge の承認は人が行います。
5. ユーザー向けドキュメントに触れる変更では、3 言語版を同時に更新します
   （「慣習」を参照）。

## Commit メッセージ

既存の履歴と同じく、短い Conventional Commits 形式の件名を使ってください。
`type(scope): 何を、なぜ変えたか` の形で、例えば
`fix(tmux): the suite runs tmux on a server of its own` や
`docs: package-macos.sh builds dist/Operon.app` のように書きます。主な type は
`feat`、`fix`、`docs`、`chore`、`test` です。次節のパイプラインを省いた場合は、
commit メッセージにそう書いてください。

## 変更の進め方

規模のある変更は `docs/sdlc/routes.yaml` のルートと
`docs/sdlc/verification-methods.yaml` の検証方法に従い、成果物を
`docs/sdlc/changes/` の下にまとめて置きます。

ユーザーに見える挙動を追加する、複数のモジュールに触れる、永続化される形を
変える、依存関係を追加する、ポリシーを変える — このいずれかに当たるときに
使ってください。タイポ、翻訳の修正、1 行の修正では省いて構いません。その場合は
commit メッセージにそう書いてください。

## 慣習

- **ドキュメントは 3 言語で管理します。** ユーザー向けドキュメントを変更する
  ときは、[README.md](README.md)、[README.ko.md](README.ko.md)、
  [README.ja.md](README.ja.md) を同時に更新してください。構成を揃えておくと
  レビューしやすくなります。
- **Changelog を更新します。** ユーザーに影響する重要な変更やリリースノートは
  [CHANGELOG.md](CHANGELOG.md) に記録します。
- **デザイントークンの正は 1 か所です。** 色・テーマの変更では、定数と併せて
  [`DESIGN.md`](DESIGN.md) を更新し、WCAG 2.1 AA のコントラストテストを通して
  ください。
- **耐久性を重視します。** ストアスキーマ、マイグレーション/ロールバック、
  キャンセルサイドカー、tmux の停止/再試行、走査・出力の上限に触れる変更には、
  追加のテストと、扱う失敗モードの説明が必要です。
- **ローカルファーストを徹底します。** テレメトリ、アカウント、クラウド呼び出しは
  ありません。新しい依存関係はこの観点で精査します。
- **シークレットは含めません。** API キー、トークン、個人情報を commit しないで
  ください。

## コントリビューションのライセンス

コントリビューションを提出することで、それがプロジェクトの他の部分と同じ
[MIT License](LICENSE) でライセンスされることに同意したものとみなします。

## メンテナー向け

**外部の Pull Request を取り込む。** 先に差分をすべて読みます。特に、CI やフックが実行する
`.github/`・`.claude/`・`.cli/`・`scripts/`・`build.rs` に注意してください。merge ゲートは
このリポジトリの branch での CI を確かめるので、続いて branch に取り込みます。

```sh
make wt.new BR=feature/<NNN-name>
# その worktree の中で
git fetch origin pull/<number>/head
git merge --squash FETCH_HEAD
```

変更記録を加え、`--author` にコントリビューターを指定して commit します。あとは通常の変更と
同じ手順で取り込み、PR の本文に `Closes #<number>` と書きます。

**リリースを公開する。** `Cargo.toml` と `Cargo.lock` の `version` を上げ、
[CHANGELOG.md](CHANGELOG.md) にその版の節を作る変更を、先に取り込みます。`main` の CI が
通ったら、タグを push します。

```sh
git fetch origin
git tag v<version> origin/main
git push origin v<version>
```

*Release* workflow が、その commit で CI が作ったアプリを公開します。タグと中身が合わなければ
拒否します。`gh workflow run release.yml -f tag=v<version>` は、公開せずに同じ条件を確かめます。

## バグと脆弱性の報告

バグはこのリポジトリの **Issues** タブから、バグ報告テンプレートを使って報告して
ください。セキュリティ上の脆弱性は [SECURITY.ja.md](SECURITY.ja.md) に従い、
公開の Issue は立てないでください。
