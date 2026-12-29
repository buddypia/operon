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
import { ConnectionWatch, closeEndsPairing } from "/connection-watch.js";
import {
  FileChunkAssembler,
  actionsForFileKind,
  classifyFileKind,
  fileKindLabel,
  formatBytes,
  formatRemoteFileError,
  tokenizeTerminalText,
} from "/terminal-files.js";

const $ = (id) => document.getElementById(id);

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
  readonlyNote: $("readonly-note"),
  termSessionLabel: $("term-session-label"),
  btnResizeTerm: $("btn-resize-term"),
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

function updateModeControls() {
  const mode = state.permissionMode;
  ui.modeBadge.textContent =
    mode === "full_control" ? "Full Control" : mode === "chat_and_approve" ? "Chat & Approve" : "Read-only";

  const canChat = mode === "chat_and_approve" || mode === "full_control";
  ui.controlActions.classList.toggle("hidden", !canChat);
  ui.readonlyNote.classList.toggle("hidden", canChat);

  const canRaw = mode === "full_control";
  ui.fullControlBar.classList.toggle("hidden", !canRaw);
  ui.termModeNote.classList.toggle("hidden", canRaw);
}

function projectNameById(projectId) {
  const found = state.projects.find((p) => p.id === projectId);
  return found ? found.name : "Workspace";
}

function renderSessions() {
  ui.sessionList.textContent = "";
  const waiting = state.sessions.filter((s) => s.state === "waiting");
  if (waiting.length > 0) {
    ui.attentionBanner.textContent = `${waiting.length} session(s) waiting for your approval or prompt.`;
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
    ui.termSessionLabel.textContent = "Select a session from Sessions tab";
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
    empty.textContent = "No running agent sessions reported by Operon.";
    ui.sessionList.appendChild(empty);
    ui.detailCard.classList.add("hidden");
    return;
  }

  for (const s of state.sessions) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `session-card${s.id === state.selectedSessionId ? " selected" : ""}`;

    const left = document.createElement("div");
    const title = document.createElement("div");
    title.className = "session-card-title";
    title.textContent = s.name;
    const meta = document.createElement("div");
    meta.className = "session-card-meta";
    const pct = typeof s.context_percent === "number" ? ` · ctx ${s.context_percent}%` : "";
    meta.textContent = `${projectNameById(s.project_id)} · ${s.agent}${s.branch ? ` (${s.branch})` : ""}${pct}`;
    left.append(title, meta);

    const pill = document.createElement("span");
    pill.className = "state-pill";
    pill.dataset.state = s.state;
    pill.textContent = s.state;

    btn.append(left, pill);
    btn.addEventListener("click", () => selectSession(s.id));
    ui.sessionList.appendChild(btn);
  }

  if (!state.selectedSessionId || !state.sessions.some((s) => s.id === state.selectedSessionId)) {
    state.selectedSessionId = (waiting[0] || state.sessions[0]).id;
  }
  const active = state.sessions.find((s) => s.id === state.selectedSessionId);
  if (active) {
    ui.detailCard.classList.remove("hidden");
    ui.detailName.textContent = active.name;
    ui.detailMeta.textContent = `${active.agent} · ${active.state}${active.branch ? ` · ${active.branch}` : ""}`;
    ui.termSessionLabel.textContent = `${active.name} (${active.agent})`;
  }
}

