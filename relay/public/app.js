import {
  clearPairedHost,
  clientAllowHash,
  fromBase64Url,
  loadOrCreateDeviceIdentity,
  loadPairedHost,
  pairingGateHash,
  parsePairingUri,
  savePairedHost,
  startClientHandshake,
  toBase64Url,
} from "/crypto.js";
import { ConnectionWatch, closeEndsPairing, eventEndsPairing } from "/connection-watch.js";
import { errorText, t, translatePage } from "/i18n.js";
import {
  FileChunkAssembler,
  actionsForFileKind,
  classifyFileKind,
  fileKindLabel,
  formatBytes,
  tokenizeTerminalText,
} from "/terminal-files.js";

const $ = (id) => document.getElementById(id);

// The Mac's grouping and words for a session's state (SessionStatusKind).
const NEEDS_YOU = new Set(["waiting", "blocked", "failed", "lost"]);
const STATE_IDS = { idle: "stateIdle", "not-started": "stateNotStarted", "at-prompt": "stateIdle" };
const stateLabel = (token) => t(NEEDS_YOU.has(token) ? "stateNeedsYou" : STATE_IDS[token] || "stateRunning");
// Output nobody has read asks for its reader too, whatever the session does now.
const needsYou = (s) => s.unread || NEEDS_YOU.has(s.state);

const MODE_IDS = { read_only: "modeReadOnly", chat_and_approve: "modeChat", full_control: "modeFull" };
const modeLabel = (mode) => (MODE_IDS[mode] ? t(MODE_IDS[mode]) : mode);

// The Mac's names for the CLIs (agent_short_label).
const AGENT_NAMES = { codex: "Codex", claude: "Claude", gemini: "Antigravity", opencode: "OpenCode", grok: "Grok" };
const AGENT_IDS = { terminal: "terminal", "existing terminal": "recoveredTerminal", custom: "customCli" };
const agentLabel = (agent) => AGENT_NAMES[agent] || (AGENT_IDS[agent] ? t(AGENT_IDS[agent]) : agent);

