#!/usr/bin/env node

/**
 * worktree-policy-guard.mjs - PreToolUse Edit|Write (+ Bash, opt-in) Hook
 *
 * Blocks direct modifications on the main branch using tier-based allowlists.
 * Opt-in (`trunk_bash_allowlist.enabled: true` in the policy): on trunk, also blocks Bash commands
 * that are not on the target's allowlist (see "Trunk Bash allowlist" below). Default off — without
 * the key, Bash calls return before any git call.
 *
 * Policy SSOT: .claude/config/worktree-policy.json
 *
 * Behavior:
 *   - branch != main → passthrough (automatic pass when working inside worktrees)
 *   - hotfix/* / hotfix-* branch → passthrough (escape hatch)
 *   - main + Tier 1 (allowed) → passthrough
 *   - main + Tier 2 (worktree smoke test recommendation) → allowWithWarning
 *   - main + Tier 3 (others) → deny
 *   - detached or unreadable HEAD → evaluate tiers as protected (fail-closed — mirrors commit-guard
 *     unresolved_branch, internal-rule. Worktree-path targets and Tier 1 remain unaffected because they
 *     are exempted per-file below)
 *   - error or missing policy file → passthrough (fail-open to prevent self-blocking, internal-rule)
 *
 * Reference pattern: destructive-git-guard.mjs
 */

import { basename, dirname, join, relative, resolve, isAbsolute } from 'path';
import {
  readStdin,
  output,
  safeHookMainWithProfile,
  safeReadJson,
  resolveProjectDir,
  withCommandCwd,
  isDirectInvocation,
} from '../lib/utils.mjs';
import { HookOutput } from '../lib/hook-output.mjs';
import { extractApplyPatchFilePaths } from '../lib/apply-patch-paths.mjs';
import { isEscapeHatch, matchesGlob, requiresWorktree, WORKTREE_POLICY_REL } from '../lib/trunk-branch.mjs';
import { existsSync, readFileSync, realpathSync } from 'fs';
import { commandText, isDirectory, isInside, pathArgs, SUBST, toAbs, walkSegments } from '../lib/bash-segments.mjs';
import { repositoryOf, repositoryTop, resolveWorktreeRoot } from '../lib/worktree-path.mjs';

// Glob + escape-hatch matching live in trunk-branch.mjs (shared with commit-guard / trunk-start-warning
// through `requiresWorktree`); re-exported here for existing importers.
export { matchesGlob, isEscapeHatch };

export function classifyTier(relPath, policy) {
  const tier1Patterns = policy?.tiers?.tier1_main_allowed?.patterns ?? [];
  if (tier1Patterns.some((p) => matchesGlob(relPath, p))) return 1;

  const tier2Patterns = policy?.tiers?.tier2_worktree_code_main_verify?.patterns ?? [];
  if (tier2Patterns.some((p) => matchesGlob(relPath, p))) return 2;

  return 3;
}

/**
 * Extracts and normalizes file_path from Edit/Write/MultiEdit tools.
 *   - Relative path → joined with projectDir (guarantees absolute path)
 *   - Empty string / unsupported tools → empty array
 */
export function extractFilePaths(toolName, toolInput, projectDir = '') {
  if (!toolInput) return [];
  // Codex sends tool_name="apply_patch" + tool_input.command (patch text) on edits.
  if (toolName === 'apply_patch') {
    return extractApplyPatchFilePaths(toolInput.command, projectDir);
  }
  if (!['Edit', 'Write', 'MultiEdit'].includes(toolName)) return [];
  const raw = toolInput.file_path;
  if (!raw || typeof raw !== 'string') return [];
  const abs = isAbsolute(raw) ? raw : (projectDir ? join(projectDir, raw) : raw);
  return [abs];
}

/**
 * Validates whether policy object is in usable form.
 *   - Missing tiers / missing both pattern arrays → unusable (fail-open passthrough in run())
 */
export function isPolicyUsable(policy) {
  if (!policy || !policy.tiers) return false;
  const t1 = policy.tiers.tier1_main_allowed?.patterns;
  const t2 = policy.tiers.tier2_worktree_code_main_verify?.patterns;
  return Array.isArray(t1) || Array.isArray(t2);
}

/**
 * Determines whether file is under .worktrees/.
 *
 * @param {string} relPath - Normalized relative path based on projectDir
 * @returns {boolean}
 */
export function isWorktreeRelPath(relPath) {
  return typeof relPath === 'string' && relPath.startsWith('.worktrees/');
}