async function sendEncryptedCommand(cmd) {
  if (!state.ws || state.ws.readyState !== WebSocket.OPEN || !state.session) {
    return;
  }
  const env = await state.session.encryptJson(cmd);
  state.ws.send(JSON.stringify(env));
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
  ui.detailTail.textContent = "Loading…";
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

async function showSessionsTab() {
  ui.tabSessions.classList.add("active");
  ui.tabTerminal.classList.remove("active");
  ui.panelSessions.classList.remove("hidden");
  ui.panelTerminal.classList.add("hidden");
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
  ui.filesSessionLabel.textContent = active ? `${active.name} (${active.agent})` : "";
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
    ui.filesError.textContent = "Not connected to Mac host.";
    ui.filesError.classList.remove("hidden");
    return;
  }
  const reqId = nextReqId();
  state.activeFilesRequestId = reqId;
  ui.filesError.classList.add("hidden");
  ui.filesStatus.textContent = "Loading workspace files…";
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
    ui.filesStatus.textContent = "No matching files found in session workspace.";
    ui.filesStatus.classList.remove("hidden");
    return;
  }
  ui.filesStatus.textContent = truncated
    ? `Showing ${list.length} files (truncated — use search to narrow results).`
    : `${list.length} file(s)`;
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
    pill.dataset.kind = kind;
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
    btn.className = isActiveMode ? "btn-primary btn-compact" : "btn-secondary btn-compact";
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
            ui.filePreviewStatus.textContent = "Copied file contents to clipboard.";
            ui.filePreviewStatus.classList.remove("hidden");
          } catch {
            ui.filePreviewError.textContent = "Clipboard write permission denied.";
            ui.filePreviewError.classList.remove("hidden");
          }
        }
      } else if (act.id === "copy_path") {
        const textToCopy = load.line ? `${load.path}:${load.line}` : load.path;
        if (navigator.clipboard?.writeText) {
          try {
            await navigator.clipboard.writeText(textToCopy);
            ui.filePreviewStatus.textContent = "Copied path to clipboard.";
            ui.filePreviewStatus.classList.remove("hidden");
          } catch {
            ui.filePreviewError.textContent = "Clipboard write permission denied.";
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
    note.textContent = "Sandboxed HTML preview (scripts and external requests blocked).";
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
    note.textContent = "If mobile Safari only shows the first PDF page inline, use Open / Download PDF.";
    const link = document.createElement("a");
    link.className = "btn-secondary preview-fallback-link";
    link.href = load.blobUrl;
    link.download = loaded.name || "document.pdf";
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.textContent = "Open / Download PDF";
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
  info.textContent = `Binary file (${loaded.mimeType || "application/octet-stream"}, ${formatBytes(loaded.totalBytes)}).`;
  const dlBtn = document.createElement("button");
  dlBtn.type = "button";
  dlBtn.className = "btn-primary preview-fallback-link";
  dlBtn.textContent = "Download File";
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
    ui.filePreviewError.textContent = "Not connected to Mac host.";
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
  ui.filePreviewProgressText.textContent = "Requesting file…";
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
  ui.filePreviewKind.dataset.kind = kind;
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
  ui.filePreviewProgressText.textContent = "Requesting file…";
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
      setStatus("online", "E2EE Connected");
      showConnected();
      renderSettingsInfo();
      break;
    }
    case "snapshot": {
      state.permissionMode = ev.permission_mode;
      state.projects = ev.projects || [];
      state.sessions = ev.sessions || [];
      updateModeControls();
      renderSessions();
      if (state.selectedSessionId && ui.detailTail.textContent === "") {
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
      if (ev.preview?.user) parts.push(`User: ${ev.preview.user}`);
      if (ev.preview?.assistant) parts.push(`Assistant: ${ev.preview.assistant}`);
      if (parts.length > 0) {
        ui.detailPreview.textContent = parts.join("\n\n");
        ui.detailPreview.classList.remove("hidden");
      } else {
        ui.detailPreview.classList.add("hidden");
      }
      renderLinkifiedTerminal(ui.detailTail, ev.tail || "(no output yet)");
      break;
    }
    case "terminal_frame": {
      if (ev.session_id === state.selectedSessionId) {
        const next = ev.output || "";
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
      ui.filePreviewKind.dataset.kind = load.fileKind;
      ui.filePreviewName.textContent = load.assembler.name || load.path.split("/").pop() || load.path;
      ui.filePreviewPath.textContent = load.line ? `${load.path}:${load.line}` : load.path;
      if (load.fileKind !== prevKind) {
        renderFileActionMenu(load);
      }

      const pct = Math.round(progress.progressRatio * 100);
      ui.filePreviewProgressFill.style.width = `${pct}%`;
      ui.filePreviewProgressText.textContent = `Loading ${formatBytes(progress.receivedBytes)} / ${formatBytes(progress.totalBytes)} (${pct}%)`;

      if (!progress.done && ev.next_offset !== null && ev.next_offset !== undefined) {
        await requestNextFileChunk(load, ev.next_offset);
      } else {
        load.loading = false;
        load.activeRequestId = null;
        load.loaded = load.assembler.finalize();
        ui.filePreviewProgressBox.classList.add("hidden");
        if (load.loaded.truncated) {
          ui.filePreviewStatus.textContent = "Note: file preview was truncated by host limits.";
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
      if (!ev.ok) {
        if (ev.request_id && state.activeFileLoad?.activeRequestId === ev.request_id) {
          const load = state.activeFileLoad;
          load.loading = false;
          load.activeRequestId = null;
          load.pendingDownload = false;
          ui.filePreviewProgressBox.classList.add("hidden");
          ui.filePreviewError.textContent = formatRemoteFileError(ev.code, ev.message);
          ui.filePreviewError.classList.remove("hidden");
          renderFileActionMenu(load);
        } else if (ev.request_id && state.activeFilesRequestId === ev.request_id) {
          state.activeFilesRequestId = null;
          ui.filesStatus.classList.add("hidden");
          ui.filesError.textContent = formatRemoteFileError(ev.code, ev.message);
          ui.filesError.classList.remove("hidden");
        } else {
          ui.settingsStatus.textContent = ev.message || ev.code || "Command rejected";
        }
      }
      break;
    }
    case "revoked": {
      closeFilePreviewModal();
      closeFilesModal();
      setStatus("error", `Disconnected (${ev.reason || "revoked"})`);
      await clearPairedHost();
      state.host = null;
      state.session = null;
      showUnpaired(`Host revoked access (${ev.reason || "revoked"}). Scan a fresh QR code to pair again.`);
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
  setStatus("connecting", mode === "pair" ? "Pairing (E2EE)…" : "Connecting (E2EE)…");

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
      });
      state.handshake = hs;
      ws.send(JSON.stringify(hs.hello));
    } catch (err) {
      setStatus("error", err.message);
      ws.close(1008);
    }
  });

  ws.addEventListener("message", async (event) => {
    let msg;
    try {
      msg = JSON.parse(String(event.data));
    } catch {
      return;
    }
    try {
      if (msg.type === "relay_error") {
        setStatus("error", msg.message || msg.code || "Relay error");
        return;
      }
      if (msg.type === "server_hello" && state.handshake && !state.session) {
        const { finishEnv, session } = await state.handshake.finish(msg);
        state.session = session;
        state.handshake = null;
        if (mode === "pair") {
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
    } catch (err) {
      setStatus("error", err.message || "E2EE verification failed");
      ws.close(1008);
    }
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

async function connectionEnded(code, reason) {
  state.ws = null;
  state.session = null;
  closeFilePreviewModal();
  closeFilesModal();
  if (closeEndsPairing(code, reason)) {
    setStatus("error", "Access revoked by Mac");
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
  setStatus("offline", "Reconnecting…");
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
  const payload = parsePairingUri(uri);
  const pairingCode32 = fromBase64Url(payload.pc);
  if (pairingCode32.length !== 32) {
    throw new Error("Invalid pairing code length");
  }
  const hostPub = fromBase64Url(payload.hp);
  if (hostPub.length !== 65 || hostPub[0] !== 0x04) {
    throw new Error("Invalid host public key in pairing link");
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
}

function renderSettingsInfo() {
  ui.settingsInfo.textContent = "";
  const rows = [
    ["Client ID", state.identity?.clientId || "-"],
    ["Key Allow Hash", state.identity?.allowHash || "-"],
    ["Host Relay", state.host?.relayOrigin || "Not paired"],
    ["Channel", state.host?.channelId ? `${state.host.channelId.slice(0, 16)}…` : "-"],
    ["Permission", state.permissionMode],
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
    ui.settingsStatus.textContent = "Web Push is unavailable in this browser context.";
    return;
  }
  const keyResp = await fetch(`${state.host.relayOrigin}/api/push/vapid-public-key`);
  const { publicKey } = await keyResp.json();
  if (!publicKey) {
    ui.settingsStatus.textContent = "VAPID keys are not configured on this relay.";
    return;
  }
  const perm = await Notification.requestPermission();
  if (perm !== "granted") {
    ui.settingsStatus.textContent = "Notification permission denied.";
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
    ? "Zero-payload waiting alerts enabled."
    : `Failed to register push (${res.status}).`;
}

function wireEvents() {
  ui.pairForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    ui.pairError.classList.add("hidden");
    try {
      await beginPairingFromUri(ui.pairUriInput.value.trim(), ui.deviceNameInput.value.trim());
    } catch (err) {
      showUnpaired(err.message || "Invalid pairing URI");
    }
  });

  ui.tabSessions.addEventListener("click", () => {
    void showSessionsTab();
  });

  const openTerminalTab = async () => {
    ui.tabTerminal.classList.add("active");
    ui.tabSessions.classList.remove("active");
    ui.panelTerminal.classList.remove("hidden");
    ui.panelSessions.classList.add("hidden");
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
      ui.filePreviewStatus.textContent = "Download cancelled.";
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

  ui.btnResizeTerm.addEventListener("click", async () => {
    if (!state.selectedSessionId) return;
    await sendEncryptedCommand({
      type: "resize_terminal",
      request_id: nextReqId(),
      session_id: state.selectedSessionId,
      cols: 80,
      rows: 24,
    });
  });

  ui.btnSettings.addEventListener("click", () => {
    renderSettingsInfo();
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
  ui.btnForgetHost.addEventListener("click", async () => {
    closeFilePreviewModal();
    closeFilesModal();
    await clearPairedHost();
    state.host = null;
    if (state.ws) state.ws.close(1000, "forgotten");
    ui.modalSettings.classList.add("hidden");
    showUnpaired("");
    setStatus("offline", "Not paired");
  });

  document.addEventListener("selectionchange", flushPendingTerminalOutput);
}

async function boot() {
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
      await beginPairingFromUri(fragmentUri, ui.deviceNameInput.value.trim());
      return;
    } catch (err) {
      showUnpaired(err.message || "Could not pair from link");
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

boot().catch((err) => {
  showUnpaired(err?.message || "Failed to initialize Operon Remote");
});