// The host keeps the terminal's escape sequences; textContent would show them.
const plainText = (s) =>
  s
    .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, "")
    .replace(/\x1b\[[0-?]*[ -\/]*[@-~]/g, "")
    .replace(/\x1b[ -\/]*[0-~]/g, "")
    .replace(/[\x0e\x0f]/g, "");

const ui = {
  hostTitle: $("host-title"),
  statusDot: $("status-dot"),
  statusText: $("status-text"),
  modeBadge: $("mode-badge"),
  btnSettings: $("btn-settings"),
  viewUnpaired: $("view-unpaired"),
  viewConnected: $("view-connected"),
  pairForm: $("pair-form"),
  pairUriInput: $("pair-uri-input"),
  deviceNameInput: $("device-name-input"),
  pairError: $("pair-error"),
  tabSessions: $("tab-sessions"),
  tabTerminal: $("tab-terminal"),
  btnRefresh: $("btn-refresh"),
  panelSessions: $("panel-sessions"),
  panelTerminal: $("panel-terminal"),
  attentionBanner: $("attention-banner"),
  sessionList: $("session-list"),
  detailCard: $("detail-card"),
  detailName: $("detail-name"),
  detailMeta: $("detail-meta"),
  detailPreview: $("detail-preview"),
  detailTail: $("detail-tail"),
  btnOpenFiles: $("btn-open-files"),
  btnOpenTerm: $("btn-open-term"),
  controlActions: $("control-actions"),
  quickActions: $("quick-actions"),
  promptForm: $("prompt-form"),
  promptInput: $("prompt-input"),
  commandError: $("command-error"),
  readonlyNote: $("readonly-note"),
  termSessionLabel: $("term-session-label"),
  liveTerminal: $("live-terminal"),
  fullControlBar: $("full-control-bar"),
  rawForm: $("raw-form"),
  rawInput: $("raw-input"),
  termModeNote: $("term-mode-note"),
  modalSettings: $("modal-settings"),
  btnCloseSettings: $("btn-close-settings"),
  settingsInfo: $("settings-info"),
  btnEnablePush: $("btn-enable-push"),
  btnLogout: $("btn-logout"),
  btnForgetHost: $("btn-forget-host"),
  forgetQuestion: $("forget-question"),
  btnForgetCancel: $("btn-forget-cancel"),
  btnForgetConfirm: $("btn-forget-confirm"),
  settingsStatus: $("settings-status"),
  modalFiles: $("modal-files"),
  filesSessionLabel: $("files-session-label"),
  btnCloseFiles: $("btn-close-files"),
  filesSearchForm: $("files-search-form"),
  filesSearchInput: $("files-search-input"),
  filesStatus: $("files-status"),
  filesError: $("files-error"),
  filesList: $("files-list"),
  modalFilePreview: $("modal-file-preview"),
  filePreviewKind: $("file-preview-kind"),
  filePreviewName: $("file-preview-name"),
  filePreviewPath: $("file-preview-path"),
  btnCloseFilePreview: $("btn-close-file-preview"),
  filePreviewActions: $("file-preview-actions"),
  filePreviewProgressBox: $("file-preview-progress-box"),
  filePreviewProgressText: $("file-preview-progress-text"),
  filePreviewProgressFill: $("file-preview-progress-fill"),
  btnCancelFileLoad: $("btn-cancel-file-load"),
  filePreviewStatus: $("file-preview-status"),
  filePreviewError: $("file-preview-error"),
  filePreviewStage: $("file-preview-stage"),
};

const state = {
  identity: null,
  host: null,
  ws: null,
  session: null,
  handshake: null,
  permissionMode: "read_only",
  projects: [],
  sessions: [],
  selectedSessionId: null,
  subscribedSessionId: null,
  pendingTerminalOutput: null,
  lastLiveTerminalText: "",
  activeFilesRequestId: null,
  filesSearchTimer: null,
  activeFileLoad: null,
  activeBlobUrls: new Set(),
  reqCounter: 0,
  sendChain: Promise.resolve(),
  recvChain: Promise.resolve(),
  reconnectTimer: null,
  watch: null,
  destroyed: false,
};

function nextReqId() {
  state.reqCounter += 1;
  return `m-${state.reqCounter}`;
}

function setStatus(kind, text) {
  ui.statusDot.dataset.state = kind;
  ui.statusText.textContent = text;
}

function stripPairFragmentIfPresent() {
  const href = location.href;
  const hash = location.hash;
  if (hash && hash.startsWith("#pair=")) {
    history.replaceState(null, "", location.pathname + location.search);
    return href;
  }
  return null;
}

function registerBlobUrl(blob) {
  const url = URL.createObjectURL(blob);
  state.activeBlobUrls.add(url);
  return url;
}

function revokeAllBlobUrls() {
  for (const url of state.activeBlobUrls) {
    URL.revokeObjectURL(url);
  }
  state.activeBlobUrls.clear();
}

function clearFilePreviewStage() {
  for (const media of ui.filePreviewStage.querySelectorAll("video, audio")) {
    try {
      media.pause();
      media.removeAttribute("src");
      media.load();
    } catch {
      // ignore cleanup failures
    }
  }
  ui.filePreviewStage.textContent = "";
  revokeAllBlobUrls();
}

function closeFilePreviewModal() {
  if (state.activeFileLoad) {
    state.activeFileLoad.cancelled = true;
    state.activeFileLoad.loading = false;
    state.activeFileLoad.activeRequestId = null;
    state.activeFileLoad = null;
  }
  clearFilePreviewStage();
  ui.filePreviewActions.textContent = "";
  ui.filePreviewProgressBox.classList.add("hidden");
  ui.filePreviewProgressFill.style.width = "0%";
  ui.filePreviewError.classList.add("hidden");
  ui.filePreviewError.textContent = "";
  ui.filePreviewStatus.classList.add("hidden");
  ui.filePreviewStatus.textContent = "";
  ui.modalFilePreview.classList.add("hidden");
}

function closeFilesModal() {
  if (state.filesSearchTimer) {
    clearTimeout(state.filesSearchTimer);
    state.filesSearchTimer = null;
  }
  state.activeFilesRequestId = null;
  ui.filesList.textContent = "";
  ui.filesError.classList.add("hidden");
  ui.filesError.textContent = "";
  ui.filesStatus.classList.add("hidden");
  ui.filesStatus.textContent = "";
  ui.modalFiles.classList.add("hidden");
}

function showUnpaired(errorMsg = "") {
  closeFilePreviewModal();
  closeFilesModal();
  state.lastLiveTerminalText = "";
  ui.viewUnpaired.classList.remove("hidden");
  ui.viewConnected.classList.add("hidden");
  if (errorMsg) {
    ui.pairError.textContent = errorMsg;
    ui.pairError.classList.remove("hidden");
  } else {
    ui.pairError.classList.add("hidden");
  }
}

function showConnected() {
  ui.viewUnpaired.classList.add("hidden");
  ui.viewConnected.classList.remove("hidden");
}

// What asks something of the Mac when it is pressed.
const ASKS_THE_MAC =
  "#btn-refresh, #btn-open-files, #control-actions button, #full-control-bar button, .terminal-file-link";

const macIsThere = () => Boolean(state.session) && state.ws?.readyState === WebSocket.OPEN;

function updateModeControls() {
  const mode = state.permissionMode;
  ui.modeBadge.textContent = modeLabel(mode);

  // While the page connects again nothing pressed here would arrive, so nothing
  // can be pressed (the iPhone app's rule). What was typed stays in its field.
  const away = !macIsThere();
  for (const button of document.querySelectorAll(ASKS_THE_MAC)) button.disabled = away;

  const canChat = mode === "chat_and_approve" || mode === "full_control";
  ui.controlActions.classList.toggle("hidden", !canChat);
  ui.readonlyNote.classList.toggle("hidden", canChat);

  const canRaw = mode === "full_control";
  ui.fullControlBar.classList.toggle("hidden", !canRaw);
  ui.termModeNote.classList.toggle("hidden", canRaw);
}

function projectNameById(projectId) {
  const found = state.projects.find((p) => p.id === projectId);
  return found ? found.name : t("workspace");
}

function renderSessions() {
  ui.sessionList.textContent = "";
  const waiting = state.sessions.filter(needsYou);
  if (waiting.length > 0) {
    ui.attentionBanner.textContent = t("needsYouBanner", { n: waiting.length });
    ui.attentionBanner.classList.remove("hidden");
  } else {
    ui.attentionBanner.classList.add("hidden");
  }

  const prevSelected = state.selectedSessionId;
  const selectedEnded = Boolean(prevSelected && !state.sessions.some((s) => s.id === prevSelected));
  if (selectedEnded) {
    closeFilePreviewModal();
    closeFilesModal();
    state.pendingTerminalOutput = null;
    state.lastLiveTerminalText = "";
    ui.liveTerminal.textContent = "";
    // Emptied so the next snapshot asks for the newly selected session's detail.
    ui.detailTail.textContent = "";
    ui.detailPreview.textContent = "";
    ui.detailPreview.classList.add("hidden");
    ui.termSessionLabel.textContent = t("chooseSession");
    if (!ui.panelTerminal.classList.contains("hidden")) {
      void showSessionsTab();
    }
  }

  if (state.sessions.length === 0) {
    closeFilePreviewModal();
    closeFilesModal();
    state.selectedSessionId = null;
    const empty = document.createElement("p");
    empty.className = "muted";
    empty.textContent = t("noOpenSessions");
    ui.sessionList.appendChild(empty);
    ui.detailCard.classList.add("hidden");
    return;
  }

  // Before the rows, so that the one picked here is drawn as selected.
  if (!state.selectedSessionId || !state.sessions.some((s) => s.id === state.selectedSessionId)) {
    state.selectedSessionId = (waiting[0] || state.sessions[0]).id;
  }
  for (const s of state.sessions) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `session-card${s.id === state.selectedSessionId ? " selected" : ""}`;

    const left = document.createElement("div");
    const title = document.createElement("div");
    title.className = "session-card-title";
    title.textContent = s.name;
    if (s.unread) {
      const dot = document.createElement("span");
      dot.className = "unread-dot";
      dot.setAttribute("role", "img");
      dot.setAttribute("aria-label", t("unread"));
      title.prepend(dot);
    }
    const meta = document.createElement("div");
    meta.className = "session-card-meta";
    const pct = typeof s.context_percent === "number" ? ` · ${t("contextUsed", { n: s.context_percent })}` : "";
    meta.textContent = `${projectNameById(s.project_id)} · ${agentLabel(s.agent)}${s.branch ? ` (${s.branch})` : ""}${pct}`;
    left.append(title, meta);

    const pill = document.createElement("span");
    pill.className = "state-pill";
    pill.dataset.state = s.state;
    pill.textContent = stateLabel(s.state);

    btn.append(left, pill);
    btn.addEventListener("click", () => selectSession(s.id));
    ui.sessionList.appendChild(btn);
  }

  const active = state.sessions.find((s) => s.id === state.selectedSessionId);
  if (active) {
    ui.detailCard.classList.remove("hidden");
    ui.detailName.textContent = active.name;
    ui.detailMeta.textContent = `${agentLabel(active.agent)} · ${stateLabel(active.state)}${active.branch ? ` · ${active.branch}` : ""}`;
    ui.termSessionLabel.textContent = `${active.name} (${agentLabel(active.agent)})`;
  }
}

