#!/usr/bin/env node

/**
 * _run-guards.mjs — several PreToolUse guards in one process, for .claude/settings.json (change 385).
 *
 * Usage: node .cli/_run-guards.mjs <guard> [<guard> …]
 *   <guard>  a repo-relative `.cli/hooks/<name>.mjs`, as the other CLIs' hooks.json name it.
 *            `git:<path>` runs it only when the command could start git: it spells `git` once quotes,
 *            escapes and line continuations fall away, or holds an expansion (`$`, a backtick) that
 *            could. Those guards were registered behind `if: "Bash(git *)"`; this is never narrower.
 *
 * Every Bash call used to start one node per guard, and each one loaded the same libraries again.
 * This hands one payload to each guard's `run()` in the order given. The guards are unchanged and
 * still run alone (Codex and Antigravity call them through `_cli-dispatch.mjs`).
 *
 * It keeps what `safeHookMainWithProfile` and `output` do for a guard that runs alone: the inherited
 * repository pointers are dropped, a disabled guard is skipped, and evaluations and denials are
 * recorded under the guard's own name. A guard that cannot be loaded, or throws, is skipped and never
 * takes the others with it — as when each was a process of its own.
 *
 * Any `deny` denies the call, and every guard's reason is reported.
 */
import { dirname, basename, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { INHERITED_REPOSITORY_POINTERS, isDirectInvocation, readStdin } from './lib/utils.mjs';
import { joinLineContinuations } from './lib/hook-anchors.mjs';
import { isHookEnabled } from './lib/hook-flags.mjs';

const HOOKS_DIR = resolve(dirname(fileURLToPath(import.meta.url)), 'hooks');
const GIT_ONLY = 'git:';
const MAY_RUN_GIT = /git|[$`]/i;
const bareText = (command) => joinLineContinuations(command).replace(/["'\\]/g, '');

/** One answer out of many, the way Claude Code reads parallel hooks: a deny wins, reasons add up. */
export function mergeOutputs(outputs) {
  const said = outputs.filter((o) => o && Object.keys(o).length > 0);
  if (said.length < 2) return said[0] ?? {};
  const denials = said.filter((o) => o.hookSpecificOutput?.permissionDecision === 'deny');
  if (denials.length > 0) {
    const reasons = denials.map((o) => o.hookSpecificOutput.permissionDecisionReason);
    return {
      hookSpecificOutput: {
        ...denials[0].hookSpecificOutput,
        permissionDecisionReason: reasons.join('\n\n'),
      },
    };
  }
  const merged = Object.assign({}, ...said);
  const messages = said.map((o) => o.systemMessage).filter(Boolean);
  if (messages.length > 0) merged.systemMessage = messages.join('\n\n');
  return merged;
}

async function loadTelemetry() {
  try {
    return await import('../.claude/scripts/lib/governance-writer.mjs');
  } catch {
    return null;
  }
}

export async function runGuards(specs, data) {
  const command = data?.tool_input?.command;
  const mayRunGit = typeof command !== 'string' || MAY_RUN_GIT.test(bareText(command));
  const telemetry = await loadTelemetry();
  const event = process.env.CLAUDE_HOOK_EVENT_NAME || '';
  const outputs = [];
  for (const spec of specs) {
    const gitOnly = spec.startsWith(GIT_ONLY);
    if (gitOnly && !mayRunGit) continue;
    const file = basename(spec);
    const id = file.replace(/\.mjs$/, '');
    if (!isHookEnabled(id)) continue;
    try {
      const { run } = await import(resolve(HOOKS_DIR, file));
      telemetry?.recordHookEvaluations([{ id }], event);
      const result = await run(data);
      telemetry?.recordFiringIfDenyBlock(id, result, event);
      outputs.push(result);
    } catch {
      // Skipped: the other guards still have to answer.
    }
  }
  return mergeOutputs(outputs);
}

if (isDirectInvocation(import.meta.url)) {
  globalThis.__HOOK_ORCHESTRATOR__ = true; // the guards must not read stdin themselves
  for (const pointer of INHERITED_REPOSITORY_POINTERS) delete process.env[pointer];
  console.log(JSON.stringify(await runGuards(process.argv.slice(2), await readStdin())));
}
