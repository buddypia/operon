#!/usr/bin/env python3
"""Change 362's mutation sweep: each way the development install could reach
what the stable install owns is undone in turn, and a test must go red. None
needs a tmux server, a packaged bundle, or a running app.

Sized for CI. CI re-runs this file as one obligation with 900 seconds to do it
in, and a mutation in a Rust source (or in scripts/package-macos.sh, which a
test includes) rebuilds the whole test binary: about 69 seconds there, measured
on change 361's run (6 mutations, 412 seconds). All 23 mutations this change
was written against needed 18 rebuilds and ran out of time. So:

- the five that rebuild nothing come first, straight after the green start;
- nine that rebuild follow, one for each requirement a wrong line would let the
  two installs share something, or let the suite rewrite a real home;
- the other nine are in MORE and run only when OPERON_362_EVERY_MUTATION is
  set. Each is a second way to break something the nine already cover (R14 is
  R12 reached through a link), or R6, whose breaking costs a development
  session its own label and the stable install nothing.
"""
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 2700

TESTS = [
    "dev_362_",
    "model_check_362_",
    "the_development_bundle_is_named_as_the_app_reads_it",
    "the_readmes_document_the_channel_cli",
]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

STORE = ROOT / "src/store.rs"
TMUX = ROOT / "src/tmux.rs"
HOOKS = ROOT / "src/tmux/hooks.rs"
PACKAGER = ROOT / "scripts/package-macos.sh"
CHANNEL_CLI = ROOT / "scripts/operon-channel.sh"

MUTATIONS = {
    # --- no rebuild: the tests read these files when they run ---------------
    # R10: `dev` packages the development bundle, not the stable one.
    "channel-cli-packages-the-stable-bundle": (
        CHANNEL_CLI,
        'OPERON_FAST_PACKAGE=1 bash "$packager" --dev\n',
        'OPERON_FAST_PACKAGE=1 bash "$packager"\n',
    ),
    # R11: `dev` quits the development install, never the stable one.
    "channel-cli-quits-the-stable-install": (
        CHANNEL_CLI,
        '    bundle_id="local.operon.dev"\n',
        '    bundle_id="local.operon"\n',
    ),
    # R11: a cargo build started as the development install is not the stable
    # install's to quit.
    "channel-cli-quits-a-development-cargo-build-with-stable": (
        CHANNEL_CLI,
        '        if started_as_dev "$pid"; then\n          started=dev\n',
        '        if false; then\n          started=dev\n',
    ),
    # R11: and only `dev` says so, as in the app.
    "channel-cli-reads-another-value-as-the-development-install": (
        CHANNEL_CLI,
        '  [[ " $shown " =~ [[:space:]]OPERON_CHANNEL=dev[[:space:]] ]]\n',
        '  [[ " $shown " =~ [[:space:]]OPERON_CHANNEL=dev ]]\n',
    ),
    # The claim (rule 4): the README names the command a person types.
    "readme-names-a-command-that-does-not-exist": (
        ROOT / "README.md",
        "bash scripts/operon-channel.sh dev --build   # package",
        "bash scripts/operon-channel.sh nightly --build   # package",
    ),
    # --- one rebuild each ----------------------------------------------------
    # R1: either the executable name or the environment is enough.
    "install-needs-both-the-name-and-the-environment": (
        STORE,
        "        if named || requested == Some(DEV_CHANNEL_VALUE) {\n",
        "        if named && requested == Some(DEV_CHANNEL_VALUE) {\n",
    ),
    # R3: the development install's data is not the stable install's.
    "development-data-in-the-stable-directory": (
        STORE,
        '        Channel::Dev => (DEV_DATA_APPLICATION, ".operon-dev"),\n',
        '        Channel::Dev => (STABLE_DATA_APPLICATION, ".operon-dev"),\n',
    ),
    # R4: no earlier build's store is imported.
    "development-install-imports-the-earlier-store": (
        STORE,
        "pub(crate) fn legacy_app_data_files() -> Vec<PathBuf> {\n"
        "    if channel() == Channel::Dev {\n",
        "pub(crate) fn legacy_app_data_files() -> Vec<PathBuf> {\n"
        "    if false {\n",
    ),
    # R5: a tmux server of its own is what a running app hands tmux, not only
    # what the install says.
    "running-app-ignores-the-installs-tmux-server": (
        TMUX,
        "    } else {\n        install.tmux_socket()\n",
        "    } else {\n        None\n",
    ),
    # R7: the script hands the event to the pane's own script.
    "hook-script-never-hands-over": (
        HOOKS,
        '[ -x \\"$own\\" ]; then\\n  exec /bin/sh \\"$own\\"\\nfi\\n"',
        '[ -x \\"$own\\" ]; then\\n  :\\nfi\\n"',
    ),
    # R8: the development install leaves a file the stable install holds.
    "development-install-never-yields": (
        HOOKS,
        "    stable_data_file(data_file).is_some_and(|stable| {\n"
        "        hook_script_path(&stable, provider).is_file() && stable_hooks_enabled(&stable)\n",
        "    stable_data_file(data_file).is_some_and(|stable| {\n"
        "        false && hook_script_path(&stable, provider).is_file() && stable_hooks_enabled(&stable)\n",
    ),
    # R9: the bundle's executable is named what the app reads.
    "bundle-executable-named-something-the-app-does-not-read": (
        PACKAGER,
        'dev_executable_name="OperonDev"\n',
        'dev_executable_name="OperonDevelopment"\n',
    ),
    # R12: a test never rewrites the home of whoever runs the suite. The check
    # runs in a child whose home is a fixture, so this mutation costs nothing.
    "suite-rewrites-the-runners-home": (
        HOOKS,
        "    if suite_would_touch_the_real_home(home) {\n",
        "    if false {\n",
    ),
    # R13: a tmux the app starts is not told which pane the app was started
    # in — every one of the five variables.
    "one-identity-variable-is-still-handed-on": (
        TMUX,
        "    for key in PANE_IDENTITY_ENV_KEYS {\n        command.env_remove(key);\n",
        "    for key in PANE_IDENTITY_ENV_KEYS.into_iter().skip(1) {\n        command.env_remove(key);\n",
    ),
}