function sendEncryptedCommand(cmd) {
  if (!macIsThere()) return Promise.resolve();
  const ws = state.ws;
  const session = state.session;
  const run = async () => {
    if (state.ws !== ws || state.session !== session || !macIsThere()) return;
    const env = await session.encryptJson(cmd);
    if (state.ws === ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(env));
    }
  };
  const next = state.sendChain.then(run, run);
  state.sendChain = next.catch(() => {});
  return next;
}

function hasSelectionIn(el) {
  const sel = window.getSelection?.();
  if (!sel || sel.isCollapsed) return false;
  return Boolean(
    (sel.anchorNode && el.contains(sel.anchorNode)) ||
      (sel.focusNode && el.contains(sel.focusNode))
  );
}

function renderLinkifiedTerminal(container, text) {
  container.textContent = "";
  const tokens = tokenizeTerminalText(text);
  if (tokens.length === 0) return;

  const frag = document.createDocumentFragment();
  for (const tok of tokens) {
    if (tok.type === "url") {
      const a = document.createElement("a");
      a.className = "terminal-url-link";
      a.href = tok.href;
      a.target = "_blank";
      a.rel = "noopener noreferrer";
      a.textContent = tok.raw;
      frag.appendChild(a);
    } else if (tok.type === "file") {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "terminal-file-link";
      btn.textContent = tok.raw;
      btn.dataset.filePath = tok.path;
      if (tok.line) btn.dataset.fileLine = String(tok.line);
      btn.dataset.fileKind = tok.fileKind;
      // Output held back during a selection can be drawn after the Mac has gone.
      btn.disabled = !macIsThere();
      btn.addEventListener("click", (e) => {
        if (hasSelectionIn(container)) return;
        e.preventDefault();
        e.stopPropagation();
        void openFileActionModal({
          path: tok.path,
          line: tok.line,
          fileKind: tok.fileKind,
        });
      });
      frag.appendChild(btn);
    } else {
      frag.appendChild(document.createTextNode(tok.raw));
    }
  }
  container.appendChild(frag);
}

function flushPendingTerminalOutput() {
  if (state.pendingTerminalOutput === null) return;
  if (hasSelectionIn(ui.liveTerminal)) return;
  state.lastLiveTerminalText = state.pendingTerminalOutput;
  renderLinkifiedTerminal(ui.liveTerminal, state.pendingTerminalOutput);
  state.pendingTerminalOutput = null;
}

async function selectSession(sessionId) {
  hideCommandError();
  if (state.selectedSessionId !== sessionId) {
    closeFilePreviewModal();
    closeFilesModal();
  }
  state.selectedSessionId = sessionId;
  state.pendingTerminalOutput = null;
  state.lastLiveTerminalText = "";
  renderSessions();
  ui.detailPreview.classList.add("hidden");
  ui.detailPreview.textContent = "";
  ui.detailTail.textContent = t("loading");
  await sendEncryptedCommand({
    type: "get_session_detail",
    request_id: nextReqId(),
    session_id: sessionId,
    tail_lines: 120,
  });
  if (!ui.panelTerminal.classList.contains("hidden")) {
    await subscribeTerminal(sessionId);
  }
}

function hideCommandError() {
  ui.commandError.classList.add("hidden");
  ui.commandError.textContent = "";
}

function selectTab(tab) {
  hideCommandError();
  for (const [button, panel] of [
    [ui.tabSessions, ui.panelSessions],
    [ui.tabTerminal, ui.panelTerminal],
  ]) {
    button.classList.toggle("active", button === tab);
    button.setAttribute("aria-selected", String(button === tab));
    panel.classList.toggle("hidden", button !== tab);
  }
}

async function showSessionsTab() {
  selectTab(ui.tabSessions);
  if (state.subscribedSessionId) {
    const sid = state.subscribedSessionId;
    state.subscribedSessionId = null;
    await sendEncryptedCommand({ type: "unsubscribe_terminal", request_id: nextReqId(), session_id: sid });
  }
}

async function subscribeTerminal(sessionId) {
  if (state.subscribedSessionId && state.subscribedSessionId !== sessionId) {
    await sendEncryptedCommand({
      type: "unsubscribe_terminal",
      request_id: nextReqId(),
      session_id: state.subscribedSessionId,
    });
  }
  state.subscribedSessionId = sessionId;
  await sendEncryptedCommand({
    type: "subscribe_terminal",
    request_id: nextReqId(),
    session_id: sessionId,
  });
}

async function openFilesModal() {
  if (!state.selectedSessionId) return;
  const active = state.sessions.find((s) => s.id === state.selectedSessionId);
  ui.filesSessionLabel.textContent = active ? `${active.name} (${agentLabel(active.agent)})` : "";
  ui.filesSearchInput.value = "";
  ui.filesList.textContent = "";
  ui.filesError.classList.add("hidden");
  ui.modalFiles.classList.remove("hidden");
  await requestSessionFiles("");
}

async function requestSessionFiles(query) {
  if (!state.selectedSessionId) return;
  if (!state.ws || state.ws.readyState !== WebSocket.OPEN || !state.session) {
    ui.filesStatus.classList.add("hidden");
    ui.filesError.textContent = t("notConnected");
    ui.filesError.classList.remove("hidden");
    return;
  }
  const reqId = nextReqId();
  state.activeFilesRequestId = reqId;
  ui.filesError.classList.add("hidden");
  ui.filesStatus.textContent = t("loading");
  ui.filesStatus.classList.remove("hidden");
  const trimmed = String(query || "").trim();
  const cmd = {
    type: "list_session_files",
    request_id: reqId,
    session_id: state.selectedSessionId,
  };
  if (trimmed) cmd.query = trimmed;
  await sendEncryptedCommand(cmd);
}

function renderSessionFiles(files, truncated) {
  ui.filesList.textContent = "";
  const list = Array.isArray(files) ? files : [];
  if (list.length === 0) {
    ui.filesStatus.textContent = t("noMatchingFiles");
    ui.filesStatus.classList.remove("hidden");
    return;
  }
  ui.filesStatus.textContent = t(truncated ? "filesCut" : "fileCount", { n: list.length });
  ui.filesStatus.classList.remove("hidden");

  const frag = document.createDocumentFragment();
  for (const entry of list) {
    const kind = classifyFileKind(entry.path, entry.file_kind);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "file-row";

    const main = document.createElement("div");
    main.className = "file-row-main";
    const pill = document.createElement("span");
    pill.className = "file-kind-pill";
    pill.textContent = fileKindLabel(kind);
    const pathEl = document.createElement("span");
    pathEl.className = "file-row-path";
    pathEl.textContent = entry.path;
    main.append(pill, pathEl);

    const sizeEl = document.createElement("span");
    sizeEl.className = "file-row-size";
    sizeEl.textContent = typeof entry.size_bytes === "number" ? formatBytes(entry.size_bytes) : "";

    btn.append(main, sizeEl);
    btn.addEventListener("click", () => {
      void openFileActionModal({ path: entry.path, fileKind: kind });
    });
    frag.appendChild(btn);
  }
  ui.filesList.appendChild(frag);
}

