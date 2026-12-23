# tinymemory

[English](README.md) | **日本語**

コーディングエージェントのための、軽量・高速・ローカルな長期記憶 — **Claude Code** と **Codex CLI** が同じ記憶を共有します。

```
/remember   →   /clear   →   記憶は自動で読み込まれる
```

- **Rustバイナリ1個(約1MB)+ プレーンなMarkdownファイル。** デーモンなし、DBなし、MCPサーバーなし、Webアプリなし、APIキーなし、埋め込みモデルなし。
- **両エージェントで1つのストア。** Claude Code も Codex も同じ `~/.tinymemory` を読み書き。
- **recallは全自動。** `SessionStart` フックが新しいセッション(`/clear` 直後を含む)にプロジェクトの記憶を自動注入。Claude Codeでは読み込み確認の1行(`tinymemory: loaded 2 facts + 1 session (project: myapp)`)が表示されるので、正常に読み込まれたことが目で確認できます。Codexではフック実行中に固定のステータス行(`Loading tinymemory`)が表示されます。
- **データはあなたのもの。** 記憶はすべてfrontmatter付きMarkdownファイル。`cat` で読め、手で編集でき、grepでき、gitに入れられる。
- **日本語検索に強い。** トークナイザなしの部分一致なので「人事」「経費」のような2文字語も正確にヒット。

## なぜ作ったか

既存のエージェント記憶ツールは重い: 常駐ワーカー、Node/Bun/Pythonのランタイム連鎖、ベクタDB、Webビューア、大量のMCPツール。インストール失敗の大半は記憶そのものではなくその周辺機構が原因です。tinymemoryはそれらを意図的にすべて排除しました。要約はエージェントが書き(文脈を持っているので)、バイナリはファイルの保存と検索だけを行い(それが得意なので)、他には何も動きません。

## インストール

```sh
cargo install tinymemory
tinymemory init          # Claude Code / Codex 両方のフックとスキルを設定
```

片方だけなら `tinymemory init claude` / `tinymemory init codex`。結果は `tinymemory doctor` で確認できます。

