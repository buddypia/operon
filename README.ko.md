# Operon

**Mac에서 돌리는 모든 AI 코딩 에이전트를 창 하나에 모으고, 누가 당신을 기다리는지 항상 보여 줍니다.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-black.svg)](#요구-사항)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)

[English](README.md) · 한국어 · [日本語](README.ja.md) · 매뉴얼: [EN](docs/MANUAL.md) · [KO](docs/MANUAL.ko.md) · [JA](docs/MANUAL.ja.md)

---

Operon은 Claude Code, Codex CLI, Antigravity CLI, OpenCode, Grok Build와 임의의 커스텀 에이전트를
모든 프로젝트에 걸쳐 실행하고 감독하는 Rust 네이티브 macOS 앱입니다. 에이전트마다 전용 `tmux`
세션에서 동작하므로, 앱을 종료해도 작업은 계속되고 어떤 터미널에서든 attach할 수 있습니다.

Operon에는 텔레메트리도, 계정도, 클라우드 서비스도 없습니다. Mac 앱, 모바일 웹 앱,
iPhone·iPad 앱의 화면은 한국어·영어·일본어를 지원합니다.

![Operon 홈: 모든 프로젝트의 세션을 확인 필요·실행 중·유휴로 한눈에](docs/images/01-home.png)

## Operon의 강점

- **누가 기다리는지 바로 보입니다.** 작업 중인 에이전트와 질문에서 멈춘 에이전트를 구분합니다. 기다리는
  수를 툴바와 Dock 아이콘에 표시하고, `⌘J`로 가장 오래 기다린 세션을 엽니다.
- **작업이 끊기지 않습니다.** Operon을 종료해도 에이전트는 계속 동작합니다. 크래시나 Mac 재시동 뒤에는
  열려 있던 탭이 저장된 대화와 함께 돌아옵니다.
- **병렬로 돌려도 충돌하지 않습니다.** 요청 하나를 Claude Code·Codex·Antigravity·OpenCode·Grok Build 중
  둘 이상에 동시에 맡길 수 있습니다. 각자 전용 git worktree와 브랜치에서 작업하므로, 결과를 비교해 원하는 것을
  병합합니다.
- **내보내기 전에 검토합니다.** hunk 단위로 스테이징하거나 폐기하고, 줄에 남긴 메모를 한 메시지로 묶어
  에이전트에게 돌려보냅니다. 커밋, push, PR 생성까지 같은 화면에서 끝납니다. force push는 없습니다.
- **대화를 다른 CLI로 넘길 수 있습니다.** Claude Code의 대화를 Codex 같은 다른 내장 에이전트에서
  이어 갑니다. 넘길 내용을 만드는 데 모델을 쓰지 않습니다.
- **iPhone에서 조작합니다.** 직접 운영하는 릴레이를 거치는 종단 간 암호화 연결로 프롬프트에 답하고
  라이브 터미널에 입력합니다. 기본값은 꺼짐입니다.
- **남은 사용량이 보입니다.** 계정별 플랜 잔여량을 툴바에 표시합니다. 로컬 파일에서 읽으므로 네트워크
  요청이 없습니다.

## 스크린샷

아래 스크린샷은 일본어 화면입니다. 언어는 설정에서 바꿀 수 있습니다. 화면 속 프로젝트·세션·에이전트 출력·사용량은 데모입니다.

| | |
| --- | --- |
| ![권한 프롬프트에서 기다리는 Claude Code 세션. 세션 열과 사이드 패널 포함](docs/images/02-needs-you.png) | ![한 프로젝트의 두 에이전트를 분할한 탭 그룹으로 나란히 놓은 화면](docs/images/07-split.png) |
| **확인 필요** — 권한 대기 프롬프트를 감지해 그 세션을 확인 필요로 셉니다. | **나란히 보기** — 탭을 가장자리로 끌면 패널을 최대 네 개까지 동시에 볼 수 있습니다. |
| ![단어 단위 강조와 hunk별 스테이징·폐기가 있는 커밋되지 않은 diff](docs/images/04-diff.png) | ![새 세션 시트: 에이전트, 병렬 실행, 계정, 모델, 요청, 작업 위치](docs/images/06-new-session.png) |
| **diff 리뷰** — hunk마다 따로 스테이징하거나 폐기할 수 있습니다. | **새 세션**(`⌘N`) — 에이전트·계정·모델을 고르고, 요청에 템플릿·GitHub Issue·`@` 컨텍스트를 쓸 수 있습니다. |
| ![전용 git worktree에서 동작하는 Claude Code 세션. 라이브 터미널과 파일 트리](docs/images/03-session-claude.png) | ![주요 작업과 그 키가 나열된 검색·작업 팔레트](docs/images/05-palette.png) |
| **라이브 세션** — 실제 tmux 터미널 옆에 파일·대화·변경 사항. | **검색·작업**(`⌘K`) — 작업·세션·프로젝트·파일·심볼 검색. |

## 요구 사항

| 요구 사항 | 비고 |
| --- | --- |
| macOS 12 이상 | Apple Silicon 또는 Intel |
| Rust 툴체인 | 소스에서 빌드할 때만 필요: [rustup](https://rustup.rs/)으로 설치 |
| CMake와 Xcode Command Line Tools | 소스에서 빌드할 때만 필요: `brew install cmake`, `xcode-select --install` |
| tmux | 세션 시작에 필수: `brew install tmux` |
| 에이전트 CLI 하나 이상 | `PATH`에 있는 `claude`·`codex`·`agy`·`opencode`·`grok`, 또는 임의의 명령 |
| gh(선택) | PR과 Issue 기능에 사용 |

## 시작하기

[Releases](https://github.com/buddypia/operon/releases)에서 `Operon-<version>-macos-universal.zip`을
내려받아 압축을 풀고 `Operon.app`을 `/Applications`로 옮깁니다. 아직 Apple 공증을 받지 않아 첫 실행은
macOS가 막습니다. **시스템 설정 → 개인정보 보호 및 보안**을 열고 **그래도 열기**를 누르세요.

소스에서 실행할 수도 있습니다.

```sh
git clone https://github.com/buddypia/operon.git
cd operon
cargo run --release
```

첫 화면에서 tmux와 에이전트 CLI가 준비되었는지 보여 주고, 빠진 것이 있으면 설정 안내로 연결합니다.
`⌘O`로 프로젝트 폴더를 추가하고 `⌘N`으로 세션을 시작하세요. 세션 기록은 한 번에 Operon 하나만 쓸 수
있으므로, 소스에서 실행하기 전에 설치된 Operon을 종료하세요. 반대의 경우도 같습니다.

`dist/Operon.app`을 만들려면 `bash scripts/package-macos.sh`를 실행합니다([자세히](#빌드와-릴리스-채널)).

## 지원 에이전트

| 에이전트 | 명령 | 상태 출처 | Handoff 출발 | Handoff 도착 | 잔여량 표시 | 계정 |
| --- | --- | --- | :---: | :---: | :---: | --- |
| Claude Code | `claude` | 훅 | ✓ | ✓ | ✓ | 플랜·API |
| Codex CLI | `codex` | 훅 | ✓ | ✓ | ✓ | 플랜·API |
| Antigravity CLI | `agy` | 훅 | ✓ | ✓ | ✓ | API |
| Grok Build | `grok` | 훅 | — | ✓ | — | 플랜·API |
| OpenCode | `opencode` | 플러그인 | ✓ | ✓ | — | 플랜·API |
| 커스텀 | 임의의 명령 | 화면 | — | — | — | — |

훅은 설정에서 켰을 때 Operon이 각 CLI의 설정 파일에 추가하는 작은 항목입니다. OpenCode에는 같은 일을
하는 작은 플러그인을 넣습니다. 작업 중·대기 중·완료를 CLI가 직접 알려 줍니다. 끄면 추가한 것만 정확히
제거합니다. 훅이 없으면 터미널 화면을 읽어 상태를 판단합니다.

## 기능

여기서는 요점만 소개합니다. 일상적인 사용법은 [사용자 매뉴얼](docs/MANUAL.ko.md)에 있습니다.

### 세션과 감독

- **열 하나에 모두 모읍니다.** 프로젝트, 프로젝트 그룹, 실행 중인 세션을 드래그 앤 드롭으로 정리합니다.
  확인이 필요한 세션 수는 열 위의 타일에 표시합니다. **기록** 목록에서는 그 세션들이 오래 기다린 순서로
  프로젝트보다 위에 고정되고, 그 자리에서 한 줄로 답할 수 있습니다.
- **필터.** 세션 열 머리글의 **확인 필요**·**실행 중**·**유휴** 세 개의 토글이 실시간 개수를 보여 주고,
  그 아래 선택 칸으로 CLI별로도 좁힐 수 있습니다.
- **네이티브 터미널.** 마우스 선택, `⌘C`, `⌘F` 스크롤백 검색을 지원합니다. 링크는 `⌘`클릭으로 엽니다. 파일
  경로는 클릭하면 할 일을 고르는 메뉴가 나오고, `⌘`클릭하면 편집기의 해당 줄에서 열립니다.
- **실행 옵션을 직접 고릅니다.** 모델, 권한 모드, 추론 강도, 스위치를 그 CLI 자신의 목록에서 고릅니다.
  권한 확인을 건너뛰는 옵션은 동의해야만 실행할 수 있습니다.
- **대기열과 일괄 전송.** 다른 세션이 끝난 뒤 시작하도록 예약하거나, 체크한 유휴 에이전트에게 한 줄을
  보낼 수 있습니다.
- **자동 복원.** 탭이 열려 있는 세션이 크래시하면 스스로 다시 시작합니다. 크래시가 이어지면 15·30·60·120·240초
  간격으로 재시도하고, 그래도 안 되면 멈추고 알려 줍니다.
- **가동 미터.** Claude Code와 Codex 세션의 컨텍스트 사용률, 프롬프트 캐시 적중률, API 환산 추정 비용을
  보여 줍니다. 홈에서는 최근 7일을 비교할 수 있습니다.
- **CLI마다 여러 계정.** 업무용과 개인용 로그인을 나누고 프로젝트나 그룹에 지정할 수 있습니다. API 키는
  macOS 키체인이나 환경 변수에서 읽습니다.
- **키 변경.** 단축키는 `keybindings.json`에서 바꿉니다. `⌘K`에는 주요 작업이 현재 키와 함께 나옵니다.

### Git·리뷰·worktree

- **읽기 쉬운 diff.** 바뀐 단어를 강조하고, 좌우 두 열이나 한 열로 보여 줍니다. 비교할 리비전을 고르거나
  줄마다 커밋을 표시할 수도 있습니다.
- **에이전트에게 남기는 메모.** diff의 줄에 메모를 쓰면 프로젝트의 모든 메모를 파일과 줄 번호와 함께 실행
  중인 에이전트에게 한 번에 보냅니다. 상대가 턴 중이면 보내지 않습니다.
- **고른 파일만 커밋.** 메시지는 직접 쓰거나 로컬 CLI에 초안을 맡깁니다. 원격이 앞서 있으면 push를
  거부합니다.
- **worktree 생성부터 병합까지.** 메인라인에서 만들고, `.operon/setup.sh`로 준비하고, `.operon/run.sh`로
  실행하고, `git merge --no-ff`로 병합합니다. 충돌하면 병합을 되돌립니다.
- **체크포인트.** 상태 훅이 켜져 있으면 worktree 세션에서 요청을 보낼 때마다 파일 스냅샷을 남깁니다.
  최근 다섯 개 중 어디로든 되돌릴 수 있습니다.
- **`gh`를 통한 GitHub 연동.** PR을 만들고, 리뷰와 CI 상태를 보고, Issue에서 세션을 시작합니다.
- **폴더별 개발 서버.** 세션의 폴더가 쓰는 포트와 그 서버를 시작한 세션을 보여 줍니다. 서버도 여기서
  멈출 수 있습니다.
- **내장 편집기.** 구문 강조와 Markdown 렌더링을 지원합니다. 파일을 연 뒤에 에이전트가 고쳤다면 덮어쓰기를
  거부합니다.

### CLI 간 Handoff

- Claude Code·Codex·Antigravity의 대화를 모든 내장 에이전트로 넘기거나, 같은 CLI 안에서 복제할 수
  있습니다. 원래 대화는 바뀌지 않습니다.
- 첫 요청, 최근 대화, 최근 도구 결과 3건을 넘깁니다. 도구 결과는 오류 줄을 남기고 각각 최대 1,000자로
  줄입니다. 정해진 규칙으로 만들므로 모델을 호출하지 않고 토큰도 쓰지 않습니다.
- 지난 대화를 원래 CLI에서 재개하고, 로컬에 있는 Claude Code와 Codex 기록을 전문 검색할 수 있습니다.

### 프로젝트 지식(옵트인)

- 프로젝트의 대화에서 결정, 원인과 수정, 절차, 주의점, 사실을 짧은 노트로 정리합니다. 노트마다 출처 대화로 가는
  링크와 검증됨·미확인 구분이 붙습니다.
- 의미 검색은 [EmbeddingGemma 2](https://huggingface.co/google/embeddinggemma-2)로 Mac의 GPU에서
  동작합니다(310 MB를 한 번 다운로드). 요약에는 이미 쓰는 CLI를 하루 최대 30번 호출합니다.
- 상태 감지 훅을 켜면 새 Claude Code와 Codex 세션에 노트 제목을 최대 10개 전달합니다. 나머지는 에이전트가
  `"$OPERON_EXECUTABLE" knowledge search "query" --json`으로 검색합니다.

### iPhone과 모바일 원격 접속(옵트인)

- **클라이언트는 두 가지.** Xcode로 빌드하는 네이티브 [iPhone 앱](ios/README.md)(iOS 17 이상)과, 직접
  운영하는 릴레이가 제공하는 모바일 웹 앱이 있습니다.
- **할 수 있는 일.** 두 클라이언트 모두 세션을 Mac의 탭 순서대로 보고, 프롬프트에 답하고, 지시를 보내고,
  터미널 출력을 실시간으로 확인하고, 세션 폴더의 파일을 미리 볼 수 있습니다. 전체 제어 권한이 있으면
  터미널에 입력할 수도 있습니다. iPhone 앱에서는 그룹과 프로젝트 보기, 한 번의 탭으로 슬래시 명령 보내기,
  컬러 터미널도 사용할 수 있으며, 전체 제어 권한이 있으면 세션을 시작·중지·보관하거나, 비정상 종료되거나 연결이 끊긴 세션을 다시 시작할 수 있습니다.
- **iPhone과 iPad 앱에서는** Mac에서 고른 아이콘과 색으로 프로젝트와 그룹을 찾을 수 있습니다.
  상태와 CLI로 목록을 좁히고 탭을 눌러 세션을 바꿉니다. 화면이 넓은 iPad에서는 대화 옆에 목록을 띄울 수 있습니다.
- **통신 보호.** Mac은 443 포트로 나가는 연결만 사용합니다. 내용은 P-256과 AES-256-GCM으로 종단 간
  암호화하고, 페어링에는 300초 뒤 만료되는 일회용 QR 코드를 씁니다. 기본 설정에서는 알려진 형식과
  일치하는 API 키와 토큰을 Mac에서 보내기 전에 가립니다([프로토콜](docs/REMOTE_PROTOCOL.md)).
- **권한 관리.** 읽기 전용, 대화 및 승인, 전체 제어의 세 단계 중에서 고릅니다. 기기별 **폐기**와, 모든
  연결을 끊고 원격 접속을 끄는 **지금 모두 끊기**도 있습니다.
- **직접 운영하는 릴레이.** `cd relay && npm ci --ignore-scripts && npx cf login && npm run deploy`로 Cloudflare
  Workers에 배포합니다([릴레이 안내](relay/README.md)).

### 에이전트가 에이전트에게 지시

Operon 세션에서 동작하는 에이전트는 같은 프로젝트의 다른 세션을 나열하고, 화면을 읽고, 요청을 보내고,
끝날 때까지 기다릴 수 있습니다.

```sh
"$OPERON_EXECUTABLE" agents list
"$OPERON_EXECUTABLE" agents send <ID> "테스트를 실행하고 실패를 보고해 줘"
"$OPERON_EXECUTABLE" agents wait <ID>
```

턴을 마쳤거나 아직 첫 요청을 받지 않은 에이전트에게만 보낼 수 있습니다. 이 제한은 실수를 막는 장치이지
보안 경계가 아닙니다. `agents send`를 허용받은 에이전트는 다른 에이전트에게 그 에이전트의 권한으로 일을
시킬 수 있습니다([매뉴얼](docs/MANUAL.ko.md#에이전트가-에이전트에게-지시)).

### 안전장치와 상한

- 세션 기록은 한 번에 Operon 프로세스 하나만 사용합니다. 갱신은 원자적으로 이루어지고, 더 새로운 버전이
  쓴 기록은 건드리지 않습니다.
- 탭을 닫아도 에이전트는 계속 동작합니다. 세션이나 프로젝트를 목록에서 제거해도 파일은 삭제하지 않습니다.
- 기본 설정에서는 24시간 동안 사용하지 않은 세션을 자동으로 중지하고, 종료된 지 7일이 지난 세션 기록을
  삭제합니다. 고정됨·작업 중·확인 필요·읽지 않음 상태의 세션, 서버가 실행 중인 세션, 대기열의 세션이
  끝나기를 기다리는 세션, 재개할 수 없는 열린 에이전트 세션은 중지하지 않습니다. 대화 기록, worktree, 파일은 건드리지 않습니다
  (**설정 → 데이터와 복구 → 세션 자동 정리**).
- 큰 입력에는 상한이 있고, 상한에 닿으면 화면에 알립니다. 폴더 선택은 폴더 하나에서 최대 5,000개 항목을
  읽습니다. 128 KiB를 넘는 파일은 8 MiB까지 읽기 전용으로 열고, 긴 diff에는 생략했다고 표시합니다.
- 테마는 고대비를 포함해 세 가지입니다. 글자 대비가 WCAG 2.1 AA를 만족하는지 자동 테스트로
  확인합니다([`DESIGN.md`](DESIGN.md)).

## 빌드와 릴리스 채널

```sh
bash scripts/package-macos.sh
```

사용 중인 Mac의 아키텍처에 맞춰 `dist/Operon.app`을 빌드하고, 검증한 뒤 한 번에 교체합니다. 직전의 정상
빌드는 되돌릴 수 있도록 남겨 둡니다. `--universal`을 붙이면 Apple Silicon과 Intel에서 모두 실행되는 앱이
됩니다. 내려받는 앱은 변경을 반영할 때마다 CI가 이 방법으로 만듭니다
([릴리스 절차](CONTRIBUTING.ko.md#메인테이너용)). 번들은 ad-hoc 서명입니다. 다른 Mac에서 경고 없이 열리게
하려면 Apple Developer ID 인증서와 공증이 필요합니다.

### canary와 stable 전환

평소에 쓰는 빌드를 `/Applications/Operon Stable.app`에 둔 채 새 변경을 `dist/Operon.app`에서 시험할 수
있습니다.

```sh
bash scripts/operon-channel.sh status            # HEAD, 실행 중인 프로세스, 두 빌드를 표시
bash scripts/operon-channel.sh canary --build    # dist/Operon.app을 만들어 전환
bash scripts/operon-channel.sh stable            # stable로 복귀
bash scripts/operon-channel.sh stable --promote  # 검증한 canary를 새 stable로 승격
bash scripts/operon-channel.sh stable --rollback # 이전 stable로 되돌리기
```

세션은 `tmux`에서 동작하므로 전환하는 동안에도 멈추지 않습니다.

### 개발 빌드를 stable과 나란히 사용

canary와 stable은 번들 ID, 데이터 폴더, `tmux` 서버를 함께 쓰므로 한 번에 하나만 실행할 수 있습니다. 개발
빌드는 별도의 앱이라 둘 중 어느 쪽과도 나란히 띄울 수 있습니다.

| | Stable | 개발 |
| --- | --- | --- |
| 번들 | `Operon.app`(`local.operon`) | `Operon Dev.app`(`local.operon.dev`) |
| 데이터 | `~/Library/Application Support/com.local.operon/` | `~/Library/Application Support/com.local.operon-dev/` |
| `tmux` 서버 | 기본 서버 | `tmux -L operon-dev` |

```sh
bash scripts/operon-channel.sh dev --build   # dist/Operon Dev.app을 만들어 열기
bash scripts/package-macos.sh --dev          # 개발용 번들만 빌드
OPERON_CHANNEL=dev cargo run                 # 번들 없이 개발용 데이터로 실행
```

개발 빌드는 자체 프로젝트·세션·설정·페어링을 가진 빈 상태로 시작합니다. 훅을 켠 stable이 설치되어 있는
동안에는 공유 훅 설정을 바꾸지 않습니다. 그때도 개발 빌드 세션의 상태는 개발 빌드로 전달됩니다.

## 개인정보

- **Operon 자체**는 텔레메트리를 보내지 않고 계정도 필요 없습니다. 데이터는
  `~/Library/Application Support/com.local.operon/`에 저장합니다.
- **에이전트는 별도의 도구**이며 프로젝트 내용을 제공사에 보낼 수 있습니다. 시작하기 전에 각 에이전트의
  권한과 샌드박스 모드를 확인하세요.
- **Handoff 아카이브**에는 원본 대화가 그대로 들어가므로 민감한 프롬프트, 도구 출력, 코드가 포함될 수
  있습니다. 내 macOS 계정만 읽을 수 있고, 마지막으로 쓴 지 7일이 지나면 삭제합니다.
- **프로젝트 지식**은 Operon의 데이터 폴더에 저장하며, 자동 수집이 저장소에 쓰지 않습니다.
  직접 확인하고 반영을 누른 항목만 `AGENTS.md`(필요 시 `CLAUDE.md`에 `@AGENTS.md`로 연결) 또는
  `.operon/prompts/<이름>.md`에 기록합니다. 모델은 huggingface.co에서 한 번만 다운로드합니다.
  요약 대상으로 고른 대화는 요약하는 CLI의 제공사로 전송됩니다.
- **원격 접속**은 설정한 릴레이 URL에만 연결합니다. 릴레이에는 암호문과 라우팅용 해시만 전달되며, 내용은
  읽을 수 없습니다.

## 문서

| 문서 | 내용 |
| --- | --- |
| [사용자 매뉴얼](docs/MANUAL.ko.md) | 일상적인 사용법, 단축키, 설정, 데이터 위치, 문제 해결 |
| [iPhone 앱](ios/README.md) | 기능과 Xcode 설치 방법(일본어) |
| [릴레이](relay/README.md) | 직접 운영하는 릴레이의 배포와 운영 |
| [원격 프로토콜](docs/REMOTE_PROTOCOL.md) | 암호화와 메시지 형식 |
| [변경 이력](CHANGELOG.md) | 릴리스별 변경 사항 |

## 기여

Issue, Pull Request, 번역을 환영합니다. [CONTRIBUTING.ko.md](CONTRIBUTING.ko.md)와
[행동 강령](CODE_OF_CONDUCT.ko.md)을 참고하세요. 취약점은 [SECURITY.ko.md](SECURITY.ko.md)의 절차에 따라 비공개로
알려 주세요. 문서를 바꿀 때는 [README.md](README.md), [README.ko.md](README.ko.md),
[README.ja.md](README.ja.md)의 내용을 맞춰 주세요.

## 라이선스

[MIT License](LICENSE)로 공개합니다.

함께 들어 있는 서드파티 자산에는 각자의 라이선스가 적용됩니다
([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). `assets/agent-icons/`의 에이전트 아이콘은 각 권리자의
상표이며 MIT License의 **적용 대상이 아닙니다**. [Phosphor Icons](https://phosphoricons.com)에는
[MIT License](assets/fonts/LICENSE-PHOSPHOR.txt)가,
[Sarasa Gothic](https://github.com/be5invis/Sarasa-Gothic)에는
[SIL Open Font License 1.1](assets/fonts/LICENSE-SARASA.txt)이 적용됩니다.
[Symbols Nerd Font](https://github.com/ryanoasis/nerd-fonts)에는
[함께 제공되는 라이선스](assets/fonts/LICENSE-NERD-FONTS.txt)가 적용됩니다.