function triggerBlobDownload(load) {
  if (!load?.loaded) return;
  if (!load.blobUrl) {
    const blob = new Blob([load.loaded.bytes], {
      type: load.loaded.mimeType || "application/octet-stream",
    });
    load.blobUrl = registerBlobUrl(blob);
  }
  const a = document.createElement("a");
  a.href = load.blobUrl;
  a.download = load.loaded.name || "file";
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  a.remove();
}

function renderCodePreview(text, highlightLine) {
  const pre = document.createElement("pre");
  pre.className = "preview-code";
  const code = document.createElement("code");
  const content = text ?? "";
  const lines = content.split("\n");
  if (highlightLine && highlightLine >= 1 && highlightLine <= lines.length && lines.length <= 5000) {
    let targetEl = null;
    const frag = document.createDocumentFragment();
    for (let idx = 0; idx < lines.length; idx += 1) {
      const lineEl = document.createElement("span");
      lineEl.className = idx + 1 === highlightLine ? "code-line highlight" : "code-line";
      lineEl.textContent = idx < lines.length - 1 ? `${lines[idx]}\n` : lines[idx];
      if (idx + 1 === highlightLine) targetEl = lineEl;
      frag.appendChild(lineEl);
    }
    code.appendChild(frag);
    pre.appendChild(code);
    ui.filePreviewStage.appendChild(pre);
    if (targetEl) {
      requestAnimationFrame(() => targetEl.scrollIntoView({ block: "center" }));
    }
  } else {
    code.textContent = content;
    pre.appendChild(code);
    ui.filePreviewStage.appendChild(pre);
  }
}

function renderFileActionMenu(load) {
  ui.filePreviewActions.textContent = "";
  const actions = actionsForFileKind(load.fileKind);
  for (const act of actions) {
    const btn = document.createElement("button");
    btn.type = "button";
    const isActiveMode =
      (act.id === "preview_render" || act.id === "preview_source") && load.mode === act.id;
    btn.className = isActiveMode ? "btn-secondary btn-compact selected" : "btn-secondary btn-compact";
    if (act.id === "preview_render" || act.id === "preview_source") {
      btn.setAttribute("aria-pressed", String(isActiveMode));
    }
    btn.textContent = act.label;

    if ((act.id === "copy_text" || act.id === "download") && !load.loaded && load.loading) {
      btn.disabled = act.id === "copy_text";
    }

    btn.addEventListener("click", async () => {
      if (act.id === "preview_render" || act.id === "preview_source") {
        load.mode = act.id;
        renderFileActionMenu(load);
        if (load.loaded) {
          renderFilePreview(load);
        } else if (!load.loading) {
          await restartFileChunkLoad(load);
        }
      } else if (act.id === "download") {
        if (load.loaded) {
          triggerBlobDownload(load);
        } else {
          load.pendingDownload = true;
          if (!load.loading) {
            await restartFileChunkLoad(load);
          }
        }
      } else if (act.id === "copy_text") {
        if (load.loaded?.text != null && navigator.clipboard?.writeText) {
          try {
            await navigator.clipboard.writeText(load.loaded.text);
            ui.filePreviewStatus.textContent = t("contentsCopied");
            ui.filePreviewStatus.classList.remove("hidden");
          } catch {
            ui.filePreviewError.textContent = t("clipboardDenied");
            ui.filePreviewError.classList.remove("hidden");
          }
        }
      } else if (act.id === "copy_path") {
        const textToCopy = load.line ? `${load.path}:${load.line}` : load.path;
        if (navigator.clipboard?.writeText) {
          try {
            await navigator.clipboard.writeText(textToCopy);
            ui.filePreviewStatus.textContent = t("pathCopied");
            ui.filePreviewStatus.classList.remove("hidden");
          } catch {
            ui.filePreviewError.textContent = t("clipboardDenied");
            ui.filePreviewError.classList.remove("hidden");
          }
        }
      }
    });
    ui.filePreviewActions.appendChild(btn);
  }
}

function renderFilePreview(load) {
  for (const media of ui.filePreviewStage.querySelectorAll("video, audio")) {
    try {
      media.pause();
      media.removeAttribute("src");
      media.load();
    } catch {
      // ignore cleanup failures
    }
  }
  ui.filePreviewStage.textContent = "";
  const loaded = load.loaded;
  if (!loaded) return;

  if (load.fileKind === "html") {
    const htmlText = loaded.text ?? new TextDecoder().decode(loaded.bytes);
    if (load.mode === "preview_source") {
      renderCodePreview(htmlText, load.line);
      return;
    }
    const note = document.createElement("p");
    note.className = "muted";
    note.textContent = t("htmlPreviewNote");
    const iframe = document.createElement("iframe");
    iframe.className = "preview-iframe";
    iframe.setAttribute("sandbox", "");
    iframe.setAttribute("referrerpolicy", "no-referrer");
    iframe.title = loaded.name;
    iframe.srcdoc = htmlText;
    ui.filePreviewStage.append(note, iframe);
    return;
  }

  if (load.fileKind === "video") {
    const video = document.createElement("video");
    video.className = "preview-video";
    video.controls = true;
    video.playsInline = true;
    video.preload = "metadata";
    video.src = load.blobUrl;
    ui.filePreviewStage.appendChild(video);
    return;
  }

  if (load.fileKind === "audio") {
    const audio = document.createElement("audio");
    audio.className = "preview-audio";
    audio.controls = true;
    audio.preload = "metadata";
    audio.src = load.blobUrl;
    ui.filePreviewStage.appendChild(audio);
    return;
  }

  if (load.fileKind === "image") {
    const img = document.createElement("img");
    img.className = "preview-image";
    img.alt = loaded.name;
    img.src = load.blobUrl;
    ui.filePreviewStage.appendChild(img);
    return;
  }

  if (load.fileKind === "pdf") {
    const fallback = document.createElement("div");
    fallback.className = "preview-fallback-box";
    const note = document.createElement("p");
    note.className = "muted";
    note.textContent = t("pdfNote");
    const link = document.createElement("a");
    link.className = "btn-secondary preview-fallback-link";
    link.href = load.blobUrl;
    link.download = loaded.name || "document.pdf";
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.textContent = t("openPdf");
    fallback.append(note, link);

    const iframe = document.createElement("iframe");
    iframe.className = "preview-iframe";
    iframe.setAttribute("sandbox", "allow-same-origin");
    iframe.setAttribute("referrerpolicy", "no-referrer");
    iframe.title = loaded.name;
    iframe.src = load.blobUrl;
    ui.filePreviewStage.append(iframe, fallback);
    return;
  }

  if (load.fileKind === "markdown" || load.fileKind === "code" || loaded.isText) {
    renderCodePreview(loaded.text ?? "", load.line);
    return;
  }

  const box = document.createElement("div");
  box.className = "preview-fallback-box";
  const info = document.createElement("p");
  info.className = "muted";
  info.textContent = t("binaryFile", {
    type: loaded.mimeType || "application/octet-stream",
    size: formatBytes(loaded.totalBytes),
  });
  const dlBtn = document.createElement("button");
  dlBtn.type = "button";
  dlBtn.className = "btn-primary preview-fallback-link";
  dlBtn.textContent = t("download");
  dlBtn.addEventListener("click", () => triggerBlobDownload(load));
  box.append(info, dlBtn);
  ui.filePreviewStage.appendChild(box);
}

