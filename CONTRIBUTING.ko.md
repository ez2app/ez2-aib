[English](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.md) | [繁體中文](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.zh-TW.md) | [日本語](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ja.md) | [한국어](https://github.com/ez2app/ez2-aib/blob/main/CONTRIBUTING.ko.md)

# 기여하기

aib는 이 저장소에서 개발됩니다(0.1.7부터). 풀 리퀘스트는 이곳에서 검토되고 병합되며, 모든 릴리스는 `main`에서
만들어집니다.

- **이슈를 환영합니다** — 버그, 질문, 아이디어 모두 좋습니다. 실행한 `aib` 명령과 그 출력을 함께 적어 주십시오.
- **풀 리퀘스트를 환영합니다.** 최신 `main`에서 브랜치를 만드십시오. 메인테이너가 병합하기 전에 `main` 규칙 세트의
  필수 검사가 모두 통과해야 합니다([docs/DEV-RULES.md](docs/DEV-RULES.md) R5). 테스트가 포함된 작고 집중된 변경이 가장
  검토하기 쉽습니다. PR이 열려 있는 동안 `main`이 앞서 나가면 `main`을 브랜치에 병합해 검사를 다시 실행하십시오.
  첫 변경 전에 [docs/DEV-RULES.md](docs/DEV-RULES.md)를 읽어 주십시오.
  푸시하기 전에 테스트를 실행해 주십시오: `cargo test --workspace`와 `python3 -m unittest discover -s tests -v`
- **릴리스**는 메인테이너가 합니다. `pyproject.toml`과 `aib/VERSION`의 버전, 각 `CHANGELOG` 맨 위의 절을
  고친 뒤 릴리스 워크플로를 실행합니다. 워크플로는 패키지를 검사한 뒤에야 PyPI에 올립니다.
- 코드 주석은 역사적인 이유로 대부분 번체 중국어로 되어 있습니다. 이슈와 PR에서는 영어를 써도 괜찮습니다.
