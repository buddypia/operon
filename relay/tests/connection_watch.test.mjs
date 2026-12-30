import test from "node:test";
import assert from "node:assert/strict";
import {
  ANSWER_WITHIN_MS,
  ASK_AFTER_MS,
  ConnectionWatch,
  WELCOME_WITHIN_MS,
  closeEndsPairing,
  eventEndsPairing,
} from "../public/connection-watch.js";

test("a connection with no welcome is given up", () => {
  const watch = new ConnectionWatch(0);
  assert.equal(watch.check(WELCOME_WITHIN_MS - 1), "fine");
  assert.equal(watch.check(WELCOME_WITHIN_MS), "lost");
});

test("a quiet Mac is asked once, kept when it answers and given up when it does not", () => {
  const watch = new ConnectionWatch(0);
  watch.heardFromMac(0);
  assert.equal(watch.check(ASK_AFTER_MS - 1), "fine");
  assert.equal(watch.check(ASK_AFTER_MS), "ask");
  assert.equal(watch.check(ASK_AFTER_MS + 1), "fine");
  watch.heardFromMac(ASK_AFTER_MS + 2);
  assert.equal(watch.check(ASK_AFTER_MS + ANSWER_WITHIN_MS), "fine");
  assert.equal(watch.check(2 * ASK_AFTER_MS + 2), "ask");
  assert.equal(watch.check(2 * ASK_AFTER_MS + 2 + ANSWER_WITHIN_MS), "lost");
});

test("a page that was away asks before it gives up", () => {
  const watch = new ConnectionWatch(0);
  watch.heardFromMac(0);
  assert.equal(watch.check(ASK_AFTER_MS), "ask");
  assert.equal(watch.ask(3_600_000), "ask");
  assert.equal(watch.check(3_600_001), "fine");
});

test("only the relay's revocation ends the pairing", () => {
  assert.equal(closeEndsPairing(4001, "Client access revoked"), true);
  assert.equal(closeEndsPairing(4001, "Disconnected by host"), false);
  assert.equal(closeEndsPairing(1012, "Host reconnected"), false);
  assert.equal(eventEndsPairing("revoked"), true);
  for (const reason of ["host_shutdown", "kill_switch", "disabled", "relay_reconfigured"]) {
    assert.equal(eventEndsPairing(reason), false, reason);
  }
});
