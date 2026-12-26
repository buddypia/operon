#!/usr/bin/env node

/**
 * worktree-session-owner-guard.mjs - PreToolUse Edit|Write|MultiEdit|Bash Hook
 *
 * In multi-session environments, enforces that an AI session **only edits and commits files
 * within worktrees created by its own session**. If the `.session-owner` sidecar of the worktree
 * where target file/commit belongs mismatches current session (`data.session_id`), denies execution.
 *
 * Policy SSOT: internal-rule (worktree-session-ownership.md).
 * Sidecar recording: worktree-owner-tracker.mjs (PostToolUse Bash).
 *
 * 2-Layer Defense :
 *   Layer 1 — cwd-confinement (deterministic, orphan-proof, session_id agnostic, PRIMARY):
 *     Target worktree ≠ cwd worktree → deny. No sidecar required → no orphan loopholes.
 *     cwd is main repo (outside worktree) while target is worktree → deny.
 *   Layer 2 — ownership **lease** (SECONDARY, defends against another *live* session in the same worktree):
 *     `.session-owner` holds a different session id **and the lease is still fresh** → deny.
 *     An expired lease is adopted here (`claimOwnerLease`) and the edit proceeds.
 *
 * Why Layer 2 is a lease:
 *   The old Layer 2 denied whenever the owner differed and advised "delegate to the session that
 *   created this worktree". Once that session was gone there was nobody to delegate to, and the only
 *   way out was hand-editing the sidecar — the worktree stayed blocked forever. With a lease a live
 *   session is still blocked, and an abandoned worktree frees itself after the TTL.
 *   TTL and renewal rules SSOT: `.cli/lib/worktree-owner-lease.mjs`.
 *
 *   Deleting Layer 2 would be a smaller change, but it would leave the **default setup unguarded**:
 *   Layer 1 only denies when `cwdWt !== null`, so it decides nothing for a session whose cwd is the
 *   main clone root (the usual starting point). In that setup Layer 2 is the only thing standing
 *   between a session and another session's worktree.
 *
 * Behavior:
 *   - tool is not Edit|Write|MultiEdit|Bash → passthrough
 *   - target not under .worktrees/ (main repo file) → passthrough (worktree-policy-guard domain)
 *   - target in another repository's .worktrees/ → passthrough: its owner is that repository's
 *     hooks, and claiming a lease there would write into it (change 135)
 *   - `.tmp/create-pr-active` exists → passthrough (ship/create-pr carve-out)
 *   - Bash is not `git commit` / is `--dry-run` → passthrough (default `session_owner_scope: "commit"`)
 *   - opt-in `session_owner_scope: "all_bash"` (worktree-policy.json): every Bash command is checked
 *     against every worktree it touches (see `bashTargets`):
 *       · where it runs — cwd, each `cd`, cumulative `git -C` / `make -C` → Layer 1 + Layer 2
 *       · path arguments and redirect targets resolving into a worktree (`../other/src`,
 *         `--manifest-path`, absolute paths) → Layer 2 only (a live foreign lease denies)
 *       · the `git commit` target → exactly as in the `commit` scope
 *     Change 388: a call that only reads (`ONLY_READS_RE`, `PASSES_ON_RE`) may name any worktree, by
 *     `git -C` or as an argument; only where the shell stands and what it writes are checked. The
 *     lease is there to keep two sessions' edits apart, and the Read tool, which this guard does not
 *     see, shows the same files. The whole call, not one command of it: `find ../theirs | xargs rm`
 *     hands what was read to a command that names no worktree itself. A `cd` to a spelled-out
 *     directory is checked for where it goes, not for where it starts, so a session can leave a
 *     worktree that another one has taken over.
 *     all_bash never claims, renews or adopts a lease for non-commit commands — only the commit /
 *     edit paths (and worktree-owner-tracker) do, so `ls .worktrees/other` from trunk cannot take
 *     over a worktree. A command the scanner cannot parse is denied (fail closed when opted in).
 *   - Bash "where it runs" starts from `commandCwd` when the adapter provides it (Antigravity
 *     `toolCall.args.Cwd`), else `cwd` — shared `withCommandCwd` (lib/utils.mjs)
 *   - Layer 1: cwd worktree ≠ target worktree → **deny**
 *   - Layer 2: same worktree, foreign owner, **fresh lease** → **deny**; expired → adopt + passthrough
 *   - error → passthrough (internal-rule fail-open)
 */