ビルド済みバイナリ（Rust 環境不要）を各 [GitHub Release](https://github.com/arkrtm/tinymemory/releases) に添付しています: macOS（arm64 / x86_64）、Linux の静的バイナリ（x86_64 / arm64、musl のため glibc のバージョンを問わない）、Windows（x86_64）。[mise](https://mise.jdx.dev) なら:

```sh
mise use -g github:arkrtm/tinymemory
```

Claude Code はプラグインとして入れることもできます:

```
/plugin marketplace add arkrtm/tinymemory
/plugin install tinymemory@tinymemory
```

(いずれの場合もバイナリは必要です: `cargo install tinymemory`)

> 注: プラグイン経由で入れた場合、スキル名は名前空間付きになります — `/tinymemory:remember` と `/tinymemory:recall`。`tinymemory init` 経由なら以下の表の短い `/remember` / `/recall` が使えます。

**Codex の初回のみ必要な手順:**
- `codex` を起動し、信頼レビュー(`/hooks`)で tinymemory のフックを一度承認する。
- 任意: デフォルトのサンドボックス下でエージェントが承認プロンプトなしに保存できるようにするには `~/.codex/config.toml` に追記:
  ```toml
  [sandbox_workspace_write]
  writable_roots = ["/Users/you/.tinymemory"]
  ```

**ネイティブ Windows:**
- Claude Code はフックを Git Bash で実行するので、必要なのは Git for Windows だけです。
- Codex はフックのコマンドをセッションのシェル(PowerShell)で実行するため、`sh -c` のフックは動きません。そこで `tinymemory init codex` は `~/.codex/hooks.json` に PowerShell の `commandWindows` も書き込みます(Codex は Windows でだけこれを使います)。この対応より前に Codex のフックを入れた場合や、プラグイン経由(フックに上書きが無い)の場合は、`sh` を PATH に通す(例: Git の `usr\bin`)か、`hooks.json` から tinymemory のエントリを削除して `tinymemory init codex` をやり直してください。動かない Codex のフックは `tinymemory doctor` が `ok` ではなく警告として報告します。
- `writable_roots` のパスは、バックスラッシュをエスケープした TOML 文字列(`"C:\\Users\\you\\.tinymemory"`)で書きます。`init` はその形で出力します。

## 使い方

| セッション内 | 何が起きるか |
|---|---|
| `/remember`(Codex: `$remember`) | エージェントが構造化されたセッション要約を書き、`tinymemory save` で保存。 |
| `/clear` | コンテキストがリセットされ、SessionStartフックが新セッションに記憶を自動注入。Claude Codeでは `tinymemory: loaded …` の確認行が表示される。 |
| `tinymemory next "…"` の後の `/clear` | 新しいセッションの先頭に「次にすること」が出ます。「続けて」と言えば始まります。 |
| `/recall`(Codex: `$recall`) | セッション途中での手動recall。 |
| `/dream`(Codex: `$dream`) | 溜まった記憶をエージェントが整理: 重複factの統合、古い決定の更新、superseded削除、古いセッションのアーカイブ。 |

remember → clear → recall のループは実質2操作(`/remember` と `/clear`)。recallの操作は不要です。

**Dreaming(記憶の整理)。** Claude Code純正のAuto Dream(Claude自身の記憶ファイル専用)と同じ発想で、tinymemoryのストアも定期的な整理で品質が保たれます — ただしtinymemoryでは、エージェントがあなたのセッション内で行うので過程が見えます。`tinymemory dream` が候補を機械的に抽出し(supersededエントリ、recallインデックスから溢れたセッション、90日以上前のfact)、dreamスキルがエージェントに各項目を現コードと照合させ、factの統合・更新・削除と古いセッションの `archive`(`archive/` サブディレクトリへの可逆的な移動)を行わせます。

**Dreamingは自動で発火します。** 整理債務が溜まると(superseded 3件以上、または未インデックスセッション5件以上)、次のセッション開始時に注入される記憶ブロックの末尾に「他の作業の前に整理せよ」という指示が付き、**ユーザーの操作ゼロで、コンテキストが空いているセッション冒頭に**エージェントがdreamを実行します。`/dream` での手動実行も可能で、`save` も債務蓄積時にリマインドを表示します。整理が済むと指示は消えます。

### CLI

```
tinymemory save     [--title T] [--type session|fact|card] [--tags a,b] [--global] [--project P]   # 本文はstdin
tinymemory next     [<text>]           # /clear の後のセッションに渡す次の一手(worktreeごと。文が無ければstdin)
tinymemory cards    [pass|fail <id>]   # 今日の復習カード / 答えを記録
tinymemory recall   [--budget 6000] [--sessions 3]
tinymemory search   <query> [--limit 10] [--json]     # 部分一致、日本語OK
tinymemory list / show <id> / delete <id> / archive <id>
tinymemory dream    # 整理レポート(/dreamスキルの入力)
tinymemory init [claude|codex|all] / doctor
```

## 保存のしくみ

```
~/.tinymemory/memories/
├── myrepo-1a2b3c4d/                  # プロジェクトごと(git root-commitで識別:
│   ├── 20260729-153000-a1b2.md       #  worktree・クローン・移動したリポジトリは
│   └── 20260728-101500-77ff.md       #  同じ記憶を共有)
└── _global/                          # ユーザー全体のfactと好み
```

各記憶はfrontmatter付きMarkdown(`id`, `type: session|fact|card`, `title`, `tags`, `created`, `source`、加えてCLIが開示した場合のみ来歴ポインタ `session` / `transcript`、sessionには `branch`、cardには `due` / `step`)。種類は3つ:

- **session** — 何をしたか、決定事項、現在の状態、次のステップ(`/remember` 時にエージェントが記述)
- **fact** — 永続的な知識: ビルドコマンド、不変条件、好み(ユーザー全体なら `--global`)

- **card** — 間違えた質問とその答え。`tinymemory cards` が1・3・7・21・60日後に出し直し、覚えたらアーカイブします。recallには混ざらず、セッション開始時に件数だけ出ます。

作業ブランチでは、そのブランチの最新の要約がrecallの先頭に来ます(並行worktreeの記憶に埋もれません)。

**決定の更新:** 同じタイトルでfactを保存し直すと、recallにはタイトルごとに最新の1件だけが表示されます。`save` は `Supersedes <id>` と出力するので、エージェントは不要になった古いエントリを `tinymemory delete` できます。全項目が日付付き・新しい順なので、新しい決定は常に古い決定より上に表示されます。

`recall` は予算制限付きブロックを組み立てます: fact全件 → 直近セッション要約3件 → それより古いセッションの1行インデックス。深掘りはエージェントが `tinymemory search` / `tinymemory show <id>` で行えます。

**来歴(Provenance)。** 要約は本質的に非可逆圧縮です — 正確なコマンド、正確なエラー文、逐語的な依頼内容はCLI自身のセッショントランスクリプトにしか残りません。そこで保存時に、CLIが開示している場合に限り**その記憶を生んだセッション**を記録します: CLIが既に公開しているセッションIDとトランスクリプトのパス(Claude Codeは環境変数とSessionStartフックから、Codexはフックのみから)を、不透明なfrontmatterポインタとしてそのまま書くだけです。`tinymemory show <id>` はこれをOriginフッターに展開し、そのまま実行できる再開コマンド(`claude --resume <id>` / `codex resume <id>`)とトランスクリプトがまだディスク上にあるかを表示します — 正確な文字列が必要なエージェントは推測せずに生ログへ戻れます。Claude Code側のリンクは正確です。Codex側は「プロジェクト内で最も新しく開始されたセッション」というベストエフォートの推定なので、同一プロジェクトの並行セッション(worktreeはプロジェクトを共有します)では稀に隣のセッションを指すことがあります。バイナリはトランスクリプトを開くことも解析することも決してありません。ポインタが切れていても、CLIが掃除しただけです。Claude Codeはデフォルト30日で削除します — `tinymemory doctor` が警告するので、生の履歴を長く残したい場合は `~/.claude/settings.json` の `cleanupPeriodDays` を上げてください。(ポインタの配管は `~/.tinymemory` 内の小さな `state/sessions/*.json` に置かれ、7日で自動削除されます — 記憶ではなく作業用ステートです。)

## 設計上の制約(このツールがやらないこと)

- バックグラウンドプロセス・ポート・`~/.tinymemory` 以外の状態を持たない
- LLM API呼び出しをしない — 要約はセッション内のエージェントが書く
- トランスクリプトを解析しない — 両CLIともセッションファイルは内部フォーマットと明言している。記憶がトランスクリプトを**指す**ことはある(保存時にIDとパスを記録)が、バイナリが中身を開くことは決してない
- ベクタ検索をしない — 記憶の規模(数千件)ではMarkdownのスコア付き部分一致スキャンが数msで完了し、短い日本語語彙ではtrigramインデックスより正確

Claude Code の auto-memory や Codex のネイティブmemoriesはツール単位の記憶です。tinymemoryのニッチは**共有された透明な**ストア: 両エージェントが読み書きする1組のファイルで、人間が確認・編集できることです。

## ライセンス

MIT