# Nine more, one rebuild each, for a machine with the time (see the top).
MORE = {
    # R4: no lock outside its own directory, or it could not run beside stable.
    "development-install-takes-the-earlier-builds-lock": (
        STORE,
        "pub(crate) fn legacy_brand_instance_lock_file() -> Option<PathBuf> {\n"
        "    if channel() == Channel::Dev {\n",
        "pub(crate) fn legacy_brand_instance_lock_file() -> Option<PathBuf> {\n"
        "    if false {\n",
    ),
    # R5: a tmux server of its own.
    "development-sessions-on-the-default-tmux-server": (
        STORE,
        "            Self::Dev => Some(DEV_TMUX_SOCKET),\n",
        "            Self::Dev => None,\n",
    ),
    # R6: the pane says which install started it.
    "development-pane-does-not-carry-the-channel": (
        TMUX,
        "    if channel() == Channel::Dev {\n"
        "        variables.push((CHANNEL_ENV, DEV_CHANNEL_VALUE.to_owned()));\n",
        "    if false {\n"
        "        variables.push((CHANNEL_ENV, DEV_CHANNEL_VALUE.to_owned()));\n",
    ),
    # R7: a file that cannot be run is not handed the event.
    "hook-script-hands-over-to-a-file-it-cannot-run": (
        HOOKS,
        ' && [ -x \\"$own\\" ]; then',
        ' && [ -f \\"$own\\" ]; then',
    ),
    # R8: but not when the stable install's hooks are off.
    "yields-to-a-stable-install-with-hooks-off": (
        HOOKS,
        "        hook_script_path(&stable, provider).is_file() && stable_hooks_enabled(&stable)\n",
        "        hook_script_path(&stable, provider).is_file()\n",
    ),
    # R8: nor when there is no stable script for that CLI.
    "yields-to-a-stable-install-that-is-not-there": (
        HOOKS,
        "        hook_script_path(&stable, provider).is_file() && stable_hooks_enabled(&stable)\n",
        "        stable_hooks_enabled(&stable)\n",
    ),
    # R8: and the stable install never yields.
    "stable-install-yields-too": (
        HOOKS,
        "fn stable_install_holds(data_file: &Path, provider: CliProvider) -> bool {\n"
        "    if channel() != Channel::Dev {\n",
        "fn stable_install_holds(data_file: &Path, provider: CliProvider) -> bool {\n"
        "    if false {\n",
    ),
    # R13: a tmux the app starts is not told which pane the app was started in.
    "tmux-is-handed-the-identity-of-the-pane-the-app-was-started-in": (
        TMUX,
        "    forget_pane_identity(&mut command);\n    if let Some(socket) = tmux_socket() {\n",
        "    if let Some(socket) = tmux_socket() {\n",
    ),
    # R14: the real home through a link is still the real home.
    "home-through-a-link-is-not-the-real-home": (
        HOOKS,
        "    let resolved = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());\n",
        "    let resolved = |path: &Path| path.to_path_buf();\n",
    ),
}
if os.environ.get("OPERON_362_EVERY_MUTATION"):
    MUTATIONS.update(MORE)

sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