/**
 * Branch-level gate: should per-file tier evaluation run at all?
 *
 * Unresolved branch (null — a detached or unreadable HEAD) evaluates tiers, i.e. fails closed.
 * commit-guard fixed the identical class on 2026-08-24 (`unresolved_branch` → deny): an unresolved
 * signal is not evidence of safety. This sibling guard shares the same trunk-protection purpose, so
 * it mirrors the policy. Worktree files and Tier 1 paths stay unaffected (per-file exemptions in run()).
 *
 * Opt-in `enforce_worktree_all_branches: true` widens "protected" from trunk to every branch
 * (`requiresWorktree`); escape-hatch branches (hotfix/*) still pass.
 */
export function shouldEvaluateTiers(branch, policy) {
  if (!branch) return true;
  if (!requiresWorktree(branch, policy)) return false;
  if (isEscapeHatch(branch, policy)) return false;
  return true;
}

/** `git` prints no name for a detached HEAD. */
const branchName = (branch) => branch ?? 'a detached HEAD (protected like main)';
const NO_WORKTREE_YET = '(none yet: make wt.new BR=feature/<task>)';

function buildDenyMessage(relPath, branch) {
  return (
    `[Worktree Policy] Editing ${relPath} is refused on ${branchName(branch)}.\n` +
    `Instead: edit <worktree>/${relPath} ${NO_WORKTREE_YET}`
  );
}

// ── Trunk Bash allowlist (opt-in) ────────────────────────────────────────────────────────────
//
// The mechanism lives here; the list is defined in `.claude/config/worktree-policy.json`:
//
//   "trunk_bash_allowlist": { "enabled": true, "patterns": ["git\\s+status", "make\\s+wt\\.[\\w.-]+", …],
//                             "checked": ["sed", "awk", "mkdir"], "summary": "git reads, …",
//                             "instead": [["git\\s+pull", "git pull --ff-only …"], …] }
//
// Each pattern is a regex *source* judged against one simple command at a time, after env
// assignments, reserved words (`then` …), wrappers (`env`, `sudo`, `command`, `time`, `xargs` …),
// redirects and git global options are removed. The guard anchors it on both sides —
// `^(?:<pattern>)(?=\s|$)` — so a pattern names whole command words: `ls` does not admit `lsof`,
// and a pattern cannot match in the middle of a command. A script of this project given by its
// absolute path is judged by its relative one. `checked` names the commands whose arguments this
// guard reads itself (rule 2). They are not patterns, because an older guard would admit them whole:
// a session started in a worktree runs that worktree's guard, with the policy of the main checkout.
// `summary` and `instead` (first words of a refused command, as a regex → what to run) only word the
// refusal; `{worktree}` stands for the worktree the command names and `{there}` for the command run
// in it, which is also what is said with no entry.
//
// A command runs when 1 or 2 holds in every directory it may run in. Which those are, and when a
// `cd` in front of it is certain, is `walkSegments`' to say (bash-segments.mjs): since change 388 a
// `cd` to a directory that exists is, joined by `;` or a newline as by `&&`.
//
//   1. It is not trunk work, whatever it is:
//      - Its effective directory (that directory, then cumulative `git -C` / `make -C` / `env -C`) is
//        inside an existing linked worktree under `.worktrees/`, **and** none of its path-valued
//        arguments or redirect targets resolves into the trunk checkout (the project root outside
//        `.worktrees/`) or fails to resolve. `cd .worktrees/x && rm -rf ../..`, `git -C .worktrees/x
//        -C ../.. reset --hard`, `git -C .worktrees/x --work-tree=../.. …` and `make -C .worktrees/x
//        -f ../../Makefile` are therefore judged as trunk commands.
//      - Change 135: the same, with the effective directory outside the project root and inside
//        *another* git repository. A repository is named by its main checkout (`repositoryOf`: the
//        nearest `.git`, followed through a linked worktree's `gitdir:` file), so this repository's
//        own worktrees — under `.worktrees/` or anywhere else — and a repository that contains the
//        project are not "another". That repository's work is governed by its own hooks. The path
//        check is the same, so `cd ../other && rm -rf ../operon/src` is still a trunk command. Not
//        exempt: a directory in no repository (`/tmp`, `$HOME` — while they hold no `.git`), a
//        directory that does not exist, and `~`-paths (unresolved, as everywhere).
//      Directories and paths are compared after realpath, so a symlink inside a worktree that points
//      at the trunk does not exempt. A path word with `..` plus brace/glob characters is unresolvable.
//   2. It is listed, or runs nothing (`cd x`, `x=1`, `done`), and writes only where it may. A listed
//      command may run on the trunk with any argument, so in a worktree they may be computed (change
//      388). Written are its redirect targets (not `2>&1` or /dev/null), the file of `time -o` and what
//      `mkdir` makes; each must resolve into a linked worktree, or the trunk's own `.tmp/` (ignored
//      by git), or — from a shell that is itself outside the trunk, as in 1 — anywhere but the trunk.
//      - `sed` and `awk` run a program: they are admitted only where the guard can read all of it and
//        it does no more than print. A `$x` in it is taken for a number, unless the command spells out what `x` holds.
//        Unquoted braces (`{-n,-i}`) are refused there and in `git config` / `git branch`.
//      - `git fetch` / `pull` / `ls-remote` start a transport program that git's own options name
//        (`-c core.sshCommand=…`) or another repository's config does (`-C`, `--git-dir`). Admitted
//        with no option in front, or with `-C` to this repository: its root or a linked worktree.
//      - A `PATH`, `TMPDIR`, `PYTHON*` or `RIPGREP_CONFIG_PATH` assignment picks the program or where
//        it writes (change 239), so it is refused on trunk; inherited from the session, it is not seen.
//
// Denied in every directory: any `GIT_*=` / `CDPATH=` assignment or export (they move what git / cd
// act on), and `env -S '<cmd>'`.
// What is *not* enforced: file-writing options of a listed command (`find -delete`,
// `git log --output=f`). Exclude those in the pattern itself (negative lookahead).
// Commands inside `$( … )`, backticks and unquoted-delimiter heredoc bodies are judged as their
// own segments. A command the scanner cannot parse safely (nesting deeper than MAX_NESTING) is
// denied — fail closed, because the target opted in.
//
// Threat model: an honest agent that over-generalises ("just run it here"), not a malicious one.
// A static allowlist cannot fence a shell completely, and does not try to. Known limits: interpreter
// payloads and scripts (`bash -c`, `node -e`, `python -c`, a script path) are opaque; so are write-by-
// argument tools (`dd of=`) and a word that is a bare substitution (`rm $(cat f)`); allowlisted tools
// that execute project config (make targets, cargo build scripts) run whatever that config says; an
// inherited `CDPATH` (set outside the command) changes `cd`; git global options are stripped before
// matching, so `git -c core.sshCommand=…` in front of a listed `git push` or `git log` runs the
// program it names. Keep such commands off the allowlist rather than relying on the guard to see
// inside them.

