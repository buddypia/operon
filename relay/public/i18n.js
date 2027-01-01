// The page's words in the three languages the Mac app speaks. A word the Mac
// also shows is the Mac's (src/i18n_tables.rs), so a person reads one name for
// one thing on both screens.

export const LANGUAGES = ["ja", "en", "ko"];

/** Message id -> [Japanese, English, Korean]. */
export const STRINGS = {
  notPaired: ["未接続", "Not paired", "연결 안 됨"],
  settings: ["設定", "Settings", "설정"],
  close: ["閉じる", "Close", "닫기"],
  pairHeading: ["Mac とペアリング", "Pair with your Mac", "Mac과 페어링"],
  pairText: [
    "Mac の Operon で「設定 › リモート接続」を開き、「モバイルからのリモート接続を有効にする」をオンにして「ペアリング QR を表示」を押します。QR コードをスマートフォンのカメラで読み取るか、下にペアリングリンクを貼り付けてください。",
    "In Operon on your Mac, open Settings › Remote access, turn on \"Enable remote access from mobile\" and press \"Show pairing QR\". Scan the QR code with your phone camera, or paste the pairing link below.",
    "Mac의 Operon에서 '설정 › 원격 접속'을 열고 '모바일 원격 접속 사용'을 켠 뒤 '페어링 QR 표시'를 누르세요. 휴대폰 카메라로 QR 코드를 스캔하거나 아래에 페어링 링크를 붙여 넣으세요.",
  ],
  pairLink: ["ペアリングリンク（#pair=…）", "Pairing link (#pair=…)", "페어링 링크(#pair=…)"],
  deviceName: ["端末名", "Device name", "기기 이름"],
  connectAndPair: ["接続してペアリング（E2EE）", "Connect and pair (E2EE)", "연결하고 페어링(E2EE)"],
  sessions: ["セッション", "Sessions", "세션"],
  terminal: ["ターミナル", "Terminal", "터미널"],
  refresh: ["更新", "Refresh", "새로고침"],
  approve: ["承認", "Approve", "승인"],
  deny: ["拒否", "Deny", "거부"],
  promptPlaceholder: ["エージェントに指示を送る…", "Send an instruction to the agent…", "에이전트에 지시 보내기…"],
  instruction: ["指示", "Instruction", "지시"],
  send: ["送信", "Send", "보내기"],
  readOnlyNote: [
    "Mac 側で「読み取り専用」モードが有効です。",
    "Read-only mode is on at your Mac.",
    "Mac에서 '읽기 전용' 모드가 켜져 있습니다.",
  ],
  chooseSession: [
    "セッション一覧からセッションを選んでください。",
    "Choose a session from the list.",
    "목록에서 세션을 선택해 주세요.",
  ],
  rawPlaceholder: ["ターミナルに送る文字…", "Text to send to the terminal…", "터미널에 보낼 텍스트…"],
  rawLabel: ["ターミナルに送る文字", "Text to send to the terminal", "터미널에 보낼 텍스트"],
  fullControlNote: [
    "任意のキーを送るには、Mac 側で操作権限を「フル操作」にしてください。",
    "To send any key, set Permission mode to Full control on your Mac.",
    "임의의 키를 보내려면 Mac에서 권한 모드를 '전체 제어'로 바꾸세요.",
  ],
  connectionAndSecurity: ["接続とセキュリティ", "Connection and security", "연결 및 보안"],
  enablePush: ["要対応の通知を有効にする", "Enable needs-you notifications", "확인 필요 알림 켜기"],
  signOut: ["サインアウト", "Sign out", "로그아웃"],
  forgetMac: ["ペアリング情報を削除", "Forget this Mac", "이 Mac 페어링 삭제"],
  replacePairingConfirm: [
    "すでに「{current}」とペアリングされています。「{next}」に切り替えますか？",
    "Already paired with \"{current}\". Replace pairing with \"{next}\"?",
    "이미 \"{current}\"와(과) 페어링되어 있습니다. \"{next}\"(으)로 교체할까요?",
  ],
  forgetQuestion: ["ペアリング情報を削除しますか？", "Forget this Mac?", "이 Mac 페어링을 삭제할까요?"],
  forgetDetail: [
    "この端末に保存されているホスト情報のみ削除します。再接続するには Mac の新しい QR コードを読み取ってください。",
    "Only what this device saved about the Mac is removed. To connect again, scan a new QR code from your Mac.",
    "이 기기에 저장된 호스트 정보만 삭제합니다. 다시 연결하려면 Mac에서 새 QR 코드를 스캔하세요.",
  ],
  remove: ["削除", "Forget", "삭제"],
  noOpenSessions: ["開いているセッションはありません。", "No open sessions.", "열린 세션이 없습니다."],
  workspace: ["ワークスペース", "Workspace", "작업 공간"],
  loading: ["読み込み中…", "Loading…", "불러오는 중…"],
  noOutput: ["まだ出力はありません。", "No output yet.", "아직 출력이 없습니다."],
  user: ["ユーザー", "User", "사용자"],
  assistant: ["アシスタント", "Assistant", "어시스턴트"],
  pairing: ["ペアリング中（E2EE）…", "Pairing (E2EE)…", "페어링 중(E2EE)…"],
  connecting: ["接続中（E2EE）…", "Connecting (E2EE)…", "연결 중(E2EE)…"],
  connected: ["E2EE 接続中", "E2EE connected", "E2EE 연결됨"],
  reconnecting: ["再接続中…", "Reconnecting…", "다시 연결 중…"],
  relayError: ["リレーでエラーが発生しました", "The relay reported an error", "릴레이에서 오류가 발생했습니다"],
  hostOffline: [
    "Mac がリレーに接続していません",
    "Your Mac is not connected to the relay",
    "Mac이 릴레이에 연결되어 있지 않습니다",
  ],
  e2eeFailed: ["E2EE の検証に失敗しました", "E2EE verification failed", "E2EE 검증에 실패했습니다"],
  revoked: [
    "Mac 側でこの端末の接続が取り消されました。新しい QR コードを読み取って、もう一度ペアリングしてください。",
    "Your Mac revoked this device. Scan a new QR code to pair again.",
    "Mac에서 이 기기의 연결을 취소했습니다. 새 QR 코드를 스캔해 다시 페어링하세요.",
  ],
  badPairLink: ["ペアリングリンクが正しくありません。", "The pairing link is not valid.", "페어링 링크가 올바르지 않습니다."],
  startFailed: [
    "Operon Remote を開始できませんでした。",
    "Could not start Operon Remote.",
    "Operon Remote를 시작하지 못했습니다.",
  ],
  pushUnavailable: [
    "このブラウザでは通知を使えません。",
    "Notifications are not available in this browser.",
    "이 브라우저에서는 알림을 사용할 수 없습니다.",
  ],
  noVapid: [
    "このリレーには VAPID 鍵が設定されていません。",
    "This relay has no VAPID keys.",
    "이 릴레이에는 VAPID 키가 설정되어 있지 않습니다.",
  ],
  pushDenied: ["通知が許可されていません。", "Notification permission was denied.", "알림 권한이 거부되었습니다."],
  pushOn: ["通知を有効にしました。", "Notifications are on.", "알림을 켰습니다."],
  pushFailed: [
    "通知を登録できませんでした（{status}）。",
    "Could not register notifications ({status}).",
    "알림을 등록하지 못했습니다({status}).",
  ],

  stateNeedsYou: ["要対応", "Needs you", "확인 필요"],
  stateRunning: ["実行中", "Running", "실행 중"],
  stateIdle: ["アイドル", "Idle", "유휴"],
  stateNotStarted: ["未開始", "Not started", "시작 전"],
  unread: ["未読", "Unread", "읽지 않음"],
  needsYouBanner: ["要対応のセッション: {n} 件", "Sessions that need you: {n}", "확인이 필요한 세션: {n}개"],
  contextUsed: ["コンテキスト {n}%", "Context {n}%", "컨텍스트 {n}%"],

  modeReadOnly: ["読み取り専用", "Read-only", "읽기 전용"],
  modeChat: ["対話と承認", "Chat & approve", "대화 및 승인"],
  modeFull: ["フル操作", "Full control", "전체 제어"],
  permissionMode: ["操作権限", "Permission mode", "권한 모드"],
  recoveredTerminal: ["復旧ターミナル", "Recovered terminal", "복구된 터미널"],
  customCli: ["カスタム CLI", "Custom CLI", "커스텀 CLI"],
  deviceId: ["端末 ID", "Device ID", "기기 ID"],
  allowHash: ["許可ハッシュ", "Allow hash", "허용 해시"],
  relayUrl: ["リレー URL", "Relay URL", "릴레이 URL"],
  channelId: ["チャンネル ID", "Channel ID", "채널 ID"],

  permissionDenied: [
    "Mac 側の操作権限では、この操作はできません。",
    "The permission mode on your Mac does not allow this.",
    "Mac의 권한 모드에서는 이 작업을 할 수 없습니다.",
  ],
  rateLimited: [
    "操作が多すぎます。少し待ってからやり直してください。",
    "Too many commands. Wait a moment and try again.",
    "명령이 너무 많습니다. 잠시 후 다시 시도해 주세요.",
  ],
  sessionNotFound: ["セッションが見つかりません。", "The session was not found.", "세션을 찾을 수 없습니다."],
  invalidInput: ["入力が空か、長すぎます。", "The input is empty or too long.", "입력이 비어 있거나 너무 깁니다."],
  commandRejected: ["コマンドが拒否されました。", "The command was rejected.", "명령이 거부되었습니다."],

  files: ["ファイル", "Files", "파일"],
  filterFiles: ["ファイルを絞り込む", "Filter files", "파일 필터"],
  search: ["検索", "Search", "검색"],
  cancel: ["キャンセル", "Cancel", "취소"],
  notConnected: ["Mac に接続していません。", "Not connected to your Mac.", "Mac에 연결되어 있지 않습니다."],
  noMatchingFiles: ["一致するファイルはありません。", "No matching files.", "일치하는 파일이 없습니다."],
  fileCount: ["{n} 件のファイル", "Files: {n}", "파일 {n}개"],
  filesCut: [
    "{n} 件を表示しています。残りは検索で絞り込んでください。",
    "Files shown: {n}. Search to narrow the rest.",
    "{n}개를 표시합니다. 나머지는 검색으로 좁혀 주세요.",
  ],
  loadingProgress: [
    "読み込み中… {received} / {total} ({percent}%)",
    "Loading… {received} / {total} ({percent}%)",
    "불러오는 중… {received} / {total} ({percent}%)",
  ],
  loadCancelled: ["読み込みをキャンセルしました。", "Loading was cancelled.", "불러오기를 취소했습니다."],
  previewCut: [
    "上限を超えたため、プレビューは途中までです。",
    "The preview stops at the size limit.",
    "크기 제한 때문에 미리보기는 일부만 표시됩니다.",
  ],
  preview: ["プレビュー", "Preview", "미리보기"],
  viewSource: ["ソースを表示", "View source", "소스 보기"],
  play: ["再生", "Play", "재생"],
  download: ["ダウンロード", "Download", "다운로드"],
  copyContents: ["内容をコピー", "Copy contents", "내용 복사"],
  copyPath: ["パスをコピー", "Copy path", "경로 복사"],
  contentsCopied: ["内容をコピーしました。", "Contents copied.", "내용을 복사했습니다."],
  pathCopied: ["パスをコピーしました。", "Path copied.", "경로를 복사했습니다."],
  clipboardDenied: [
    "クリップボードへの書き込みが許可されていません。",
    "Writing to the clipboard was not allowed.",
    "클립보드 쓰기 권한이 거부되었습니다.",
  ],
  htmlPreviewNote: [
    "スクリプトと外部への通信を止めた HTML プレビューです。",
    "HTML preview with scripts and external requests blocked.",
    "스크립트와 외부 요청을 차단한 HTML 미리보기입니다.",
  ],
  pdfNote: [
    "1 ページ目しか表示されないときは「PDF を開く」を使ってください。",
    "If only the first page shows, use \"Open PDF\".",
    "첫 페이지만 보이면 'PDF 열기'를 사용하세요.",
  ],
  openPdf: ["PDF を開く", "Open PDF", "PDF 열기"],
  binaryFile: [
    "バイナリファイルです（{type}、{size}）。",
    "Binary file ({type}, {size}).",
    "바이너리 파일입니다({type}, {size}).",
  ],
  kindVideo: ["動画", "Video", "동영상"],
  kindAudio: ["音声", "Audio", "오디오"],
  kindImage: ["画像", "Image", "이미지"],
  kindCode: ["コード", "Code", "코드"],
  kindFile: ["ファイル", "File", "파일"],
  fileForbidden: [
    "このファイルは表示できません（作業フォルダの外にあるか、認証情報を含むファイルです）。",
    "This file cannot be shown: it is outside the session folder or holds credentials.",
    "이 파일은 표시할 수 없습니다(작업 폴더 밖에 있거나 인증 정보가 담긴 파일입니다).",
  ],
  fileTooLarge: [
    "ファイルが大きすぎてプレビューできません。",
    "The file is too large to preview.",
    "파일이 너무 커서 미리 볼 수 없습니다.",
  ],
  fileNotFound: ["ファイルが見つかりません。", "The file was not found.", "파일을 찾을 수 없습니다."],
  fileFailed: ["ファイルを読み込めませんでした。", "Could not load the file.", "파일을 불러오지 못했습니다."],

  passwordEmpty: [
    "オーナーパスワードを入力してください。",
    "Enter your owner password.",
    "소유자 비밀번호를 입력하세요.",
  ],
  tooManyAttempts: [
    "試行回数が多すぎます。{n} 秒後にやり直してください。",
    "Too many attempts. Try again in {n} s.",
    "시도가 너무 많습니다. {n}초 후에 다시 시도하세요.",
  ],
  wrongPassword: ["パスワードが正しくありません。", "Wrong password.", "비밀번호가 올바르지 않습니다."],
  signInFailed: [
    "サインインできませんでした（{status}）。",
    "Sign in failed ({status}).",
    "로그인에 실패했습니다({status}).",
  ],
  signInNetwork: [
    "ネットワークエラーでサインインできませんでした。",
    "Network error while signing in.",
    "네트워크 오류로 로그인하지 못했습니다.",
  ],
};