async function requestNextFileChunk(load, offset) {
  if (load.cancelled || state.activeFileLoad !== load) return;
  if (!state.ws || state.ws.readyState !== WebSocket.OPEN || !state.session) {
    load.loading = false;
    load.activeRequestId = null;
    ui.filePreviewProgressBox.classList.add("hidden");
    ui.filePreviewError.textContent = t("notConnected");
    ui.filePreviewError.classList.remove("hidden");
    renderFileActionMenu(load);
    return;
  }
  const reqId = nextReqId();
  load.activeRequestId = reqId;
  await sendEncryptedCommand({
    type: "read_remote_file",
    request_id: reqId,
    session_id: load.sessionId,
    path: load.path,
    offset,
  });
}

async function restartFileChunkLoad(load) {
  clearFilePreviewStage();
  load.cancelled = false;
  load.loading = true;
  load.loaded = null;
  load.blobUrl = null;
  load.assembler = new FileChunkAssembler({
    path: load.path,
    name: load.path.split("/").pop() || load.path,
    fileKind: load.fileKind,
  });
  ui.filePreviewError.classList.add("hidden");
  ui.filePreviewStatus.classList.add("hidden");
  ui.filePreviewProgressFill.style.width = "0%";
  ui.filePreviewProgressText.textContent = t("loading");
  ui.filePreviewProgressBox.classList.remove("hidden");
  renderFileActionMenu(load);
  await requestNextFileChunk(load, 0);
}

async function openFileActionModal({ path, line = null, fileKind = null }) {
  if (!state.selectedSessionId) return;
  if (state.activeFileLoad) {
    state.activeFileLoad.cancelled = true;
    state.activeFileLoad.loading = false;
    state.activeFileLoad.activeRequestId = null;
  }
  clearFilePreviewStage();

  const kind = classifyFileKind(path, fileKind);
  const baseName = path.split("/").pop() || path;
  ui.filePreviewKind.textContent = fileKindLabel(kind);
  ui.filePreviewName.textContent = baseName;
  ui.filePreviewPath.textContent = line ? `${path}:${line}` : path;

  const load = {
    sessionId: state.selectedSessionId,
    path,
    line,
    fileKind: kind,
    mode: "preview_render",
    assembler: new FileChunkAssembler({ path, name: baseName, fileKind: kind }),
    activeRequestId: null,
    cancelled: false,
    loading: true,
    loaded: null,
    blobUrl: null,
    pendingDownload: false,
  };
  state.activeFileLoad = load;

  ui.filePreviewError.classList.add("hidden");
  ui.filePreviewError.textContent = "";
  ui.filePreviewStatus.classList.add("hidden");
  ui.filePreviewStatus.textContent = "";
  ui.filePreviewProgressFill.style.width = "0%";
  ui.filePreviewProgressText.textContent = t("loading");
  ui.filePreviewProgressBox.classList.remove("hidden");
  renderFileActionMenu(load);
  ui.modalFilePreview.classList.remove("hidden");

  await requestNextFileChunk(load, 0);
}

