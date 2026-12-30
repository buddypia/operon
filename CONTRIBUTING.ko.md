[English](CONTRIBUTING.md) | [日本語](CONTRIBUTING.ja.md) | 한국어

# Operon에 기여하기

기여를 고려해 주셔서 감사합니다. 이슈, Pull Request, 번역 모두 환영합니다.
English / 한국어 / 日本語 중 어느 언어로 작성하셔도 됩니다.

## 개발 환경

- macOS (Apple Silicon 또는 Intel)
- [rustup](https://rustup.rs/)으로 설치한 Rust
- Xcode Command Line Tools와 CMake(`xcode-select --install`, `brew install cmake`). 기기에서
  동작하는 임베딩 라이브러리를 소스에서 빌드합니다
- `tmux` (세션 실행에 필요하며, 일부 테스트도 tmux 관련 로직을 실행합니다)
- 실행 경로를 직접 확인하려면 agent CLI 하나 이상(`claude`, `codex`, `agy`, `opencode`, `grok`)

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

로컬 세션 인덱스는 한 번에 하나의 인스턴스만 잡을 수 있습니다. 소스에서
실행할 때는 설치된 빌드를 종료하고, 반대의 경우도 마찬가지입니다.

## PR을 열기 전에

CI와 동일한 검사를 실행하세요.

```sh
cargo fmt --check
cargo clippy --locked -- -D warnings
cargo test --locked
```

6개 테스트는 인증된 `codex`, `claude`, `agy`와 `tmux`가 머신에 있어야 하므로
`#[ignore]` 상태입니다. 이 테스트들은 CLI 간 복원에 대한 유일한 end-to-end
검증이며 CI에서는 실행할 수 없습니다. 변경이 복원이나 공유 세션 아카이브를
건드린다면 로컬에서 실행하고 PR에 그 사실을 밝혀 주세요.

```sh
cargo test --locked -- --ignored
```

`relay/`나 `ios/`를 변경했다면 CI는 다음 검사도 실행합니다(Node 22.18 이상과 Xcode 필요).

```sh
(cd relay && npm ci --ignore-scripts && npm run typecheck && npm test)
swift test --package-path ios/OperonRemoteKit
```

`Cargo.lock` 변경은 의도한 것으로 한정하고, 가능하면 관련 없는 수정과 분리해
주세요.

이 저장소는 공개되어 있으므로, 개인의 홈 폴더, 컴퓨터 이름, 메일 주소, 릴레이, Apple
Team이 드러나는 파일도 CI가 거부합니다. push하기 전에
`python3 scripts/check-public.py`로 확인할 수 있습니다. 자신만 아는 비공개 단어도 막으려면
`git config --add operon.privateWord <단어>`를 실행하세요. 이 설정은 자신의 clone에만
남습니다.

## 자동으로 실행되는 것

- **Pull Request의 CI.** fork에서 보낸 PR에는 이 저장소에 push했을 때와 같은 작업이 읽기
  전용 토큰으로 실행됩니다. 처음 기여하는 분의 실행은 메인테이너가 허용할 때까지 GitHub가
  보류합니다. *Judge the landing merge*의 결과는 이 경우 참고용입니다. 거기서 요구하는 변경
  기록은 메인테이너가 작성합니다. GitHub 러너가 부족해서 실패한 실행은 자동으로 다시
  시작됩니다.
- **Claude Code와 Codex의 훅.** 이 폴더를 열면 Claude Code는 `.claude/settings.json`을,
  Codex는 `.codex/hooks.json`을 읽습니다. 훅에는 `node`, `jq`, `python3`가 필요합니다.
  작업을 git worktree에서 하도록 요구하고(`make wt.new BR=feature/<task>`), 생성된 파일에
  쓰는 것을 거부합니다. Claude Code에서는 commit하기 전에 검사를 실행하고, 리뷰
  게이트를 `.git/hooks/reference-transaction`에 둡니다. 이 게이트는 규모가 있는 commit에
  변경 기록(`python3 scripts/change.py new`)이 없으면 거부합니다. 필요 없으면 그 파일을
  지우세요.
- **그 밖에는 없습니다.** 에디터와 git만 쓰면 내 컴퓨터에서는 아무것도 실행되지 않습니다.
  언어처럼 자신에게만 필요한 설정은 git이 무시하는 `.claude/settings.local.json`에
  적으세요.

## Pull request 절차

1. 변경용 branch를 만드세요. `main`에 직접 commit하지 않습니다.
2. 변경을 만들고 앞 절의 검사를 실행합니다.
3. PR을 열고 [PR 템플릿](.github/PULL_REQUEST_TEMPLATE.md)을 채웁니다.
   파이프라인 산출물 링크(생략했다면 그 이유), 체크리스트를 작성하고 UI 변경에는
   스크린샷을 첨부하세요.
4. 리뷰에 응답하고 모든 자동 검사(`cargo fmt --check`,
   `cargo clippy --locked -- -D warnings`, `cargo test --locked`)가 통과하도록
   합니다. merge 승인은 사람이 합니다.
5. 사용자 문서를 건드리는 변경이라면 세 언어 버전을 함께 갱신합니다
   (규칙 절 참조).

## Commit 메시지

기존 히스토리처럼 짧은 Conventional Commits 스타일의 제목을 사용하세요.
`type(scope): 무엇을, 왜 바꿨는지` 형태이며, 예를 들어
`fix(tmux): the suite runs tmux on a server of its own` 또는
`docs: package-macos.sh builds dist/Operon.app` 와 같이 씁니다. 주요 type은
`feat`, `fix`, `docs`, `chore`, `test`입니다. 다음 절의 파이프라인을 생략했다면
commit 메시지에 그렇게 적어 주세요.

## 변경을 만드는 방식

규모가 있는 변경은 `docs/sdlc/routes.yaml`의 라우트와
`docs/sdlc/verification-methods.yaml`의 검증 방식을 따르며, 산출물은
`docs/sdlc/changes/` 아래에 함께 놓습니다.

사용자에게 보이는 동작을 추가하거나, 두 개 이상의 모듈을 건드리거나, 저장되는
형태를 바꾸거나, 의존성을 추가하거나, 정책을 바꿀 때 사용하세요. 오타, 번역
수정, 한 줄 수정에는 생략해도 되며, 그 경우 commit 메시지에 그렇게 적어 주세요.

## 규칙

- **문서는 세 언어로 관리합니다.** 사용자 문서를 변경할 때는
  [README.md](README.md), [README.ko.md](README.ko.md),
  [README.ja.md](README.ja.md)를 함께 갱신해 주세요. 구조를 동일하게 유지하면
  리뷰가 쉬워집니다.
- **Changelog를 갱신합니다.** 사용자에게 영향을 미치는 주요 변경과 릴리스
  노트는 [CHANGELOG.md](CHANGELOG.md)에 기록합니다.
- **디자인 토큰의 기준은 한 곳입니다.** 색·테마 변경은 상수와 함께
  [`DESIGN.md`](DESIGN.md)를 갱신하고 WCAG 2.1 AA 명암비 테스트를 통과해야
  합니다.
- **내구성이 중요합니다.** 저장소 스키마, 마이그레이션/롤백, 취소 사이드카,
  tmux 정지/재시도, 스캔·출력 상한을 바꾸는 변경에는 추가 테스트와 그 변경이
  다루는 실패 양상에 대한 설명이 필요합니다.
- **로컬 퍼스트는 말 그대로 로컬 퍼스트입니다.** 텔레메트리, 계정, 클라우드
  호출은 없습니다. 새 의존성은 이 기준으로 신중하게 검토합니다.
- **시크릿은 금지입니다.** API 키, 토큰, 개인정보를 commit하지 마세요.

## 기여물의 라이선스

기여물을 제출하면 그것이 프로젝트의 나머지 부분과 동일한
[MIT License](LICENSE)로 라이선스된다는 데 동의하는 것으로 간주합니다.

## 메인테이너용

**외부 Pull Request 반영하기.** 먼저 diff를 모두 읽습니다. 특히 CI와 훅이 실행하는
`.github/`, `.claude/`, `.cli/`, `scripts/`, `build.rs`를 주의해서 보세요. merge 게이트는 이
저장소의 branch에서 실행된 CI를 확인하므로, 이어서 branch로 가져옵니다.

```sh
make wt.new BR=feature/<NNN-name>
# 그 worktree 안에서
git fetch origin pull/<number>/head
git merge --squash FETCH_HEAD
```

변경 기록을 추가하고, `--author`에 기여자를 지정해 commit합니다. 그다음은 일반 변경과 같은
절차로 반영하고, PR 본문에 `Closes #<number>`를 적습니다.

**릴리스 공개하기.** `Cargo.toml`과 `Cargo.lock`의 `version`을 올리고
[CHANGELOG.md](CHANGELOG.md)에 그 버전의 절을 만드는 변경을 먼저 반영합니다. `main`의 CI가
통과하면 태그를 push합니다.

```sh
git fetch origin
git tag v<version> origin/main
git push origin v<version>
```

*Release* workflow가 그 commit에서 CI가 만든 앱을 공개합니다. 태그와 내용이 맞지 않으면
거부합니다. `gh workflow run release.yml -f tag=v<version>`은 공개하지 않고 같은 조건을
확인합니다.

## 버그와 취약점 신고

버그는 이 저장소의 **Issues** 탭에서 버그 리포트 템플릿으로 제보해 주세요.
보안 취약점은 [SECURITY.ko.md](SECURITY.ko.md)를 따르며, 공개 이슈로 올리지
마세요.
