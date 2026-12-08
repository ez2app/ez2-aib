[English](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.md) | [繁體中文](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.zh-TW.md) | [日本語](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ja.md) | [한국어](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ko.md)

# Contributing

aib is developed in this repository (since 0.1.7). Pull requests are reviewed and merged here, and every release
is cut from `main`.

- **Issues are welcome** — bugs, questions, ideas. Please include the `aib` command you ran and its output.
- **Pull requests are welcome.** Branch from the latest `main`; every required check in the `main` ruleset must pass before a maintainer merges
  (see [docs/DEV-RULES.md](docs/DEV-RULES.md), R5). Small, focused changes with a test are the easiest to
  review. If `main` moves while your PR is open, merge `main` into your branch so the checks run again.
  Read [docs/DEV-RULES.md](docs/DEV-RULES.md) before your first change.
  Run the tests before you push: `cargo test --workspace` and `python3 -m unittest discover -s tests -v`
- **Releases** are made by a maintainer: the version in `pyproject.toml` and `aib/VERSION` and a section at the top
  of each `CHANGELOG`, then the release workflow, which checks the package before it is uploaded to PyPI.
- Code comments are mostly in Traditional Chinese for historical reasons; English is fine in issues and PRs.