async function handleRemoteEvent(ev) {
  switch (ev.type) {
    case "welcome": {
      if (state.host) {
        state.host.hostId = ev.host_id;
        state.host.hostName = ev.host_name;
        await savePairedHost(state.host);
      }
      ui.hostTitle.textContent = ev.host_name || "Operon";
      state.permissionMode = ev.permission_mode;
      updateModeControls();
      setStatus("online", t("connected"));
      showConnected();
      renderSettingsInfo();
      // The Mac forgets who was reading a terminal when the connection ends.
      if (state.subscribedSessionId) await subscribeTerminal(state.subscribedSessionId);
      break;
    }
    case "snapshot": {
      state.permissionMode = ev.permission_mode;
      state.projects = ev.projects || [];
      // A tab closed on the Mac is archived; the Mac no longer shows it either.
      state.sessions = (ev.sessions || []).filter((s) => !s.archived);
      updateModeControls();
      renderSessions();
      // A request the lost connection took with it still says it is loading.
      if (state.selectedSessionId && ["", t("loading")].includes(ui.detailTail.textContent)) {
        await sendEncryptedCommand({
          type: "get_session_detail",
          request_id: nextReqId(),
          session_id: state.selectedSessionId,
          tail_lines: 120,
        });
      }
      break;
    }
    case "session_detail": {
      if (ev.session_id !== state.selectedSessionId) break;
      const parts = [];
      if (ev.preview?.user) parts.push(`${t("user")}: ${plainText(ev.preview.user)}`);
      if (ev.preview?.assistant) parts.push(`${t("assistant")}: ${plainText(ev.preview.assistant)}`);
      if (parts.length > 0) {
        ui.detailPreview.textContent = parts.join("\n\n");
        ui.detailPreview.classList.remove("hidden");
      } else {
        ui.detailPreview.classList.add("hidden");
      }
      renderLinkifiedTerminal(ui.detailTail, plainText(ev.tail || "") || t("noOutput"));
      break;
    }
    case "terminal_frame": {
      if (ev.session_id === state.selectedSessionId) {
        const next = plainText(ev.output || "");
        if (hasSelectionIn(ui.liveTerminal)) {
          state.pendingTerminalOutput = next;
        } else if (next !== state.lastLiveTerminalText || state.pendingTerminalOutput !== null) {
          state.pendingTerminalOutput = null;
          state.lastLiveTerminalText = next;
          renderLinkifiedTerminal(ui.liveTerminal, next);
        }
      }
      break;
    }
    case "session_files": {
      if (ev.session_id !== state.selectedSessionId) break;
      if (state.activeFilesRequestId && ev.request_id !== state.activeFilesRequestId) break;
      state.activeFilesRequestId = null;
      renderSessionFiles(ev.files, Boolean(ev.truncated));
      break;
    }
    case "remote_file_chunk": {
      const load = state.activeFileLoad;
      if (
        !load ||
        load.cancelled ||
        ev.session_id !== load.sessionId ||
        ev.request_id !== load.activeRequestId
      ) {
        break;
      }
      const prevKind = load.fileKind;
      const progress = load.assembler.pushChunk(ev);
      load.path = load.assembler.path || load.path;
      load.fileKind = load.assembler.fileKind;
      ui.filePreviewKind.textContent = fileKindLabel(load.fileKind);
      ui.filePreviewName.textContent = load.assembler.name || load.path.split("/").pop() || load.path;
      ui.filePreviewPath.textContent = load.line ? `${load.path}:${load.line}` : load.path;
      if (load.fileKind !== prevKind) {
        renderFileActionMenu(load);
      }

      const pct = Math.round(progress.progressRatio * 100);
      ui.filePreviewProgressFill.style.width = `${pct}%`;
      ui.filePreviewProgressText.textContent = t("loadingProgress", {
        received: formatBytes(progress.receivedBytes),
        total: formatBytes(progress.totalBytes),
        percent: pct,
      });

      if (!progress.done && ev.next_offset !== null && ev.next_offset !== undefined) {
        await requestNextFileChunk(load, ev.next_offset);
      } else {
        load.loading = false;
        load.activeRequestId = null;
        load.loaded = load.assembler.finalize();
        ui.filePreviewProgressBox.classList.add("hidden");
        if (load.loaded.truncated) {
          ui.filePreviewStatus.textContent = t("previewCut");
          ui.filePreviewStatus.classList.remove("hidden");
        }
        if (
          load.fileKind === "video" ||
          load.fileKind === "audio" ||
          load.fileKind === "image" ||
          load.fileKind === "pdf" ||
          load.fileKind === "other" ||
          load.pendingDownload
        ) {
          const blob = new Blob([load.loaded.bytes], {
            type: load.loaded.mimeType || "application/octet-stream",
          });
          load.blobUrl = registerBlobUrl(blob);
        }
        renderFileActionMenu(load);
        renderFilePreview(load);
        if (load.pendingDownload) {
          load.pendingDownload = false;
          triggerBlobDownload(load);
        }
      }
      break;
    }
    case "command_result": {
      if (ev.ok) {
        hideCommandError();
      } else {
        if (ev.request_id && state.activeFileLoad?.activeRequestId === ev.request_id) {
          const load = state.activeFileLoad;
          load.loading = false;
          load.activeRequestId = null;
          load.pendingDownload = false;
          ui.filePreviewProgressBox.classList.add("hidden");
          ui.filePreviewError.textContent = errorText(ev.code, ev.message, "fileFailed");
          ui.filePreviewError.classList.remove("hidden");
          renderFileActionMenu(load);
        } else if (ev.request_id && state.activeFilesRequestId === ev.request_id) {
          state.activeFilesRequestId = null;
          ui.filesStatus.classList.add("hidden");
          ui.filesError.textContent = errorText(ev.code, ev.message, "fileFailed");
          ui.filesError.classList.remove("hidden");
        } else {
          ui.commandError.textContent = errorText(ev.code, ev.message, "commandRejected");
          ui.commandError.classList.remove("hidden");
        }
      }
      break;
    }
    case "revoked": {
      // Other reasons only close this connection; the relay's close reconnects.
      if (eventEndsPairing(ev.reason)) await endPairing(t("revoked"));
      break;
    }
    default:
      break;
  }
}

async function connectToHost({ hostRecord, mode, pairingCode32 = null, deviceName = "Mobile Browser" }) {
  if (state.reconnectTimer) {
    clearTimeout(state.reconnectTimer);
    state.reconnectTimer = null;
  }
  if (state.ws) {
    try {
      state.ws.close(1000, "reconnect");
    } catch {
      // ignore
    }
    state.ws = null;
  }

  state.session = null;
  updateModeControls();
  setStatus("connecting", t(mode === "pair" ? "pairing" : "connecting"));

  const relayOrigin = hostRecord.relayOrigin;
  const wsBase = relayOrigin.startsWith("https://")
    ? `wss://${relayOrigin.slice("https://".length)}`
    : `ws://${relayOrigin.slice("http://".length)}`;

  const query =
    mode === "pair" && pairingCode32
      ? `gate=${await pairingGateHash(pairingCode32)}`
      : `allow=${await clientAllowHash(state.identity.publicKeyBytes)}`;

  const wsUrl = `${wsBase}/ws/client/${hostRecord.channelId}?${query}`;
  const ws = new WebSocket(wsUrl);
  state.ws = ws;
  state.sendChain = Promise.resolve();
  state.recvChain = Promise.resolve();
  state.watch = new ConnectionWatch(Date.now());

  ws.addEventListener("open", async () => {
    try {
      const hs = await startClientHandshake({
        channelId: hostRecord.channelId,
        hostPub65: fromBase64Url(hostRecord.hostPubB64),
        clientId: state.identity.clientId,
        clientPrivateKey: state.identity.privateKey,
        clientPub65: state.identity.publicKeyBytes,
        mode,
        pairingCode32,
        deviceName,
        resumeKey: mode === "session" ? (hostRecord.resumeKey ?? null) : null,
      });
      state.handshake = hs;
      ws.send(JSON.stringify(hs.hello));
    } catch {
      setStatus("error", t("e2eeFailed"));
      ws.close(1008);
    }
  });

  ws.addEventListener("message", (event) => {
    const raw = String(event.data);
    const run = async () => {
      if (state.ws !== ws) return;
      let msg;
      try {
        msg = JSON.parse(raw);
      } catch {
        return;
      }
      try {
        if (msg.type === "relay_error") {
          setStatus("error", t(msg.code === "HOST_OFFLINE" ? "hostOffline" : "relayError"));
          return;
        }
        if (msg.type === "server_hello" && state.handshake && !state.session) {
          const { finishEnv, session, resumeKey } = await state.handshake.finish(msg);
          state.session = session;
          state.handshake = null;
          if (mode === "pair") {
            hostRecord.resumeKey = resumeKey;
            await savePairedHost(hostRecord);
          }
          ws.send(JSON.stringify(finishEnv));
          return;
        }
        if (msg.type === "enc" && state.session) {
          const ev = await state.session.decryptJson(msg);
          if (state.ws === ws) state.watch.heardFromMac(Date.now());
          await handleRemoteEvent(ev);
        }
      } catch {
        setStatus("error", t("e2eeFailed"));
        ws.close(1008);
      }
    };
    state.recvChain = state.recvChain.then(run, run).catch(() => {});
  });

  ws.addEventListener("close", (ev) => {
    if (state.ws === ws && !state.destroyed) connectionEnded(ev.code, ev.reason);
  });
}