import { realpathSync } from 'node:fs';
import { join, relative, isAbsolute } from 'node:path';
import {
  readStdin,
  output,
  safeHookMainWithProfile,
  resolveProjectDir,
  withCommandCwd,
  canonicalizePath,
  isDirectInvocation,
} from '../lib/utils.mjs';
import {
  claimOwnerLease,
  formatLeaseRemaining,
  readOwnerLease,
} from '../lib/worktree-owner-lease.mjs';
import { HookOutput } from '../lib/hook-output.mjs';
// Worktree root evaluation SSOT .
import { repositoryOf, resolveWorktreeRoot } from '../lib/worktree-path.mjs';
import { extractApplyPatchFilePaths } from '../lib/apply-patch-paths.mjs';
import { commitTargets } from '../lib/git-commit-target.mjs';
import { commandText, isInside, pathArgs, walkSegments } from '../lib/bash-segments.mjs';
import { loadWorktreePolicy } from '../lib/trunk-branch.mjs';
// The create-pr carve-out below is a lease with a TTL, not a permanent switch .
import { isCreatePrLeaseActive } from '../lib/create-pr-lease.mjs';

/**
 * Reads first line (session_id) of worktree's `.session-owner`. Returns null on failure/absence/empty.
 * Thin alias kept for callers that only need the id — freshness lives in `readOwnerLease`.
 */
export function readSessionOwner(worktreeRoot) {
  return readOwnerLease(worktreeRoot).owner;
}

function toAbs(raw, baseDir) {
  if (!raw || typeof raw !== 'string') return null;
  return isAbsolute(raw) ? raw : (baseDir ? join(baseDir, raw) : raw);
}

/**
 * Resolves absolute file path for Edit|Write|MultiEdit target (single).
 */
export function editTargetPath(toolName, toolInput, baseDir) {
  if (toolName === 'apply_patch') {
    const paths = extractApplyPatchFilePaths(toolInput?.command, baseDir);
    return paths.find((p) => resolveWorktreeRoot(p)) || paths[0] || null;
  }
  if (!['Edit', 'Write', 'MultiEdit'].includes(toolName)) return null;
  return toAbs(toolInput?.file_path, baseDir);
}

/** Bash scope from worktree-policy.json: 'commit' (default) or 'all_bash' (opt-in). */
export function sessionOwnerScope(policy) {
  return policy?.session_owner_scope === 'all_bash' ? 'all_bash' : 'commit';
}

/** A target of the commit / edit paths: both layers, and the lease is claimed on pass. */
const OWNING = { layer1: true, claim: true };

