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

function showUnpaired(errorMsg = "") {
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
    state.pendingTerminalOutput = null;
    ui.liveTerminal.textContent = "";
    ui.termSessionLabel.textContent = "Select a session from Sessions tab";
    if (!ui.panelTerminal.classList.contains("hidden")) {
      void showSessionsTab();
    }
  }

  if (state.sessions.length === 0) {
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

function flushPendingTerminalOutput() {
  if (state.pendingTerminalOutput === null) return;
  if (hasSelectionIn(ui.liveTerminal)) return;
  ui.liveTerminal.textContent = state.pendingTerminalOutput;
  state.pendingTerminalOutput = null;
}

async function selectSession(sessionId) {
  state.selectedSessionId = sessionId;
  state.pendingTerminalOutput = null;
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
      ui.detailTail.textContent = ev.tail || "(no output yet)";
      break;
    }
    case "terminal_frame": {
      if (ev.session_id === state.selectedSessionId) {
        const next = ev.output || "";
        if (hasSelectionIn(ui.liveTerminal)) {
          state.pendingTerminalOutput = next;
        } else {
          state.pendingTerminalOutput = null;
          ui.liveTerminal.textContent = next;
        }
      }
      break;
    }
    case "command_result": {
      if (!ev.ok) {
        ui.settingsStatus.textContent = ev.message || ev.code || "Command rejected";
      }
      break;
    }
    case "revoked": {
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
  document.addEventListener("visibilitychange", () => {
    if (state.ws && state.session && !document.hidden) watchConnection(state.watch.ask(Date.now()));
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