/** Sends a ping when the Mac has been quiet, and connects again when it owes one. */
async function watchConnection(verdict) {
  if (verdict === "ask") {
    await sendEncryptedCommand({ type: "ping", ts: Math.floor(Date.now() / 1000) });
  } else if (verdict === "lost") {
    // Not the socket's own close event: a dead one may take minutes to send it.
    const ws = state.ws;
    const ended = connectionEnded(1006, "");
    ws.close();
    await ended;
  }
}

/** Drops the pairing, on the Mac's word or the reader's, and shows the pairing view. */
async function endPairing(message) {
  clearTimeout(state.reconnectTimer);
  state.reconnectTimer = null;
  const ws = state.ws;
  // Nulled first, so the socket's close event is not taken for a lost connection.
  state.ws = null;
  ws?.close(1000, "unpaired");
  state.session = null;
  state.host = null;
  state.sessions = [];
  state.subscribedSessionId = null;
  // Nothing typed or shown for this Mac may reach the next one.
  state.projects = [];
  state.permissionMode = "read_only";
  updateModeControls();
  hideCommandError();
  ui.settingsStatus.textContent = "";
  ui.promptInput.value = "";
  ui.rawInput.value = "";
  renderSessions();
  // The top bar must not go on naming the Mac that was dropped.
  ui.hostTitle.textContent = "Operon Remote";
  ui.modeBadge.textContent = "E2EE";
  await clearPairedHost();
  ui.modalSettings.classList.add("hidden");
  setStatus("offline", t("notPaired"));
  showUnpaired(message);
}

async function connectionEnded(code, reason) {
  state.ws = null;
  state.session = null;
  updateModeControls();
  closeFilePreviewModal();
  closeFilesModal();
  hideCommandError();
  if (closeEndsPairing(code, reason)) {
    await endPairing(t("revoked"));
    return;
  }
  try {
    const authRes = await fetch("/api/auth/status", { cache: "no-store" });
    if (authRes.ok) {
      const authData = await authRes.json();
      if (authData.authRequired && !authData.authenticated) {
        location.reload();
        return;
      }
    }
  } catch {
    // Ignore offline check failures and fall through to reconnect.
  }
  setStatus("offline", t("reconnecting"));
  if (state.host) {
    state.reconnectTimer = setTimeout(() => {
      if (state.host && !state.destroyed) {
        connectToHost({
          hostRecord: state.host,
          mode: "session",
          deviceName: state.host.deviceName || "Mobile Browser",
        });
      }
    }, 2500);
  }
}

async function beginPairingFromUri(uri, deviceName) {
  const payload = parsePairingUri(uri, location.origin);
  const pairingCode32 = fromBase64Url(payload.pc);
  if (pairingCode32.length !== 32) {
    throw new Error("Invalid pairing code length");
  }
  const hostPub = fromBase64Url(payload.hp);
  if (hostPub.length !== 65 || hostPub[0] !== 0x04) {
    throw new Error("Invalid host public key in pairing link");
  }
  const existingHost = await loadPairedHost();
  if (
    existingHost &&
    existingHost.channelId &&
    (existingHost.channelId !== payload.ch || existingHost.hostPubB64 !== payload.hp)
  ) {
    const label = payload.hn || "Operon Mac";
    const confirmed = window.confirm(
      t("replacePairingConfirm", {
        current: existingHost.hostName || "Operon Mac",
        next: label,
      }),
    );
    if (!confirmed) {
      return false;
    }
  }
  const hostRecord = {
    relayOrigin: payload.relay,
    channelId: payload.ch,
    hostPubB64: payload.hp,
    hostName: payload.hn || "Operon Mac",
    deviceName: (deviceName || navigator.platform || "Mobile Browser").slice(0, 64),
  };
  state.host = hostRecord;
  ui.hostTitle.textContent = hostRecord.hostName;
  showConnected();
  await connectToHost({
    hostRecord,
    mode: "pair",
    pairingCode32,
    deviceName: hostRecord.deviceName,
  });
  return true;
}

function renderSettingsInfo() {
  ui.settingsInfo.textContent = "";
  const rows = [
    [t("deviceId"), state.identity?.clientId || "-"],
    [t("allowHash"), state.identity?.allowHash || "-"],
    [t("relayUrl"), state.host?.relayOrigin || t("notPaired")],
    [t("channelId"), state.host?.channelId ? `${state.host.channelId.slice(0, 16)}…` : "-"],
    [t("permissionMode"), state.host ? modeLabel(state.permissionMode) : "-"],
  ];
  for (const [k, v] of rows) {
    const row = document.createElement("div");
    row.className = "kv-row";
    const label = document.createElement("span");
    label.textContent = k;
    const code = document.createElement("code");
    code.textContent = v;
    row.append(label, code);
    ui.settingsInfo.appendChild(row);
  }
}

async function enableWebPush() {
  if (!state.host || !("serviceWorker" in navigator) || !("PushManager" in window)) {
    ui.settingsStatus.textContent = t("pushUnavailable");
    return;
  }
  const keyResp = await fetch(`${state.host.relayOrigin}/api/push/vapid-public-key`);
  const { publicKey } = await keyResp.json();
  if (!publicKey) {
    ui.settingsStatus.textContent = t("noVapid");
    return;
  }
  const perm = await Notification.requestPermission();
  if (perm !== "granted") {
    ui.settingsStatus.textContent = t("pushDenied");
    return;
  }
  const reg = await navigator.serviceWorker.ready;
  const sub = await reg.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: fromBase64Url(publicKey),
  });
  const res = await fetch(`${state.host.relayOrigin}/api/push/subscribe`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      channelId: state.host.channelId,
      clientAllowHash: state.identity.allowHash,
      subscription: sub.toJSON(),
    }),
  });
  ui.settingsStatus.textContent = res.ok
    ? t("pushOn")
    : t("pushFailed", { status: res.status });
}

