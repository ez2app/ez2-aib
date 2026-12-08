[English](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.md) | [繁體中文](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.zh-TW.md) | [日本語](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ja.md) | [한국어](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ko.md)

# コントリビューション

aib はこのリポジトリで開発されています（0.1.7 から）。プルリクエストはここでレビューされてマージされ、
すべてのリリースは `main` から作られます。

- **Issue を歓迎します** — バグ、質問、アイデアなど。実行した `aib` コマンドとその出力を添えてください。
- **プルリクエストを歓迎します。** 最新の `main` からブランチを作ってください。メンテナーがマージする前に、
  `main` のルールセットに並ぶ必須チェックがすべて通る必要があります（[docs/DEV-RULES.md](docs/DEV-RULES.md) R5）。テスト付きの小さく
  焦点を絞った変更が最もレビューしやすくなります。PR を開いている間に `main` が進んだら、`main` を
  あなたのブランチにマージしてチェックを再実行してください。
  最初の変更の前に [docs/DEV-RULES.md](docs/DEV-RULES.md) を読んでください。
  プッシュする前にテストを実行してください:`cargo test --workspace` と `python3 -m unittest discover -s tests -v`
- **リリース**はメンテナーが行います。`pyproject.toml` と `aib/VERSION` のバージョンと各 `CHANGELOG` の先頭の節を
  更新し、リリースワークフローを実行します。ワークフローはパッケージを検査してから PyPI へアップロードします。
- コード内のコメントは歴史的な経緯から主に繁体字中国語で書かれています。Issue や PR は英語でも問題ありません。
