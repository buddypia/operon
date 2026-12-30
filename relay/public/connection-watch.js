// Whether the connection still reaches the Mac. A socket does not say: the
// phone changes networks, or the relay holds a connection whose Mac is gone,
// and it stays open with nothing coming through. So the page asks the Mac
// itself, through the encryption, and gives up when no answer comes.
// ios/OperonRemoteKit's ConnectionWatch.swift is the same rule.

/** From opening the socket to the Mac's welcome. */
export const WELCOME_WITHIN_MS = 20_000;
export const ASK_AFTER_MS = 25_000;
export const ANSWER_WITHIN_MS = 10_000;

export class ConnectionWatch {
  /** A connection that is being opened: the Mac owes its welcome. */
  constructor(now) {
    this.heardAt = now;
    this.owedBy = now + WELCOME_WITHIN_MS;
  }

  heardFromMac(now) {
    this.heardAt = now;
    this.owedBy = null;
  }

  /** "fine", "ask" to send a ping, or "lost" to connect again. */
  check(now) {
    if (this.owedBy !== null) {
      return now >= this.owedBy ? "lost" : "fine";
    }
    return now - this.heardAt >= ASK_AFTER_MS ? this.ask(now) : "fine";
  }

  /** Asks at once, for a page that was away and read nothing meanwhile. */
  ask(now) {
    this.owedBy = now + ANSWER_WITHIN_MS;
    return "ask";
  }
}

/**
 * Whether the relay's close ends the pairing. 4001 alone does not: the Mac
 * sends a client away for other reasons too, and it is to come back
 * (docs/REMOTE_PROTOCOL.md §6).
 */
export function closeEndsPairing(code, reason) {
  return code === 4001 && reason === "Client access revoked";
}

/**
 * The same for the Mac's "revoked" event, which it also sends when it only
 * closes the connection (shutdown, kill switch, disabled, another relay).
 */
export function eventEndsPairing(reason) {
  return reason === "revoked";
}