// Japanese until a page chooses, as the Mac's tables are keyed by it.
let language = "ja";

/** The first of the reader's languages the page speaks, else Japanese. */
export function pickLanguage(preferred) {
  for (const tag of preferred || []) {
    const primary = String(tag).toLowerCase().split("-")[0];
    if (LANGUAGES.includes(primary)) return primary;
  }
  return "ja";
}

export function setLanguage(next) {
  language = pickLanguage([next]);
}

export function t(id, values = {}) {
  const text = STRINGS[id][LANGUAGES.indexOf(language)];
  return text.replace(/\{(\w+)\}/g, (all, name) => (name in values ? String(values[name]) : all));
}

/** Chooses the browser's language and writes it into the page's markup. */
export function translatePage(doc, preferred) {
  language = pickLanguage(preferred);
  doc.documentElement.lang = language;
  for (const el of doc.querySelectorAll("[data-i18n]")) {
    el.textContent = t(el.dataset.i18n);
  }
  for (const el of doc.querySelectorAll("[data-i18n-placeholder]")) {
    el.setAttribute("placeholder", t(el.dataset.i18nPlaceholder));
  }
  for (const el of doc.querySelectorAll("[data-i18n-label]")) {
    el.setAttribute("aria-label", t(el.dataset.i18nLabel));
  }
}

// The host words its refusals in English or in the Mac's own language, so a
// code the page knows is said in the reader's.
const ERROR_IDS = {
  PERMISSION_DENIED: "permissionDenied",
  RATE_LIMITED: "rateLimited",
  SESSION_NOT_FOUND: "sessionNotFound",
  INVALID_INPUT: "invalidInput",
  FORBIDDEN_PATH: "fileForbidden",
  FILE_TOO_LARGE: "fileTooLarge",
  NOT_FOUND: "fileNotFound",
};

export function errorText(code, message, fallbackId) {
  // For a file the host sends INVALID_INPUT for a folder or a bad offset too, and
  // names a failed read in the system's words.
  if (fallbackId === "fileFailed" && ["INVALID_INPUT", "EXECUTION_FAILED"].includes(code)) return t("fileFailed");
  if (Object.hasOwn(ERROR_IDS, code)) return t(ERROR_IDS[code]);
  return message || t(fallbackId);
}
