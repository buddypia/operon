#!/usr/bin/env python3
"""The mutation sweep a change copies. Put it in the change directory as
`mutations.py` and fill in the blocks below. The runner is
scripts/mutation_sweep.py, and its header holds the seven rules every sweep
keeps — read it before writing a mutation. Rule 4 is the one a copy forgets:
mutate the claim, not only the counter. Its line in the change's
verification.yaml is `empirical-mutation`, and CI runs the sweep itself.
"""
import sys
from pathlib import Path

# 1. WHERE. This checkout, found from this file: docs/sdlc/changes/<change>/ is
#    four levels down, and the sweep runs from anywhere.
ROOT = Path(__file__).resolve().parents[4]

# 2. HOW LONG one check may take before the sweep stops waiting for it. Two
#    orders of magnitude above a healthy run, because this bound is here to end
#    a hang and not to measure anything.
RUN_SECONDS = 1800

# 3. WHAT SAYS THE GUARDS ARE GREEN. One command per list; the first non-zero
#    exit ends the check. Name the guards rather than running the whole suite —
#    a sweep runs this once per mutation.
TESTS = [
    "remote_404_a_relay_that_goes_silent_is_called_again",
    "remote_404_a_quiet_relay_that_answers_is_kept",
    "remote_404_time_asleep_counts_as_silence",
    "remote_404_a_redirect_does_not_get_the_hosts_token",
    "remote_404_a_relay_that_never_opens_is_given_up",
    "remote_404_a_relay_that_takes_no_more_data_is_given_up",
    "remote_404_a_phone_the_mac_has_no_keys_for_is_sent_back",
    "remote_404_a_relay_that_keeps_hanging_up_is_called_less_and_less",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

# 4. WHAT TO BREAK. One entry per requirement in the change, plus the claim
#    mutation rule 4 asks for. The name is printed, so make it say what was
#    broken rather than which file it was in. With more than a few TESTS, put the
#    one that guards it after the text that breaks it, as a fourth element: that
#    test alone then judges the mutant.
MUTATIONS = {
    "an-unanswered-question-is-waited-on-for-ever": (
        ROOT / "src/remote/relay_link.rs",
        "Some(asked) => asked.elapsed() < timing.pong_within,",
        "Some(_) => true,",
        "remote_404_a_relay_that_goes_silent_is_called_again",
    ),
    "the-screen-does-not-say-the-relay-went-silent": (
        ROOT / "src/remote/bridge.rs",
        "リレーからの応答が途絶えたため、接続し直しています。",
        "リレーからの応答がありません。",
        "remote_404_a_relay_that_goes_silent_is_called_again",
    ),
    "an-answer-does-not-count": (
        ROOT / "src/remote/bridge.rs",
        "            heartbeat.heard();\n",
        "",
        "remote_404_a_quiet_relay_that_answers_is_kept",
    ),
    "the-relay-is-asked-after-cloudflare-hung-up": (
        ROOT / "src/remote/relay_link.rs",
        "ping_after: Duration::from_secs(25),",
        "ping_after: Duration::from_secs(290),",
        "remote_404_a_quiet_relay_that_answers_is_kept",
    ),
    "sleep-does-not-count-as-silence": (
        ROOT / "src/remote/relay_link.rs",
        ".max(self.wall.elapsed().unwrap_or_default())",
        ".max(Duration::ZERO)",
        "remote_404_time_asleep_counts_as_silence",
    ),
    "a-redirect-gets-the-hosts-token": (
        ROOT / "src/remote/bridge.rs",
        "    open_relay_link(request, timing, BRIDGE_POLL_INTERVAL)\n}",
        """    let mut next = request.clone();
    open_relay_link(request, timing, BRIDGE_POLL_INTERVAL).or_else(|err| {
        let Some(WsError::Http(answer)) = err.downcast_ref::<WsError>() else {
            return Err(err);
        };
        let Some(place) = answer.headers().get("Location") else {
            return Err(err);
        };
        *next.uri_mut() = place.to_str()?.parse()?;
        open_relay_link(next, timing, BRIDGE_POLL_INTERVAL)
    })
}""",
        "remote_404_a_redirect_does_not_get_the_hosts_token",
    ),
    "running-out-of-time-under-tls-panics": (
        ROOT / "src/remote/relay_link.rs",
        "            io::ErrorKind::WouldBlock => out_of_time(),\n",
        "",
        "remote_404_a_relay_that_never_opens_is_given_up",
    ),
    "a-stuck-write-is-tried-again": (
        ROOT / "src/remote/relay_link.rs",
        "                self.stuck = true;\n",
        "",
        "remote_404_a_relay_that_takes_no_more_data_is_given_up",
    ),
    "a-phone-without-keys-is-ignored": (
        ROOT / "src/remote/bridge.rs",
        """        None => {
            let _ = send_relay_frame(
                ws,
                &RelayFrame::DisconnectPeer {
                    peer_id: peer_id.to_owned(),
                },
            );
        }
""",
        "        None => {}\n",
        "remote_404_a_phone_the_mac_has_no_keys_for_is_sent_back",
    ),
    "a-relay-that-hangs-up-is-called-every-second": (
        ROOT / "src/remote/bridge.rs",
        "if opened.elapsed() >= Duration::from_secs(MAX_BACKOFF_SECS) {",
        "if opened.elapsed() >= Duration::ZERO {",
        "remote_404_a_relay_that_keeps_hanging_up_is_called_less_and_less",
    ),
}

# 5. Nothing below this line is filled in.

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
