// Operon agent status hook — generated file, rewritten on every launch.
// Runs in the OpenCode of one pane and tells the Operon that started the pane
// what its agent is doing. Never throws, never holds OpenCode up.
//
// It tells the state the conversation on screen is in, worked out afresh from
// what OpenCode itself draws from, rather than passing events on: a state that
// was missed is put right by the next one, and it is said again every
// REPEAT_MS, so an Operon that was started again knows it too.
import { lstatSync, readFileSync } from "node:fs"
import { dirname } from "node:path"
import { request } from "node:http"

// A turn that a subagent's result wakes begins right after that subagent ends.
const SETTLE_MS = 300
// Leaving a conversation for another, or for the start page, fires no event.
const LOOK_MS = 2000
const REPEAT_MS = 10000
const POST_MS = 1500

const TELLS = /^(session\.(created|deleted|execution\.|step\.started|shell\.|inbox\.)|permission\.|form\.)/

export function report({ data, ui }) {
  const { OPERON_SESSION: session, OPERON_LAUNCH_TOKEN: token = "", OPERON_HOOK_ENDPOINT: endpoint } = process.env
  if (!session || !endpoint) return

  // The conversation on screen. A subagent's belongs to the one it works for.
  let shown
  // How its last turn ended, until that has been told.
  let ended
  // The model has been asked, which a `/compact` alone does not do.
  let answered = false
  // What the person has sent and no turn has taken up yet.
  const waiting = new Map()
  let told = ""
  let toldAt = 0
  let settling
  let queue = Promise.resolve()

  const socket = () => {
    if (!endpoint.endsWith("/agent-hooks/endpoint.env")) return ""
    const uid = typeof process.getuid === "function" ? process.getuid() : null
    const dirStat = lstatSync(dirname(endpoint))
    if (dirStat.isSymbolicLink() || !dirStat.isDirectory()) return ""
    if (uid !== null && dirStat.uid !== uid) return ""
    if ((dirStat.mode & 0o077) !== 0) return ""
    const fileStat = lstatSync(endpoint)
    if (fileStat.isSymbolicLink() || !fileStat.isFile()) return ""
    if (uid !== null && fileStat.uid !== uid) return ""
    if (fileStat.size > 4096) return ""
    const value = /^OPERON_HOOK_SOCKET=(.*)$/m.exec(readFileSync(endpoint, "utf8"))?.[1] ?? ""
    return value.replace(/^'|'$/g, "").replaceAll("'\\''", "'")
  }

  const post = (body) =>
    new Promise((done) => {
      let sock = ""
      try {
        sock = socket()
      } catch {
        done()
        return
      }
      if (!sock) {
        done()
        return
      }
      const headers = { "content-type": "application/json", "content-length": Buffer.byteLength(body) }
      // Operon closes the connection behind its answer: each post has its own.
      const once = { method: "POST", agent: false, timeout: POST_MS }
      const options = { socketPath: sock, path: "/hook", headers, ...once }
      const call = request(options, (answer) => answer.resume().on("close", done).on("error", done))
      call.on("error", done).on("close", done)
      call.on("timeout", () => call.destroy())
      call.end(body)
    })

  const tell = (event, payload) => {
    const cwd = (shown && data.session.get(shown)?.location?.directory) || process.cwd()
    const said = { session_id: shown, ...payload }
    const body = JSON.stringify({ source: "opencode", session, token, event, ppid: process.pid, cwd, payload: said })
    // One after the other, or a slow one could arrive after what followed it.
    queue = queue.then(() => post(body)).catch(() => {})
  }

  const state = () => {
    const route = ui.router.current()
    // Any other page is a plugin's, drawn over a conversation that goes on.
    const { type, sessionID } = route
    const on = type === "session" ? data.session.root(sessionID) : type === "home" ? undefined : shown
    if (on !== shown) {
      shown = on
      ended = undefined
      waiting.clear()
    }
    if (!shown) return { event: "SessionStart", payload: { source: "startup" } }

    const family = new Set([shown, ...data.session.family(shown)])
    for (const id of family) {
      const asked = data.session.permission.list(id)?.[0] ?? data.session.form.list(id)?.[0]
      if (asked) return { event: "PermissionRequest", payload: { question_id: asked.id } }
    }
    if (data.session.status(shown) === "running") return { event: "Working", payload: {} }
    // Work that leaves the composer free: a subagent, which wakes the
    // conversation again, or a command behind `!`.
    const commands = data.session.message.list(shown) ?? []
    const beside =
      [...family].some((id) => data.session.status(id) === "running") ||
      commands.some((one) => one.type === "shell" && one.status === "running")
    if (beside) return { event: "Working", payload: { background: true } }
    return { event: "Idle", payload: {} }
  }

  const look = (settled = false) => {
    const now = state()
    const key = JSON.stringify([shown, now])
    if (key === told) {
      if (Date.now() - toldAt < REPEAT_MS) return
      toldAt = Date.now()
      tell(now.event, { ...now.payload, repeated: true })
      return
    }
    if (now.event === "Idle" && !settled) {
      settling ??= setTimeout(() => {
        settling = undefined
        safely(() => look(true))
      }, SETTLE_MS)
      return
    }
    told = key
    toldAt = Date.now()
    if (now.event === "Idle") {
      // Only a turn that ran to its end is news. One the person stopped is
      // not, nor is a command of theirs, nor a conversation just opened.
      now.event = ended ?? now.event
      ended = undefined
    }
    tell(now.event, now.payload)
  }

  const hear = ({ type, data: said }) => {
    if (said.sessionID !== shown) return
    if (type === "session.execution.started") [ended, answered] = [undefined, false]
    if (type === "session.step.started") answered = true
    if (type === "session.execution.succeeded") ended = answered ? "Stop" : undefined
    if (type === "session.execution.failed") ended = "StopFailure"
    if (type === "session.execution.interrupted") ended = undefined
    if (type === "session.inbox.enqueued" && said.item.type === "user") {
      waiting.set(said.inboxID, said.item.payload.text)
    }
    if (type === "session.inbox.delivered" && waiting.has(said.inboxID)) {
      tell("UserPromptSubmit", { prompt: waiting.get(said.inboxID) })
      waiting.delete(said.inboxID)
    }
  }

  const safely = (run) => {
    try {
      run()
    } catch {}
  }

  const stop = data.listen(({ details }) => {
    if (!TELLS.test(details.type)) return
    // The state first: it says which conversation is on screen.
    safely(look)
    safely(() => hear(details))
  })
  const looking = setInterval(() => safely(look), LOOK_MS)
  safely(look)

  return () => {
    stop()
    clearInterval(looking)
    clearTimeout(settling)
  }
}