function wireEvents() {
  ui.pairForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    ui.pairError.classList.add("hidden");
    try {
      await beginPairingFromUri(ui.pairUriInput.value.trim(), ui.deviceNameInput.value.trim());
    } catch {
      showUnpaired(t("badPairLink"));
    }
  });

  ui.tabSessions.addEventListener("click", () => {
    void showSessionsTab();
  });

  const openTerminalTab = async () => {
    selectTab(ui.tabTerminal);
    if (state.selectedSessionId) {
      await subscribeTerminal(state.selectedSessionId);
    }
  };
  ui.tabTerminal.addEventListener("click", openTerminalTab);
  ui.btnOpenTerm.addEventListener("click", openTerminalTab);
  ui.btnOpenFiles.addEventListener("click", () => {
    void openFilesModal();
  });
  ui.btnCloseFiles.addEventListener("click", closeFilesModal);
  ui.modalFiles.addEventListener("click", (e) => {
    if (e.target === ui.modalFiles) closeFilesModal();
  });
  ui.filesSearchForm.addEventListener("submit", (e) => {
    e.preventDefault();
    if (state.filesSearchTimer) {
      clearTimeout(state.filesSearchTimer);
      state.filesSearchTimer = null;
    }
    void requestSessionFiles(ui.filesSearchInput.value);
  });
  ui.filesSearchInput.addEventListener("input", () => {
    if (state.filesSearchTimer) clearTimeout(state.filesSearchTimer);
    state.filesSearchTimer = setTimeout(() => {
      state.filesSearchTimer = null;
      void requestSessionFiles(ui.filesSearchInput.value);
    }, 220);
  });

  ui.btnCloseFilePreview.addEventListener("click", closeFilePreviewModal);
  ui.modalFilePreview.addEventListener("click", (e) => {
    if (e.target === ui.modalFilePreview) closeFilePreviewModal();
  });
  ui.btnCancelFileLoad.addEventListener("click", () => {
    if (state.activeFileLoad) {
      state.activeFileLoad.cancelled = true;
      state.activeFileLoad.loading = false;
      state.activeFileLoad.activeRequestId = null;
      state.activeFileLoad.pendingDownload = false;
      ui.filePreviewProgressBox.classList.add("hidden");
      ui.filePreviewStatus.textContent = t("loadCancelled");
      ui.filePreviewStatus.classList.remove("hidden");
      renderFileActionMenu(state.activeFileLoad);
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    if (!ui.modalFilePreview.classList.contains("hidden")) {
      closeFilePreviewModal();
    } else if (!ui.modalFiles.classList.contains("hidden")) {
      closeFilesModal();
    }
  });

  ui.btnRefresh.addEventListener("click", () => {
    sendEncryptedCommand({ type: "get_snapshot", request_id: nextReqId() });
  });

  ui.quickActions.addEventListener("click", async (e) => {
    const btn = e.target.closest("button[data-approval]");
    if (!btn || !state.selectedSessionId) return;
    await sendEncryptedCommand({
      type: "send_approval",
      request_id: nextReqId(),
      session_id: state.selectedSessionId,
      action: btn.dataset.approval,
    });
  });

  ui.promptForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = ui.promptInput.value.trim();
    if (!text || !state.selectedSessionId) return;
    await sendEncryptedCommand({
      type: "send_prompt",
      request_id: nextReqId(),
      session_id: state.selectedSessionId,
      text,
    });
    ui.promptInput.value = "";
  });

  ui.fullControlBar.addEventListener("click", async (e) => {
    const btn = e.target.closest("button[data-raw]");
    if (!btn || !state.selectedSessionId) return;
    const raw = JSON.parse(`"${btn.dataset.raw}"`);
    await sendEncryptedCommand({
      type: "send_raw_input",
      request_id: nextReqId(),
      session_id: state.selectedSessionId,
      data: raw,
    });
  });

  ui.rawForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const data = ui.rawInput.value;
    if (!data || !state.selectedSessionId) return;
    await sendEncryptedCommand({
      type: "send_raw_input",
      request_id: nextReqId(),
      session_id: state.selectedSessionId,
      data,
    });
    ui.rawInput.value = "";
  });

  ui.btnSettings.addEventListener("click", () => {
    renderSettingsInfo();
    ui.forgetQuestion.classList.add("hidden");
    ui.modalSettings.classList.toggle("hidden");
  });
  ui.btnCloseSettings.addEventListener("click", () => {
    ui.modalSettings.classList.add("hidden");
  });
  ui.btnEnablePush.addEventListener("click", enableWebPush);
  if (ui.btnLogout) {
    ui.btnLogout.addEventListener("click", async () => {
      state.destroyed = true;
      closeFilePreviewModal();
      closeFilesModal();
      try {
        await fetch("/api/auth/logout", { method: "POST" });
      } catch {
        // ignore
      }
      if (state.ws) {
        try {
          state.ws.close(1000, "logout");
        } catch {
          // ignore
        }
      }
      if ("caches" in window) {
        try {
          const keys = await caches.keys();
          await Promise.all(keys.map((k) => caches.delete(k)));
        } catch {
          // ignore
        }
      }
      location.reload();
    });
  }
  ui.btnForgetHost.addEventListener("click", () => {
    ui.forgetQuestion.classList.remove("hidden");
    ui.btnForgetCancel.focus();
  });
  ui.btnForgetCancel.addEventListener("click", () => {
    ui.forgetQuestion.classList.add("hidden");
    ui.btnForgetHost.focus();
  });
  ui.btnForgetConfirm.addEventListener("click", () => {
    void endPairing("");
  });

  document.addEventListener("selectionchange", flushPendingTerminalOutput);
}

async function boot() {
  translatePage(document, navigator.languages);
  const fragmentUri = stripPairFragmentIfPresent();
  wireEvents();
  setInterval(() => {
    if (state.ws && !document.hidden) watchConnection(state.watch.check(Date.now()));
  }, 1000);
  document.addEventListener("visibilitychange", async () => {
    if (document.hidden) return;
    try {
      const authRes = await fetch("/api/auth/status", { cache: "no-store" });
      if (authRes.ok) {
        const authData = await authRes.json();
        if (authData.authRequired && !authData.authenticated) {
          closeFilePreviewModal();
          closeFilesModal();
          location.reload();
          return;
        }
      }
    } catch {
      // Ignore offline check failures.
    }
    if (state.ws && state.session) watchConnection(state.watch.ask(Date.now()));
  });
  try {
    const authRes = await fetch("/api/auth/status", { cache: "no-store" });
    if (authRes.ok) {
      const authData = await authRes.json();
      if (authData.authRequired && ui.btnLogout) {
        ui.btnLogout.classList.remove("hidden");
      }
    }
  } catch {
    // Offline fallback continues cleanly.
  }
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }
  state.identity = await loadOrCreateDeviceIdentity();
  renderSettingsInfo();

  if (fragmentUri) {
    try {
      const started = await beginPairingFromUri(fragmentUri, ui.deviceNameInput.value.trim());
      if (started) return;
    } catch {
      showUnpaired(t("badPairLink"));
      return;
    }
  }

  const savedHost = await loadPairedHost();
  if (savedHost && savedHost.channelId && savedHost.relayOrigin) {
    state.host = savedHost;
    ui.hostTitle.textContent = savedHost.hostName || "Operon";
    showConnected();
    await connectToHost({
      hostRecord: savedHost,
      mode: "session",
      deviceName: savedHost.deviceName || "Mobile Browser",
    });
  } else {
    showUnpaired("");
  }
}

boot().catch(() => {
  showUnpaired(t("startFailed"));
});