/**
 * Compiles the opt-in allowlist. Returns null when the target has not opted in (the default), so
 * the caller can pass through without doing any work. Invalid regex sources are dropped (stricter,
 * never looser).
 * @returns {RegExp[]|null}
 */
export function compileTrunkBashAllowlist(policy) {
  const cfg = policy?.trunk_bash_allowlist;
  if (!cfg || cfg.enabled !== true) return null;
  const out = [];
  const list = (value) => (Array.isArray(value) ? value : []);
  const checked = list(cfg.checked).filter((name) => Object.hasOwn(CHECKS, name));
  for (const src of [...list(cfg.patterns), ...checked]) {
    if (typeof src !== 'string' || !src.trim()) continue;
    try {
      out.push(new RegExp(`^(?:${src})(?=\\s|$)`));
    } catch {
      /* invalid pattern — ignored */
    }
  }
  return out;
}

/** A linked worktree has a `.git` file (or directory) at its root. */
function hasGitEntry(wtRoot) {
  return existsSync(join(wtRoot, '.git'));
}

/**
 * Symlink-resolved path: the nearest existing ancestor goes through realpath, the not-yet-existing
 * remainder is appended. `.worktrees/x/link -> <trunk>` therefore resolves to the trunk.
 */
export function realPath(abs) {
  let head = abs;
  let tail = '';
  for (;;) {
    try {
      // `.native` returns the on-disk case: on a case-insensitive volume `/Users/x/DEV/operon` is
      // the trunk, and a string comparison against `/Users/x/dev/operon` would say it is not
      // (review of 135).
      return join(realpathSync.native(head), tail);
    } catch {
      const parent = dirname(head);
      if (parent === head) return abs;
      tail = join(basename(head), tail);
      head = parent;
    }
  }
}

// `place` below is `{ root, linked, allowlist, spelled }`: the project root after realpath, the test for
// a linked worktree, the compiled list, and whether the command puts text in a variable.

/**
 * Does `abs` reach the trunk checkout? True inside the project root outside `.worktrees/`, and for
 * any ancestor of the project root (`rm -rf` of a parent removes the trunk too).
 */
function isTrunkPath(abs, { root }) {
  if (isInside(root, abs)) return true;
  return isInside(abs, root) && !isWorktreeRelPath(relative(root, abs).replace(/\\/g, '/'));
}

/** The linked worktree under `.worktrees/` that holds `path`, or null. */
function worktreeHolding(path, { root, linked }) {
  if (!isInside(path, root) || isTrunkPath(path, { root })) return null;
  const wtRoot = resolveWorktreeRoot(path);
  return wtRoot && linked(wtRoot) ? wtRoot : null;
}

