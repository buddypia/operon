#!/usr/bin/env python3
"""The mutation sweep for change 327: opened outside a terminal, Operon reads
the login shell's PATH through a file, puts it first, gives up within its
timeout without waiting on a pipe, tells the person when it could not, and
hands the PATH to agent sessions. Each mutation takes one of those away and a
`login_shell_path_327` test must refuse to pass.
Runner: scripts/mutation_sweep.py.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

RUN_SECONDS = 900

TESTS = ["login_shell_path_327", "includes_standard_macos_agent_install_locations"]
CHECKS = [["cargo", "test", "--locked", "--manifest-path", str(ROOT / "Cargo.toml"), "--", *TESTS]]

MAIN = ROOT / "src/main.rs"
EXEC = ROOT / "src/exec.rs"
TMUX = ROOT / "src/tmux.rs"

MUTATIONS = {
    # Requirement 1.
    "the shell's PATH is read but not used": (
        MAIN,
        "            (merged_command_path(&shell, started_with, fixed), None)",
        "            let _ = shell;\n            (merged_command_path(&[], started_with, fixed), None)",
    ),
    "the file is created first, so noclobber refuses it": (
        MAIN,
        "    let file = directory.join(\"env\");\n",
        "    let file = directory.join(\"env\");\n    let _ = fs::write(&file, b\"\");\n",
    ),
    "a decoy line ending in PATH= is taken": (
        MAIN,
        "        .find_map(|line| line.strip_prefix(\"PATH=\"))",
        "        .find_map(|line| line.split_once(\"PATH=\").map(|(_, path)| path))",
    ),
    # The safety review's finding: the env dump passes through an owner-only directory.
    "the environment's directory is readable by others": (
        MAIN,
        "            .mode(0o700)",
        "            .mode(0o755)",
    ),
    # Requirement 2.
    "the started-with PATH leads": (
        MAIN,
        "    for path in shell.iter().chain(started_with).chain(fixed) {",
        "    for path in started_with.iter().chain(shell).chain(fixed) {",
    ),
    "duplicates are kept": (
        MAIN,
        "        if !path.as_os_str().is_empty() && !paths.contains(path) {",
        "        if !path.as_os_str().is_empty() {",
    ),
    # Requirement 3.
    "tcsh is handed -l beside other flags": (
        MAIN,
        "    if matches!(name, \"csh\" | \"tcsh\") {",
        "    if matches!(name, \"csh\") {",
    ),
    # Requirement 4.
    "a terminal start runs the shell anyway": (
        MAIN,
        "    if started_from_terminal {\n        return",
        "    if false && started_from_terminal {\n        return",
    ),
    # Requirement 5, and the claim the notice makes.
    "a failed read says nothing": (
        MAIN,
        "                reason = reason\n            )),\n        ),\n    }",
        "                reason = reason\n            )).filter(|_| false),\n        ),\n    }",
    ),
    "the notice no longer says the shell's PATH could not be read": (
        MAIN,
        "                \"シェルの PATH を読み取れませんでした（{reason}）。標準の場所（Homebrew など）だけで CLI を探します。\",",
        "                \"（{reason}）。標準の場所（Homebrew など）だけで CLI を探します。\",",
    ),
    "the timeout is not enforced": (
        EXEC,
        "        match poll_pause(poll_sleep, deadline) {\n            Some(next) => poll_sleep = next,\n            None => {\n                let _ = child.kill();",
        "        match poll_pause(poll_sleep, deadline).or(Some(poll_sleep)) {\n            Some(next) => poll_sleep = next,\n            None => {\n                let _ = child.kill();",
    ),
    "the shell's stdout is a pipe a daemon can hold": (
        EXEC,
        "        .stdout(Stdio::null())\n        .stderr(Stdio::null());\n    for pointer in INHERITED_REPOSITORY_POINTERS {\n        command.env_remove(pointer);\n    }\n    let mut child = command.spawn()?;",
        "        .stdout(Stdio::piped())\n        .stderr(Stdio::null());\n    for pointer in INHERITED_REPOSITORY_POINTERS {\n        command.env_remove(pointer);\n    }\n    let mut child = command.spawn()?;\n    let mut out = child.stdout.take();\n    let _ = std::io::copy(out.as_mut().unwrap(), &mut std::io::sink());",
    ),
    # Requirement 6.
    "sessions do not carry PATH": (
        TMUX,
        "        variables.push((\"PATH\", path.to_string_lossy().into_owned()));",
        "        let _ = path;",
    ),
}

# No __pycache__ left in scripts/ beside the runner.
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "scripts"))
import mutation_sweep  # noqa: E402

mutation_sweep.main(RUN_SECONDS, CHECKS, MUTATIONS)
