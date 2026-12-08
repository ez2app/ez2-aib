[English](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.md) | [繁體中文](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.zh-TW.md) | [日本語](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ja.md) | [한국어](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ko.md)

# 參與開發

aib 就在本倉開發(0.1.7 起)。PR 在這裡審查、合併,每一版都從 `main` 發出。

- **歡迎開 issue** —— 錯誤、問題、點子都可以。請附上你跑的 `aib` 指令與輸出。
- **歡迎 PR。** 從最新的 `main` 開分支;`main` 規則集列的必要檢查要全過(見 [docs/DEV-RULES.zh-TW.md](docs/DEV-RULES.zh-TW.md) R5),
  維護者才會合併。小而聚焦、附測試的改動最好審。PR 開著時 `main` 前進了,請把 `main` merge 進你的分支,讓檢查重跑。
  第一次改動前請先讀 [docs/DEV-RULES.zh-TW.md](docs/DEV-RULES.zh-TW.md)。
  推上來之前請先跑測試:`cargo test --workspace` 與 `python3 -m unittest discover -s tests -v`
- **發版**由維護者做:改 `pyproject.toml` 與 `aib/VERSION` 的版本、在每份 `CHANGELOG` 最上面加一節,
  再跑發版流程;它先檢查套件,過了才上傳 PyPI。
- 程式註解因為歷史原因大多是繁體中文;issue 與 PR 用英文完全沒問題。