/** Is `dir` in a linked worktree or in another repository (rule 1 in the header)? */
function isOffTrunk(dir, place) {
  if (worktreeHolding(dir, place)) return true;
  const { root } = place;
  if (!existsSync(dir) || isInside(dir, root) || isInside(root, dir)) return false;
  // `other` is named by its main checkout, so this repository's own linked worktree — wherever it
  // lives — names a checkout that contains the project root, as does a repository containing the
  // project, and a project root given as a subdirectory still lies inside its own repository.
  const other = repositoryOf(dir);
  return other !== null && !isInside(root, other) && !isInside(other, root);
}

/** GIT_DIR / GIT_WORK_TREE / GIT_INDEX_FILE … and CDPATH redirect what a command acts on. */
const LOCATION_ENV_RE = /^(?:GIT_[A-Z_]+|CDPATH)$/;
// Unanchored: `GIT_{DIR=x,WORK_TREE=y}` (brace expansion) and `GIT_DIR+=x` name the same variables.
const LOCATION_ASSIGN_RE = /GIT_[A-Z_]*|CDPATH/;
const EXPORTING_RE = /^(?:export|declare|typeset|readonly|local)$/;
/** `PATH` picks the binary, `PYTHON*` the modules it imports, `TMPDIR` where `mktemp` creates, `RIPGREP_CONFIG_PATH` a file that can carry `--pre`. */
const STEERING_ENV_RE = /^(?:PATH|TMPDIR|PYTHON\w*|RIPGREP_CONFIG_PATH)$/;

/**
 * What a segment does that is refused in every directory, or undefined: a bare `GIT_DIR=x` statement
 * or `env -S '…'` changes or hides what later commands do, wherever it runs. A builtin's assignment
 * lasts for every later command (review of 135); any position, so `builtin export`, `noglob export`
 * and the like are caught too — an `echo export GIT_DIR=x` refused with them costs a retry, not a
 * trunk.
 */
function movesGit(seg) {
  if (seg.opaque) return 'env -S';
  const exports = seg.words.some((w) => EXPORTING_RE.test(w));
  const exported = exports && seg.words.find((w) => LOCATION_ASSIGN_RE.test(w));
  return seg.assigns.find((n) => LOCATION_ENV_RE.test(n)) ?? (exported ? LOCATION_ASSIGN_RE.exec(exported)[0] : undefined);
}

/** Text the shell fills in where a script stands: taken for a number. */
const COMPUTED_RE = /\$\{[^{}]*\}|\$\w+|\$\(\([^()]*\)\)|__SUBST__/g;

/** Does `command` put spelled-out text in `name`? A number counted by `$( … )` or a loop is not that. */
function spellsVariable(command, name) {
  const ways = [
    String.raw`(?<![\w$-])${name}\+?=(?!"\$\()(?:\$?["']|[A-Za-z_\\/.])`,
    String.raw`\bfor[ \t]+${name}[ \t]+in\b[^;\n]*["']`,
    String.raw`\bread\b[^;&|\n]*(?<![\w$])${name}(?!\w)[^;&|\n]*<<<`,
    String.raw`\bprintf[ \t]+-v[ \t]*${name}(?!\w)`,
  ];
  return new RegExp(ways.join('|')).test(command);
}