/** Commands that only read or print what they name, without the options that write a file or run a program. */
const ONLY_READS_RE = new RegExp(
  `^(?:${[
    String.raw`(?:ls|cat|head|tail|wc|stat|du|df|grep|diff|echo|printf|test|\[\[?)`,
    String.raw`sed -n (?:\d+(?:,(?:\d+|\$))?p;?)+(?![\s\S]*\s-)`, // a later `-i` edits (GNU sed)
    String.raw`rg(?![\s\S]*\s(?:--(?:pre|hostname-bin|search-zip)|-[a-zA-Z]*z))`,
    String.raw`find(?![\s\S]*\s-(?:delete|exec|ok|fprint|fls))`,
    String.raw`git (?:status|log|diff|show|rev-parse|rev-list|merge-base|ls-files|blame|branch --show-current)(?![\s\S]*\s--(?:out|ext))`,
  ].join('|')})(?=\\s|$)`,
);

/** Commands that pass on, choose between or say beside it what the others print: none does anything to a file. */
const PASSES_ON_RE = new RegExp(
  `^(?:${[
    String.raw`(?:for|select|read|cut|tr|nl|jq|seq|basename|dirname|realpath|pwd|date|uptime|sleep|true|false|:|break|continue|exit)`,
    String.raw`(?:sort|uniq)(?: -[a-np-zA-Z]+)*$`, // `sort -o x` and `uniq in x` write x
    String.raw`git (?:worktree list|ls-remote|fetch|branch(?= (?:--list|--contains|-[arv]+))(?: (?:--(?:list|contains)|-[arv]+|[^-\s]\S*))+$)`,
    String.raw`gh(?: -R \S+)? (?:pr|run|issue) (?:view|list|checks)`,
    String.raw`awk(?: -F ?\S+)?(?= [^-])(?![\s\S]*(?:[>|@]|system))`,
  ].join('|')})(?=\\s|$)`,
);

/** Can this command do nothing to what the others read? */
function isHarmless({ isCd, words, opaque }) {
  if (opaque) return false;
  const text = commandText(words);
  return isCd || !words.length || ONLY_READS_RE.test(text) || PASSES_ON_RE.test(text);
}

/** The part of one command that can change a worktree: where it runs, what it names, what it writes. */
function acting(seg, onlyReads) {
  if (seg.isCd && seg.cdTo) return { ...seg, cwd: null };
  if (!onlyReads) return seg;
  return { ...seg, words: [], dirs: [], redirects: seg.redirects.filter(({ writes }) => writes) };
}

/**
 * Every path a Bash command acts on, for the opt-in `all_bash` scope (semantics in the header).
 * Unlike an earlier version — which returned the first `cd` / `-C` match — this
 * walks every simple command, so `cd .worktrees/mine && git -C .worktrees/theirs add .` reports
 * both worktrees. Throws ShellParseError.
 *
 * @returns {Array<{path: string, layer1: boolean, claim: boolean, action: string}>}
 */
export function bashTargets(cmd, cwd, baseDir) {
  const out = [];
  const add = (path, layer1) => path && out.push({ path, layer1, claim: false, action: 'command' });
  const segs = walkSegments(cmd, baseDir);
  const onlyReads = segs.every(isHarmless);
  for (const seg of segs) {
    const act = acting(seg, onlyReads);
    for (const dir of [act.cwd, act.cdTo, ...act.dirs]) add(dir, true);
    for (const { path } of pathArgs(act, seg.cwd)) add(path, false);
  }
  out.push(...commitOwnership(cmd, cwd, baseDir));
  return out;
}

/**
 * Every directory the command's commit may land in, as owning targets. An unknown target adds the
 * start directory: that is the worktree a commit the model cannot follow most plausibly lands in.
 */
function commitOwnership(cmd, cwd, baseDir) {
  const start = cwd || baseDir;
  const t = commitTargets(cmd, start);
  if (!t) return [];
  const dirs = t.unknown ? [...t.bases, start] : t.bases;
  return dirs.map((path) => ({ path, ...OWNING, action: 'commit' }));
}

/**
 * Targets of a Bash call under the configured scope. The scope switch costs one small JSON read per
 * Bash call; the default ('commit') then decides exactly as before — a non-commit command has no
 * target and passes through.
 */
function bashCommandTargets(data, projectDir, baseDir) {
  const cmd = data.tool_input?.command;
  if (sessionOwnerScope(loadWorktreePolicy(projectDir)) === 'all_bash') {
    return bashTargets(cmd, data.cwd, baseDir);
  }
  return commitOwnership(cmd, data.cwd, baseDir);
}

function withCanonicalCwd(data) {
  return typeof data?.cwd === 'string' && data.cwd ? { ...data, cwd: canonicalizePath(data.cwd) } : data;
}

/** `realpathSync.native` when the path exists — it returns the case stored on disk. */
function onDiskPath(p) {
  try {
    return realpathSync.native(p);
  } catch {
    return p;
  }
}

/**
 * Groups this repository's worktree targets by root; flags are OR-ed (any owning use of a worktree
 * owns it). A worktree under another repository's `.worktrees/` is not this guard's (change 135).
 */
function byWorktree(targets, projectDir) {
  // On-disk case, as `repositoryOf` answers: a project directory typed in another case must still
  // contain this repository's worktrees (review of 135).
  const project = onDiskPath(canonicalizePath(projectDir));
  const home = repositoryOf(project);
  const map = new Map();
  for (const t of targets) {
    const root = t.path ? resolveWorktreeRoot(canonicalizePath(t.path)) : null;
    if (!root) continue; // main repo files / non-worktree targets are worktree-policy-guard's domain
    // Ours when it lies inside the project — whatever its `.git` file says, so a renamed main
    // checkout keeps the check — or when its main checkout is the project's (a project root given
    // as a subdirectory, or as a worktree outside `.worktrees/`). Both sides are on-disk case.
    if (!isInside(onDiskPath(root), project) && repositoryOf(root) !== home) continue;
    const prev = map.get(root);
    map.set(
      root,
      prev
        ? { layer1: prev.layer1 || t.layer1, claim: prev.claim || t.claim, action: prev.claim ? prev.action : t.action }
        : { ...t },
    );
  }
  return map;
}

export async function run(rawData) {
  try {
    const toolName = rawData?.tool_name || '';
    if (!['Edit', 'Write', 'MultiEdit', 'apply_patch', 'Bash'].includes(toolName)) {
      return HookOutput.passthrough();
    }
    // Bash starts where the command runs (commandCwd); the start dir is canonical (`..` folded,
    // symlinks resolved) so `<wt>/../other` is judged as `other`, and matches canonical targets.
    const data = withCanonicalCwd(withCommandCwd(rawData));

    const sessionId = data?.session_id;

    const projectDir = resolveProjectDir(rawData);
    // Ship / create-pr flows legitimately manipulate worktree paths → carve-out
    if (isCreatePrLeaseActive(projectDir)) {
      return HookOutput.passthrough();
    }

    const baseDir = data?.cwd || canonicalizePath(projectDir);
    let targets;
    if (toolName === 'Bash') {
      try {
        targets = bashCommandTargets(data, projectDir, baseDir);
      } catch (err) {
        // Only the opted-in all_bash scope parses the command; fail closed there.
        return HookOutput.deny(
          `[Session Owner Guard] Refused: this command cannot be analysed (${err?.message || err}).\n` +
            'Instead: put it in .tmp/<name>.sh and run: bash .tmp/<name>.sh',
        );
      }
    } else {
      targets = [{ path: editTargetPath(toolName, data.tool_input, baseDir), ...OWNING, action: 'edit' }];
    }

    for (const [wtRoot, t] of byWorktree(targets, projectDir)) {
      const denied = checkWorktree(wtRoot, { data, projectDir, sessionId, ...t });
      if (denied) return denied;
    }
    return HookOutput.passthrough();
  } catch {
    return HookOutput.passthrough();
  }
}

/**
 * Layer 1 (when `layer1`) + Layer 2 for one worktree root. Returns a deny output, or null to
 * continue. The lease is claimed on pass only when `claim` (commit / edit targets).
 *
 * A refusal says what was refused and why on its first line, and what to do instead on its second
 * (change 388): it costs the session a turn.
 */
function checkWorktree(wtRoot, { data, projectDir, sessionId, action, layer1, claim }) {
  const project = onDiskPath(canonicalizePath(projectDir));
  const main = repositoryOf(project) ?? project;
  const name = (root) => (isInside(root, main) ? relative(main, root) : root);
  const readIt = `only read it (git -C ${wtRoot} status|log|diff, ls, cat, grep), in a call that does nothing else`;
  const leave = `run \`cd ${main}\` on its own`;

  // ── Layer 1: cross-worktree confinement (deny only when cwd is *another* worktree) ──
  const cwdWt = resolveWorktreeRoot(data?.cwd || '');
  if (layer1 && cwdWt !== null && cwdWt !== wtRoot) {
    return HookOutput.deny(
      `[Session Owner Guard] Refused: this ${action} acts in the worktree ${name(wtRoot)}, but this shell is in ${name(cwdWt)}.\n` +
        `Instead: ${action === 'command' ? readIt : `${action} in this shell's own worktree`}, or first ${leave} and then repeat the ${action}.`,
    );
  }

  // ── Layer 2: ownership lease (defends against another *live* session in the same worktree) ──
  if (!sessionId || typeof sessionId !== 'string') return null;
  const lease = readOwnerLease(wtRoot);
  if (lease.owner && lease.owner !== sessionId && lease.fresh) {
    // A future mtime (clock moved back, file restored) never expires, so waiting is no advice there.
    const until = lease.skewed
      ? 'its recorded time is in the future, so it does not expire: check the system clock'
      : `its lease ${formatLeaseRemaining(lease.ageMs)} or ends with that session`;
    return HookOutput.deny(
      `[Session Owner Guard] Refused: this ${action} acts in the worktree ${name(wtRoot)}, which another live session holds (${lease.owner.slice(0, 12)}…; ${until}).\n` +
        `Instead: ${cwdWt === wtRoot ? leave : readIt}, and work in a worktree of your own ` +
        '(make wt.new BR=feature/<task>). Do not edit .session-owner.',
    );
  }
  // Mine, unowned, or expired: renew or adopt, then pass. A takeover is recorded in the sidecar
  // as a `# adopted …` line below line 1.
  if (claim) claimOwnerLease(wtRoot, null, sessionId);
  return null;
}

if (!globalThis.__HOOK_ORCHESTRATOR__ && isDirectInvocation(import.meta.url)) {
  safeHookMainWithProfile('worktree-session-owner-guard', async () => {
    const data = await readStdin();
    return output(await run(data));
  });
}