/** The program text of a sed or awk word, or null when it is not spelled out enough to read. */
function programText(word, literal, spelled) {
  if (!literal && [...word.matchAll(/\$\{?([A-Za-z_]\w*)/g)].some(([, name]) => spelled(name))) return null;
  const text = word.replace(literal ? SUBST : COMPUTED_RE, '0');
  return text === word || /[^\d\s]/.test(text) ? text : null;
}

/** A sed regex or replacement, or an awk regex, up to the delimiter `d`. No match where the GNU and BSD tools would end it differently: a delimiter, `\]` or `\\` in a bracket. */
const sedPart = (d) =>
  String.raw`(?:\\[^\n]|\[\^?\]?(?:\[:\w+:\]|\\[^\]\\\n]|(?!${d}|\[[.:=])[^\]\\\n])*\]|(?!${d})[^\\\n\[])*`;
const SED_ADDRESS = String.raw`(?:\d+(?:~\d+)?|\$|/${sedPart('/')}/[IM]*)`;
/** One sed command that only edits or prints the text: not `w`, `W`, `e`, `r`, nor `s///w` or `s///e`. */
const SED_COMMAND_RE = new RegExp(
  String.raw`[\s;]*(?:${SED_ADDRESS}\s*(?:,\s*(?:${SED_ADDRESS}|[+~]\d+)\s*)?)?(?:!\s*)*` +
    String.raw`(?:[{}]|[aic#][^\n]*|(?:[pPdDhHgGxnNzF=]|[lqQ]\s*\d*|[btT:]\s*[\w.-]*` +
    String.raw`|s([^\w\s\\])${sedPart(String.raw`\1`)}\1(?:\\[\s\S]|(?!\1)[^\\\n])*\1[gpiIMm\d]*` +
    String.raw`|y([^\w\s\\])(?:\\[\s\S]|(?!\2)[^\\\n])*\2(?:\\[\s\S]|(?!\2)[^\\\n])*\2)[ \t]*(?=[;}#\n]|$))`,
  'y',
);

/** Does `sed <args>` only print? Every option has to be one of these, wherever it stands. */
function sedOnlyPrints(args, literal, spelled) {
  const scripts = [];
  const operands = [];
  for (let i = 0; i < args.length; i++) {
    const script = /^(?:-[nErsu]*e|--expression=)([\s\S]*)$/.exec(args[i]);
    if (script) {
      const at = script[1] || args[i].startsWith('--') ? i : ++i;
      scripts.push(programText(script[1] || (args[at] ?? ''), literal[at], spelled));
    } else if (!args[i].startsWith('-') || args[i] === '-') {
      operands.push(programText(args[i], literal[i], spelled));
    } else if (!/^(?:-[nErsu]+|--(?:quiet|silent|posix|regexp-extended|separate|unbuffered))$/.test(args[i])) {
      return false;
    }
  }
  if (!scripts.length) scripts.push(operands[0] ?? null);
  if (scripts.includes(null)) return false;
  const text = scripts.join('\n');
  if (!/[wWe]/.test(text)) return true; // however a sed reads it, there is no command that writes or runs
  for (let at = 0; /[^\s;]/.test(text.slice(at)); at = SED_COMMAND_RE.lastIndex) {
    SED_COMMAND_RE.lastIndex = at;
    if (!SED_COMMAND_RE.test(text)) return false;
  }
  return true;
}

/** Strings, comments and regexes of an awk program: a `>` or `|` in them is text. */
const AWK_TEXT_RE = new RegExp(
  String.raw`"(?:\\[\s\S]|[^"\\\n])*"|#[^\n]*|(?<=(?:^|[(,~!&|{};=]|(?<!\\\r?)\n)[ \t]*)/${sedPart('/')}/`,
  'g',
);

/** Does `awk <args>` only print? Not with `system()`, a pipe, `print >`, `@load` or an option but `-F` and `-v`. */
function awkOnlyPrints(args, literal, spelled) {
  let at = 0;
  for (; args[at]?.startsWith('-') && args[at] !== '--'; at++) {
    if (!/^-[Fv]/.test(args[at])) return false;
    if (args[at].length === 2) at++;
  }
  if (args[at] === '--') at++;
  const program = at < args.length ? programText(args[at], literal[at], spelled) : null;
  if (program === null) return false;
  // A `/` left over divides, or opens a regex that was not recognised. Then what follows it may be
  // code where it was read as text, so the whole program has to hold nothing that can write.
  let code = program.replace(AWK_TEXT_RE, ' _ ');
  if (code.includes('/')) return !/[>|@]|\bsystem\b/.test(program);
  if (/["@]|\bsystem\b|(?<!\|)\|(?!\|)/.test(code)) return false;
  while (/\([^()]*\)/.test(code)) code = code.replace(/\([^()]*\)/g, ' _ '); // `print (a > b)` compares
  return !/\bprintf?\b[^;}]*>/.test(code);
}

/** What a `checked` command has to pass. What `mkdir` makes is judged as written (`filesWritten`). */
const CHECKS = { sed: sedOnlyPrints, awk: awkOnlyPrints, mkdir: () => true };

/** Does `git fetch` (or `pull`, `ls-remote`) run here with this repository's own config? See rule 2. */
function transportsAsConfigured(words, dir, root) {
  for (let i = 1; ; i += 2) {
    if (/^(?:fetch|pull|ls-remote)$/.test(words[i])) {
      return i === 1 || (dir !== null && repositoryOf(dir) === repositoryOf(root));
    }
    if (words[i] !== '-C') return false;
  }
}

/** Does the list admit this command, where `dir` is the directory it acts in (null: not known)? */
function isListed(seg, dir, { root, allowlist, spelled }) {
  const words = [...seg.words];
  if (/^(?:bash|python3|node)$/.test(words[0]) && isAbsolute(words[1] ?? '')) {
    const script = realPath(words[1]);
    if (isInside(script, root)) words[1] = relative(root, script);
  }
  const text = commandText(words);
  if (!allowlist.some((re) => re.test(text))) return false;
  if (seg.braced.some((braced, i) => braced && /^-|^\{(?:[^]*[{,])?-/.test(words[i]))) return false; // `{-C,x}` is an option
  if (/^(?:sed|awk|git\s+(?:config|branch))(?:\s|$)/.test(text) && seg.braced.includes(true)) return false;
  if (/^git\s+(?:fetch|pull|ls-remote)(?:\s|$)/.test(text) && !transportsAsConfigured(words, dir, root)) return false;
  const check = Object.hasOwn(CHECKS, words[0]) && CHECKS[words[0]];
  return !check || /^\S+ --(?:version|help)$/.test(text) || check(words.slice(1), seg.literal.slice(1), spelled);
}

/** The command with the words `xargs` adds to it, which nobody can read here: `git config core.worktree` then writes. */
function withAppended(seg) {
  if (!seg.appended) return seg;
  const add = (list, value) => [...list, value, value];
  return { ...seg, words: add(seg.words, '$_'), literal: add(seg.literal, false), braced: add(seg.braced, false) };
}

/** What a listed command writes, as `pathArgs` answers: its redirects, and what `mkdir` makes. */
function filesWritten(seg, cwd, dir) {
  const files = seg.redirects
    .filter(({ writes }) => writes)
    .map(({ target, literal }) => ({ word: target, path: toAbs(target, cwd, literal) }));
  if (seg.words[0] !== 'mkdir') return files;
  const made = seg.words.map((word, i) => ({ word, path: toAbs(word, dir, seg.literal[i]) }));
  return files.concat(made.slice(1).filter(({ word }) => !word.startsWith('-')));
}

function mayWrite(path, cwd, place) {
  if (!path) return false;
  const file = realPath(path);
  if (worktreeHolding(file, place) || isInside(file, join(place.root, '.tmp'))) return true;
  return cwd !== null && isOffTrunk(cwd, place) && !isTrunkPath(file, place);
}

/**
 * Why one entry of `walkSegments` is refused, as `{ cause, word, path }`, or null when it may run
 * (header). `word` is the word at fault and `path` what it resolves to:
 *   everywhere     it moves what git or `cd` acts on
 *   uncertain-cwd  it would run in one of the directories a `cd` may have left the shell in
 *   path           off the trunk, but `word` is computed or leads to the trunk; null when the
 *                  directory it runs in is what is computed
 *   write          listed, but it writes `word`
 *   steering       listed, but it assigns `word`
 *   unlisted       trunk work that is not listed
 */
function refusalOf(seg, place) {
  const moved = movesGit(seg);
  if (moved) return { cause: 'everywhere', word: moved };
  const cwd = seg.cwd && realPath(seg.cwd);
  const dir = seg.dirs.includes(null) || !seg.effectiveDir ? null : realPath(seg.effectiveDir);
  const offTrunk = dir !== null && isOffTrunk(dir, place);
  const strays = ({ path }) => !path || isTrunkPath(realPath(path), place);
  const stray = offTrunk ? pathArgs(seg, cwd, dir).find(strays) : undefined;
  if (offTrunk && !stray) return null;

  const run = withAppended(seg);
  const listed = seg.isCd || seg.words.length === 0 || isListed(run, dir, place);
  const steering = seg.assigns.find((n) => STEERING_ENV_RE.test(n));
  const written = filesWritten(run, cwd, dir).find(({ path }) => !mayWrite(path, cwd, place));
  if (listed && !steering && !written) return null;

  const elsewhere = seg.mayRunIn.some((d) => d && d !== seg.cwd && isOffTrunk(realPath(d), place));
  if (elsewhere) return { cause: 'uncertain-cwd' };
  if (offTrunk) return { cause: 'path', ...stray };
  if (dir === null) return { cause: 'path', word: null };
  if (listed && steering) return { cause: 'steering', word: steering };
  return listed ? { cause: 'write', ...written } : { cause: 'unlisted' };
}

/**
 * The first simple command of `cmd` that is not allowed on trunk, as `{ raw, cause, word, path, seg }`
 * (`refusalOf`), or null if all are. No git calls — the branch decision is made by the caller.
 * Throws ShellParseError.
 */
export function findDisallowedTrunkSegment(cmd, cwd, projectDir, allowlist, linked = hasGitEntry) {
  const place = { root: realPath(projectDir), allowlist, linked, spelled: (name) => spellsVariable(cmd, name) };
  for (const seg of walkSegments(cmd, cwd || projectDir)) {
    const refusal = refusalOf(seg, place);
    if (refusal) return { ...refusal, raw: seg.raw, seg };
  }
  return null;
}

/**
 * The branch checked out in `projectDir`, read from its HEAD file: `git branch --show-current` with a
 * 2 s limit ran out of time under load and refused what the branch allows (change 388). null — a
 * detached HEAD, or one this cannot read — fails *closed* (shouldEvaluateTiers(null) === true).
 */
function currentBranch(projectDir) {
  try {
    const top = repositoryTop(projectDir);
    const entry = join(top, '.git');
    // In a linked worktree `.git` is a file that names the directory holding its HEAD.
    const gitDir = isDirectory(entry) ? entry : resolve(top, /^gitdir:\s*(.+?)\s*$/m.exec(readFileSync(entry, 'utf8'))[1]);
    const branch = /^ref: refs\/heads\/(\S+)\s*$/.exec(readFileSync(join(gitDir, 'HEAD'), 'utf8'))?.[1];
    return branch && branch !== '.invalid' ? branch : null; // `.invalid`: refs kept in a reftable
  } catch {
    return null;
  }
}

// Change 173: refused inside a worktree, "on main" read as a wrong cwd and sent sessions re-entering
// a directory they were already in. Change 174: one explanation for every refusal sent them to fix
// what was not the cause, so each cause has its own. Change 388: a refusal costs a turn, so its
// second line is the command to run instead.
function buildTrunkBashDenyMessage({ seg, cause, word, path }, branch, here, place, cfg) {
  const { root } = place;
  const short = (text, max) => (text.length > max ? `${text.slice(0, max)}…` : text);
  const cmd = seg.raw.replaceAll(SUBST, '$(…)').replace(/\s+/g, ' ').replace(/^(?:(?:do|then|else|if|while|until|!|\{) )+/, '');
  const resolved = pathArgs(seg);
  const args = resolved.flatMap(({ path: p }) => (p ? [realPath(p)] : []));
  const named = args.map((p) => worktreeHolding(p, place)).find(Boolean) ?? here;
  const worktree = named ?? '<worktree>';
  // As it is typed in that worktree: a path in it, or in the trunk, is relative there.
  const prefixes = [...(named ? [`${named}/`, `${relative(root, named)}/`] : []), `${root}/`];
  const moved = cmd
    .replaceAll(` -C ${root} `, ' ')
    .split(/(?<=[\s'"=])/)
    .map((piece) => {
      const prefix = prefixes.find((dir) => piece.startsWith(dir) && !piece.startsWith('.worktrees/', dir.length));
      return prefix ? piece.slice(prefix.length) : piece;
    })
    .join('');
  const same =
    moved.length <= 100 && !seg.raw.includes('\n')
      ? moved
      : `<the same command${moved === cmd ? '' : ', with its paths relative to it'}>`;
  const inIt = named && seg.cwd && worktreeHolding(realPath(seg.cwd), place) === named;
  // A computed path is refused in a worktree too, but not in a script there.
  const there = resolved.some(({ path: p }) => !p)
    ? `write ${worktree}/.tmp/<name>.sh and run: cd ${worktree} && bash .tmp/<name>.sh`
    : `${inIt ? '' : `cd ${worktree} && `}${same}${named ? '' : ` ${NO_WORKTREE_YET}`}`;
  const script = 'put the command in .tmp/<name>.sh and run: bash .tmp/<name>.sh';
  const form = (text) => cfg.instead?.find(([words]) => new RegExp(`^(?:${words})(?=\\s|$)`).test(text))?.[1];

  let why;
  let instead;
  if (cause === 'everywhere') {
    why = `refused in every directory: it ${word === 'env -S' ? 'runs a string with env -S' : `sets ${word}`}`;
    instead = form(`${word}=`) ?? 'the same command without that';
  } else if (cause === 'uncertain-cwd') {
    why = `refused: the \`cd\` before it may not succeed, so it may run in ${seg.cwd ?? 'an unknown directory'}`;
    instead = `cd <directory, spelled out> && ${same}`;
  } else if (cause === 'path' && !path) {
    why = `refused: ${word ? `\`${short(word, 60)}\`` : 'the directory it runs in'} is computed, so it may lead into the trunk checkout`;
    instead = seg.redirects.some(({ target }) => target === word) ? 'write to .tmp/<name>, spelled out' : `spell the paths out, or ${script}`;
  } else if (cause === 'path') {
    why = `refused: ${path} is ${isInside(root, path) ? 'or holds' : 'in'} the trunk checkout`;
    instead = `use this worktree's own copy; to read the trunk's, ${script}`;
  } else if (cause === 'steering') {
    why = `refused on ${branch}: ${word}= changes which program runs or where it writes`;
    instead = 'the same command without it, or {there}';
  } else if (cause === 'write') {
    why = `refused on ${branch}: it writes ${path ?? `\`${short(word, 60)}\`, which is computed`}`;
    instead = 'write to .tmp/<name>, or into a worktree, spelled out';
  } else {
    const removesWorktree = seg.words[0] === 'rm' && args.some((p) => worktreeHolding(p, place) === p);
    why = `refused on ${branch}: not on the trunk allowlist`;
    instead = form(removesWorktree ? 'git worktree remove' : commandText(seg.words)) ?? '{there}';
  }
  return [
    `[Worktree Policy] \`${short(cmd, 200)}\` is ${why}.${here ? ` This shell is in the worktree ${here}.` : ''}`,
    `Instead: ${instead.replaceAll('{there}', () => there).replaceAll('{worktree}', () => worktree)}`,
    ...(['write', 'unlisted'].includes(cause) && cfg.summary ? [`Listed: ${cfg.summary} (${WORKTREE_POLICY_REL}#trunk_bash_allowlist)`] : []),
  ].join('\n');
}

function runTrunkBash(data, projectDir) {
  const policy = safeReadJson(join(projectDir, WORKTREE_POLICY_REL), null);
  const allowlist = compileTrunkBashAllowlist(policy);
  if (!allowlist) return HookOutput.passthrough(); // not opted in (default)

  const cmd = data?.tool_input?.command;
  if (typeof cmd !== 'string' || !cmd.trim()) return HookOutput.passthrough();

  let refused = null;
  let parseErr = null;
  try {
    refused = findDisallowedTrunkSegment(cmd, data?.cwd || projectDir, projectDir, allowlist);
  } catch (err) {
    parseErr = err;
  }
  if (!parseErr && refused === null) return HookOutput.passthrough();

  const branch = currentBranch(projectDir);
  if (!shouldEvaluateTiers(branch, policy)) return HookOutput.passthrough();

  if (parseErr) {
    // Opted in → fail closed: an unparsable command is not evidence of an allowed one.
    return HookOutput.deny(
      `[Worktree Policy] Refused on ${branchName(branch)}: this command cannot be analysed (${parseErr?.message || parseErr}).\n` +
        'Instead: put it in <worktree>/.tmp/<name>.sh and run: cd <worktree> && bash .tmp/<name>.sh',
    );
  }
  const place = { root: realPath(projectDir), linked: hasGitEntry };
  try {
    const here = data?.cwd ? worktreeHolding(realPath(data.cwd), place) : null;
    return HookOutput.deny(buildTrunkBashDenyMessage(refused, branchName(branch), here, place, policy.trunk_bash_allowlist));
  } catch {
    // A policy file that words a refusal wrongly must not lift it: run() lets a throw pass.
    return HookOutput.deny(`[Worktree Policy] Refused on ${branchName(branch)}: ${refused.raw}`);
  }
}

/**
 * Orchestrator compatible entry point.
 */
export async function run(data) {
  try {
    const toolName = data?.tool_name || '';
    // Bash starts where the command runs (Antigravity toolCall.args.Cwd); the project root does not move.
    if (toolName === 'Bash') return runTrunkBash(withCommandCwd(data), resolveProjectDir(data));
    if (!['Edit', 'Write', 'MultiEdit', 'apply_patch'].includes(toolName)) {
      return HookOutput.passthrough();
    }

    const projectDir = resolveProjectDir(data);
    const policy = safeReadJson(join(projectDir, WORKTREE_POLICY_REL), null);
    if (!isPolicyUsable(policy)) return HookOutput.passthrough();

    const filePaths = extractFilePaths(toolName, data.tool_input, projectDir);
    if (filePaths.length === 0) return HookOutput.passthrough();

    let deniedRelPath = null;
    for (const filePath of filePaths) {
      const relPath = relative(projectDir, filePath).replace(/\\/g, '/');
      // Exempt paths outside project root
      if (relPath.startsWith('..')) continue;
      // .worktrees/ files are worktrees by definition (not main)
      if (isWorktreeRelPath(relPath)) continue;
      const tier = classifyTier(relPath, policy);
      if (tier === 1) continue;
      // tier === 3 (tier 2 has been abolished)
      deniedRelPath = relPath;
      break;
    }
    if (deniedRelPath === null) return HookOutput.passthrough();

    const branch = currentBranch(projectDir);
    // Non-protected / escape-hatch branches pass; unresolved branch falls through (fail-closed).
    if (!shouldEvaluateTiers(branch, policy)) return HookOutput.passthrough();

    return HookOutput.deny(buildDenyMessage(deniedRelPath, branch));
  } catch (_) {
    return HookOutput.passthrough();
  }
}

// Standalone fallback (when called directly via settings.json)
if (!globalThis.__HOOK_ORCHESTRATOR__ && isDirectInvocation(import.meta.url)) {
  safeHookMainWithProfile('worktree-policy-guard', async () => {
    const data = await readStdin();
    return output(await run(data));
  });
}
