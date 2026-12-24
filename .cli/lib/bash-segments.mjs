/**
 * bash-segments.mjs - Quote-aware split of a Bash tool command into the simple commands it runs,
 * plus the directories and paths each one acts on.
 *
 * Consumers: worktree-policy-guard (opt-in `trunk_bash_allowlist`) and worktree-session-owner-guard
 * (opt-in `session_owner_scope: "all_bash"`). Both answer a per-command question ("is this command
 * allowed on trunk?", "which worktree does this command touch?"), so both need every command, not
 * the first match. The initial version of these checks matched `cd`/`-C` with
 * one regex over the whole string and only saw the first occurrence (`cd a && cd .worktrees/b`).
 *
 * Why a scanner and not `COMMAND_BOUNDARY_RE` (hook-anchors.mjs): that regex reads a `;` inside
 * quotes as a separator and does not split on a bare `&` (background). For an *allowlist* both are
 * holes, not just noise: `ls & cargo build` would be judged by `ls` alone. The scanner splits on
 * `; && || | & newline ( )` outside quotes and lifts `$( … )`, backticks and `<( … )`/`>( … )` bodies
 * into their own segments (the shell runs them).
 *
 * Pre-processing reuses the shared shell-grammar helpers: `joinLineContinuations` (a `\<newline>` is
 * not a separator), `stripHeredocData` (a heredoc body read by a data tool is dropped; a body read
 * by a shell comes back as commands), `expandingHeredocBodies` (substitutions inside an
 * unquoted-delimiter body run even when the body is data) and `stripCommandPrefix` (wrappers such
 * as `env` / `sudo` / `command` / `time` / `xargs` are unwrapped to the command they run).
 *
 * `walkSegments` (change 388) reports each command once for every directory it may run in and every
 * value its variables may hold, so a consumer that asks about all of the entries is right whichever
 * of them happens:
 *   - A `cd` to a directory that exists now, spelled out, is taken to succeed, whatever joins the
 *     next command to it. Any other `cd` — missing, computed, in a pipeline, behind `if` or `!`, in
 *     a `case` — leaves both outcomes open: `cd gone; make` is reported in the directory the shell
 *     was in and in `gone`. After `&&` only the success is left, after `||` only the failure, and
 *     after `&` the directory the background job was started from.
 *   - `if … fi`, `for … done`, `case … esac` and `{ … }` count as one command of the list around
 *     them: a `cd` inside may or may not have happened after it. A loop body may also start where the
 *     rounds before it left the shell: `cd src; make; cd ..` comes back, a `cd ..` alone climbs on.
 *   - A `cd` inside `( … )` or a substitution does not outlive it. A heredoc body runs in any of the
 *     directories the command it belongs to may be in.
 *   - `$x` stands for its value when the command sets it once to literal words, by `x=value` or
 *     `for x in a b`, and names it nowhere else. Any other `$` is computed: nothing is assumed, nor
 *     for a name the shell sets itself, nor in a command that reads into variables (`read` …).
 *   - `git -C` / `make -C` fold cumulatively (`-C a -C ../b` → `b`); `effectiveDir` is the result.
 *
 * Nesting deeper than MAX_NESTING (`$(` / `<(` / backticks) throws ShellParseError instead of
 * recursing until the stack overflows — an opted-in guard fails closed on it.
 *
 * Prefix effects (`prefixEffects`): `NAME=value` assignment names, `env -C <dir>` (a one-command
 * cd, folded into `dirs`), `time -o <file>` (a file write, reported with the redirects) and
 * `env -S '<cmd>'` (a string run as the command, reported as `opaque`).
 *
 * Threat model: an honest agent that over-generalises, not a malicious one — a static scanner cannot
 * fence a shell completely. Known limits (stated rather than hidden): function bodies are read where
 * they are defined, not where they are called; `eval`, interpreter payloads and scripts (`bash -c`,
 * `node -e`, `python -c`, a script path) are opaque — the segment is judged by its command word only;
 * a directory removed or created earlier in the same command is not seen, and neither is a variable
 * the session exports under a name the command assigns behind a condition; write-by-argument tools
 * (`dd of=`) are not modelled as writes; tools that execute project config (make targets, cargo build
 * scripts) run whatever the config says; an inherited `CDPATH` (not assigned in the command) changes
 * where `cd` goes; paths are resolved textually here (callers realpath where it matters).
 */

import { statSync } from 'node:fs';
import { isAbsolute, join, relative } from 'node:path';
import { joinLineContinuations, stripGitGlobalOptions } from './hook-anchors.mjs';
import {
  expandingHeredocBodies,
  heredocProgramBodies,
  SHELL_INTERPRETERS,
  stripCommandPrefix,
  stripHeredocData,
} from './heredoc-strip.mjs';

/** Placeholder left in the outer segment where a command substitution was lifted out. */
export const SUBST = '__SUBST__';

/** Deepest `$(` / `<(` / backtick nesting scanned before giving up (ShellParseError). */
export const MAX_NESTING = 64;

/**
 * Scope ids are per scan: a list kept on the output array itself, which also says what each scope is
 * for `walkSegments` — a scope can hold no segment of its own (`$( (a) )`).
 */
const SCOPES = Symbol('scopes');
function nextScope(out, parent, kind, sep) {
  out[SCOPES] ??= [];
  return out[SCOPES].push({ parent, kind, sep });
}

/** The command could not be scanned safely; opted-in guards deny on it. */
export class ShellParseError extends Error {}

/** Segments made only of these words run nothing (`fi`, `done` after a `;`). */
const CLOSING_RESERVED = new Set(['}', 'fi', 'done', 'esac']);

/** Index just past the quoted string opening at `i` (backslash escapes only inside "…"). */
function skipQuoted(text, i) {
  const q = text[i];
  for (let j = i + 1; j < text.length; j++) {
    if (q === '"' && text[j] === '\\') j++;
    else if (text[j] === q) return j + 1;
  }
  return text.length;
}

/**
 * Index just past the `)` closing the `(` at `open`, respecting quotes and nesting.
 * Unbalanced input returns text.length (the rest is taken as the body — conservative).
 */
function closeParen(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; ) {
    const c = text[i];
    if (c === "'" || c === '"') {
      i = skipQuoted(text, i);
      continue;
    }
    if (c === '\\') {
      i += 2;
      continue;
    }
    if (c === '(') depth++;
    else if (c === ')' && --depth === 0) return i + 1;
    i++;
  }
  return text.length;
}

/** Index of the backtick closing the one at `open` (escape-aware), or text.length. */
function closeBacktick(text, open) {
  for (let i = open + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '`') return i;
  }
  return text.length;
}

/**
 * Last characters of a segment's text after which a `#` starts a comment. No `(` / `)`: a group
 * paren starts a fresh segment, and the only `)` left in segment text closes `$(( … ))`.
 */
const WORD_BREAK_RE = /[ \t\n;&|<>]/; // bash blanks only: see hook-anchors#WORD_BREAK_RE

/**
 * Core scanner (no pre-processing). Appends segments of `text` to `out`.
 * Each segment: { raw, depth, group, sep, scope, parentScope, scopeKind }
 *   - depth > 0: ran inside a substitution
 *   - group > 0: ran inside a `( … )` subshell
 *   - sep: the separator before it at the same scan level (`''` for the first)
 *   - scope: id of the shell it ran in — each substitution and each `( … )` gets a fresh one, so
 *     `(cd a) && git commit` and `(cd a && git commit)` differ (they share depth/group numbers).
 *     parentScope: the enclosing scope (null at the top); scopeKind: 'top' | 'subst' | 'group'.
 * Every step method takes the current index and returns the next one.
 */
class Scanner {
  constructor(text, out, depth, group = 0, parentScope = null, scopeKind = 'top', outerSep = '') {
    if (depth > MAX_NESTING) throw new ShellParseError(`nesting deeper than ${MAX_NESTING}`);
    this.text = text;
    this.out = out;
    this.depth = depth;
    this.group = group;
    this.scope = nextScope(out, parentScope, scopeKind, outerSep);
    this.parentScope = parentScope;
    this.scopeKind = scopeKind;
    this.scopeStack = [];
    this.sep = '';
    this.mode = 'n'; // n | sq | dq | comment
    this.cur = this.fresh();
  }

  fresh() {
    const { depth, group, scope, parentScope, scopeKind } = this;
    return { raw: '', depth, group, scope, parentScope, scopeKind };
  }

  push() {
    const raw = this.cur.raw.trim();
    if (raw) {
      this.out.push({ ...this.cur, raw, sep: this.sep });
      this.pending = false;
    }
    this.cur = this.fresh();
  }

  run() {
    let i = 0;
    while (i < this.text.length) i = this.step(i);
    this.push();
    return this.out;
  }

  step(i) {
    const c = this.text[i];
    if (this.mode === 'comment') {
      if (c === '\n') {
        this.mode = 'n';
        return this.separator(i, 1);
      }
      return i + 1;
    }
    if (this.mode === 'sq') return this.quoted(i, "'");
    if (c === '\\') {
      this.cur.raw += this.text.slice(i, i + 2);
      this.escapeEnd = { seg: this.cur, at: this.cur.raw.length };
      return i + 2;
    }
    // Command substitution runs in both unquoted and double-quoted context.
    if (c === '$' && this.text[i + 1] === '(') return this.dollarParen(i);
    if (c === '`') {
      const end = closeBacktick(this.text, i);
      return this.lift(end + 1, i + 1, end);
    }
    if (this.mode === 'dq') return this.quoted(i, '"');
    return this.unquoted(i);
  }

  quoted(i, close) {
    this.cur.raw += this.text[i];
    if (this.text[i] === close) this.mode = 'n';
    return i + 1;
  }

  /** Scans a substitution body as its own segments and leaves a placeholder in this one. */
  lift(resume, bodyStart, bodyEnd) {
    const body = this.text.slice(bodyStart, bodyEnd);
    new Scanner(body, this.out, this.depth + 1, this.group, this.scope, 'subst', this.sep).run();
    this.cur.raw += SUBST;
    return resume;
  }

  dollarParen(i) {
    const end = closeParen(this.text, i + 1);
    if (this.text[i + 2] !== '(') return this.lift(end, i + 2, end - 1);
    this.cur.raw += this.text.slice(i, end); // `$(( … ))` arithmetic runs no command
    return end;
  }

  /** Unquoted character: a special-character handler may consume it, else it is plain text. */
  unquoted(i) {
    const c = this.text[i];
    const handler = UNQUOTED_HANDLERS[c];
    const next = handler ? handler.call(this, i) : null;
    if (next !== null) return next;
    this.cur.raw += c;
    return i + 1;
  }

  openQuote(i) {
    this.mode = this.text[i] === "'" ? 'sq' : 'dq';
    this.cur.raw += this.text[i];
    return i + 1;
  }

  /** Does the segment's text end in an escape pair? */
  afterEscape() {
    return this.escapeEnd?.seg === this.cur && this.escapeEnd.at === this.cur.raw.length;
  }

  /**
   * `#` starts a comment only at the start of a word. Judged on the segment built so far, not the
   * source text: a `)` closing `$( … )` / `<( … )` / `$(( … ))` continues the word (`$(true)#x` →
   * `#x`), while a group `)` already started a fresh segment (review round 7, 2026-09-28). An escape
   * pair continues the word even when it escapes a break character (`a\ #x` → `a #x`, round 8).
   */
  hash(i) {
    const raw = this.cur.raw;
    if (this.afterEscape() || (/[^ \t\n]/.test(raw) && !WORD_BREAK_RE.test(raw[raw.length - 1]))) return null;
    this.mode = 'comment';
    return i + 1;
  }

  /** `<( … )` / `>( … )` process substitution runs its body; a bare `<` / `>` is a redirect. */
  angle(i) {
    if (this.text[i + 1] !== '(') return null;
    const end = closeParen(this.text, i + 1);
    return this.lift(end, i + 2, end - 1);
  }

  /** Ends the current segment; `op` is recorded as the next segment's `sep`. */
  separator(i, width) {
    const op = this.text.slice(i, i + width);
    // A newline (or a comment line) after `&&`, `||`, `|` or `&` does not replace that operator.
    const continued = op === '\n' && this.pending && !this.cur.raw.trim();
    this.push();
    if (!continued) {
      this.sep = op;
      this.pending = /^(?:&&?|\|[|&]?)$/.test(op);
    }
    return i + width;
  }

  pipe(i) {
    // `>|` is a redirect; after an escaped `>` the `|` is a pipe.
    if (this.text[i - 1] === '>' && !this.afterEscape()) {
      this.cur.raw += '|';
      return i + 1;
    }
    const next = this.text[i + 1];
    return this.separator(i, next === '|' || next === '&' ? 2 : 1);
  }

  subshell(i) {
    const delta = this.text[i] === '(' ? 1 : -1;
    this.push();
    this.group = Math.max(0, this.group + delta);
    if (delta > 0) {
      this.scopeStack.push([this.scope, this.parentScope, this.scopeKind]);
      [this.scope, this.parentScope, this.scopeKind] = [nextScope(this.out, this.scope, 'group', this.sep), this.scope, 'group'];
    } else if (this.scopeStack.length) {
      [this.scope, this.parentScope, this.scopeKind] = this.scopeStack.pop();
      this.pending = false;
    }
    this.cur = this.fresh();
    return i + 1;
  }

  /** `&&` separates, `>&` / `<&` / `&>` are redirections, a lone `&` backgrounds (separates). */
  ampersand(i) {
    const next = this.text[i + 1];
    if (next === '&') return this.separator(i, 2);
    const prev = this.text[i - 1];
    if (prev === '>' || prev === '<' || next === '>') {
      this.cur.raw += '&';
      return i + 1;
    }
    return this.separator(i, 1);
  }
}

/** Special unquoted characters → Scanner method; a method returning null leaves the char as text. */
const P = Scanner.prototype;
function singleSeparator(i) {
  return this.separator(i, 1);
}
const UNQUOTED_HANDLERS = {
  "'": P.openQuote,
  '"': P.openQuote,
  '#': P.hash,
  '<': P.angle,
  '>': P.angle,
  '(': P.subshell,
  ')': P.subshell,
  '\n': singleSeparator,
  ';': singleSeparator,
  '|': P.pipe,
  '&': P.ampersand,
};

/**
 * Lifts `$( … )` / backtick bodies out of an expanding heredoc body. The body itself is data; only
 * the substitutions in it run.
 */
function liftBodySubstitutions(body, out) {
  for (let i = 0; i < body.length; i++) {
    if (body[i] === '\\') {
      i++;
    } else if (body[i] === '$' && body[i + 1] === '(' && body[i + 2] !== '(') {
      const end = closeParen(body, i + 1);
      new Scanner(body.slice(i + 2, end - 1), out, 1, 0, null, 'subst').run();
      i = end - 1;
    } else if (body[i] === '`') {
      const end = closeBacktick(body, i);
      new Scanner(body.slice(i + 1, end), out, 1, 0, null, 'subst').run();
      i = end;
    }
  }
}

/**
 * Splits a Bash command into the simple commands the shell runs.
 * Throws ShellParseError when nesting exceeds MAX_NESTING.
 *
 * @param {string} command
 * @returns {Array<{raw: string, depth: number, group: number, sep: string}>}
 */
export function splitShellSegments(command) {
  if (typeof command !== 'string' || !command.trim()) return [];
  const joined = joinLineContinuations(command);
  const out = new Scanner(stripHeredocData(joined), [], 0).run();
  for (const body of expandingHeredocBodies(joined)) liftBodySubstitutions(body, out);
  return out;
}

/** One shell word: runs of plain characters, escapes, and quoted strings with no whitespace between. */
const WORD_RE = /(?:[^\s'"\\]+|\\.?|'[^']*'?|"(?:\\.|[^"\\])*"?)+/g;
/** Pieces of one word, for unquoting: a quoted string, an escape, or plain text. */
const PIECE_RE = /'([^']*)'?|"((?:\\.|[^"\\])*)"?|\\(.?)|([^'"\\]+)/g;

/** The word as the command receives it: quotes removed, escapes resolved. */
function unquoted(word) {
  return word.replace(PIECE_RE, (_, sq, dq, esc, plain) =>
    sq ?? (dq !== undefined ? dq.replace(/\\(.)/g, '$1') : (esc ?? plain)),
  );
}

/** Quote-aware word split; quotes are removed, escapes resolved. */
export function shellWords(raw) {
  return (raw.match(WORD_RE) || []).map(unquoted);
}

/**
 * Can this word, as written, expand? A `$` outside single quotes and not escaped (`$X`, `"$X"`),
 * or a `~` in unquoted text at the start or after `=` or `:`. Change 196: the unquoted word lost
 * its quotes, so `awk '{print $NF}'` and `grep 'a$'` read as words that expand and the trunk guard
 * refused them — inside single quotes nothing expands. Wider than bash on `~` after `=`, which
 * bash leaves alone outside an assignment but a tool may expand itself (`git -c x=~/y`).
 */
function wordExpands(word) {
  let first = true;
  for (const [, , dq, , plain] of word.matchAll(PIECE_RE)) {
    if (plain !== undefined && (plain.includes('$') || (first ? /^~|[=:]~/ : /[=:]~/).test(plain))) return true;
    if (dq !== undefined && /(?:^|[^\\])(?:\\\\)*\$/.test(dq)) return true;
    first = false;
  }
  return false;
}

/** A redirect operator, the fd in front of it and the blanks after it (`>!` and `&>|` are zsh's). */
const REDIRECT_RE = /\d*(<<<|<<-?|<>|<&|<|>&|(?:&>>?|>>?)[|!]?)[ \t]*/y;
/** Writing here changes no file. */
const NO_FILE_RE = /^\/dev\/(?:null|stdout|stderr|tty|fd\/\d+)$/;

/** Index just past the word at `i`: quotes, escapes and `$(( … ))` stay inside it. */
function wordEnd(raw, i) {
  while (i < raw.length) {
    const c = raw[i];
    if (c === "'" || c === '"') i = skipQuoted(raw, i);
    else if (c === '\\') i += 2;
    else if (raw.startsWith('$((', i)) i = closeParen(raw, i + 1);
    else if (/[\s<>]/.test(c) || (c === '&' && raw[i + 1] === '>')) break;
    else i++;
  }
  return Math.min(i, raw.length);
}

/**
 * The words of a segment as written, and its redirects apart from them. An unquoted `<` or `>` ends
 * the word in front of it (`echo x>out`); digits that are a whole word name the fd (`2>log`).
 * Each redirect is `{ target, literal, writes }`; one that names no file (`2>&1`, `<<<`) is left out.
 */
function readWords(raw) {
  const written = [];
  const redirects = [];
  for (let i = 0; i < raw.length; ) {
    if (/\s/.test(raw[i])) {
      i++;
      continue;
    }
    REDIRECT_RE.lastIndex = i;
    const op = REDIRECT_RE.exec(raw)?.[1];
    const start = op ? REDIRECT_RE.lastIndex : i;
    const end = wordEnd(raw, start);
    const word = raw.slice(start, end);
    if (!op) written.push(word);
    else if (!op.startsWith('<<') && !(op.endsWith('&') && /^(?:\d+-?|-)$/.test(word))) {
      const target = unquoted(word);
      redirects.push({ target, literal: !wordExpands(word), writes: !/^<&?$/.test(op) && !NO_FILE_RE.test(target) });
    }
    i = Math.max(end, i + 1);
  }
  return { written, redirects };
}

/** Reserved words that open a block, before the command word or as it. */
const OPENERS = new Set(['if', 'while', 'until', 'for', 'select', 'case', '{']);
const isLoop = (kind) => /^(?:for|select|while|until)$/.test(kind);
/** Words in front of a `cd` that leave it certain to run here if it is reached. */
const PLAIN_PREFIX_RE = /^(?:then|do|else|\{|command|[A-Za-z_]\w*\+?=[\s\S]*)$/;

/** Text a word can only mean one way: nothing in it expands, splits or globs. */
function isPlainText(written, value) {
  return !wordExpands(written) && !value.includes(SUBST) && !/[\s'"\\$`*?[\]{}()<>|&;~=#!^]/.test(value);
}

/** The variables a segment sets, as `[name, values]`; `values` is null when they are not plain text. */
function variablesSet(written, all, at) {
  if (written[at] === 'for') {
    const items = all.slice(at + 3);
    const plain = all[at + 2] === 'in' && items.every((item, k) => isPlainText(written[at + 3 + k], item));
    return [[all[at + 1] ?? '', plain ? items : null]];
  }
  if (at < all.length) return []; // `x=1 cmd` sets x for cmd alone
  return all.flatMap((word, i) => {
    const m = /^([A-Za-z_]\w*)(\+?)=([\s\S]*)$/.exec(word);
    return m ? [[m[1], !m[2] && isPlainText(written[i], m[3]) ? [m[3]] : null]] : [];
  });
}

/** Unquoted `{a,b}` or `{a..b}`: the shell may turn the one word into several, options among them. */
const BRACE_RE = /(?<!\$)\{.*(?:,|\.\.).*\}/;
const hasBrace = (written) => BRACE_RE.test(written.replace(PIECE_RE, (_, sq, dq, esc, plain) => plain ?? '_'));

/** Variables a shell sets or changes without the command saying so (`cd` moves `PWD`). */
const SHELL_SET_RE =
  /^(?:_|PWD|OLDPWD|FUNCNAME|S?RANDOM|SECONDS|LINENO|REPLY|OPTARG|OPTIND|DIRSTACK|SHLVL|E?UID|PPID|GROUPS|COLUMNS|LINES|(?:BASH|EPOCH|HIST|COMP)\w*|(?:pipe)?status|PIPESTATUS|MATCH|match|mbegin|mend|argv)$/;

/** `read`, `mapfile`, `getopts` and `printf -v` name the variable they set in ways `isSetOnce` can miss. */
function readsIntoVariables({ words }) {
  if (/^(?:read|mapfile|readarray|getopts)$/.test(words[0])) return true;
  return words[0] === 'printf' && words[1]?.startsWith('-v');
}

/** Where the system keeps its programs: `/usr/bin/git` is `git`, `./git` is not. */
const SYSTEM_BIN_RE = /^(?:\/usr(?:\/local)?|\/opt\/homebrew)?\/s?bin\//;

/**
 * One simple command read from its segment's text: `words` from the command word on (`[]` when
 * nothing runs), without the prefix in front of it (env assignments, reserved words, wrappers and
 * their options) and without its redirects. A program of the system is named by its name alone.
 * `literal[i]` says that `words[i]` cannot expand.
 */
function readCommand(raw) {
  const { written, redirects } = readWords(raw);
  const all = written.map(unquoted);
  let at = all.length - stripCommandPrefix(all).length;
  // `command -v x` asks where x is; only without `-v` does `command` run it.
  const lookup = all.findIndex((w, i) => i < at && w === 'command' && /^-p?[vV]$/.test(all[i + 1] ?? ''));
  if (lookup >= 0) at = lookup;
  const prefix = all.slice(0, at);
  const effects = prefixEffects(prefix);
  for (const target of effects.outputs) redirects.push({ target, literal: !/[$~]/.test(target), writes: true });
  const words = all.slice(at).every((w) => CLOSING_RESERVED.has(w)) ? [] : all.slice(at);
  if (words.length) words[0] = words[0].replace(SYSTEM_BIN_RE, '');
  const reshells = words.some((w) => RESHELLING.has(w.split('/').pop()) || GIT_SHELL_ALIAS_RE.test(w));
  return {
    words,
    literal: words.map((_, i) => !reshells && !wordExpands(written[at + i])),
    braced: words.map((_, i) => hasBrace(written[at + i])),
    redirects,
    assigns: effects.assigns,
    opaque: effects.opaque,
    chdir: effects.chdir,
    head: written[0] ?? '',
    opens: written.filter((w, i) => (i <= at || written[0] === 'function') && OPENERS.has(w)),
    appended: prefix.some((w) => /(?:^|\/)xargs$/.test(w)),
    plain: prefix.every((w) => PLAIN_PREFIX_RE.test(w)),
    sets: variablesSet(written, all, at),
  };
}

/**
 * Commands whose arguments a shell reads again (`bash -c '…'`, `eval '…'`, `find -exec sh -c`,
 * `ssh h '…'`, `tmux new '…'`): text single-quoted here is expanded there, so none of their words
 * is literal and a `$` in them leaves the command's reach unknown, as before change 196. Any word,
 * not only the command word: a wrapper this scanner does not unwrap (`setsid sh -c`, `flock l sh
 * -c`, `docker exec c sh -c`) puts the shell further along (review of 196). A word that merely
 * names one (`grep x sh`) makes the command conservative, not wrong. Other interpreters' payloads
 * (`python3 -c`, awk's `system()`) stay opaque, as the header says.
 */
const RESHELLING = new Set([
  ...SHELL_INTERPRETERS,
  'eval', 'source', '.', 'find', 'ssh', 'su', 'sg', 'watch', 'parallel', 'script', 'tmux', 'screen', 'docker',
]);
/** `git -c alias.x='!cmd'`: git hands a `!` alias to the shell. */
const GIT_SHELL_ALIAS_RE = /^alias\.[^=]*=!/;

/** Wrapper options that change the directory (`env -C d`) or write a file (`time -o f`). */
const WRAPPER_EFFECTS = {
  env: { short: '-C', long: '--chdir', effect: 'chdir' },
  time: { short: '-o', long: '--output', effect: 'writes' },
};

/** Value of `short`/`long` at prefix[i] (`-C d`, `-Cd`, `--chdir d`, `--chdir=d`), or undefined. */
function optionValue(prefix, i, { short, long }) {
  const w = prefix[i];
  if (w === short || w === long) return prefix[i + 1] ?? '';
  if (w.startsWith(`${long}=`)) return w.slice(long.length + 1);
  if (w.length > 2 && w.startsWith(short)) return w.slice(2);
  return undefined;
}

/**
 * What a segment's prefix does besides naming the command:
 *   - assigns: names of `NAME=value` assignments (`GIT_DIR=x git …`, `env GIT_WORK_TREE=x …`)
 *   - chdir:   `env -C <dir>` / `--chdir` — the command runs there (last one wins); null if none
 *   - outputs: files a wrapper option writes (`time -o f`)
 */
export function prefixEffects(prefix) {
  const out = { assigns: [], chdir: null, outputs: [], opaque: envSplitString(prefix) };
  let wrapper = null;
  for (let i = 0; i < prefix.length; i++) {
    const w = prefix[i];
    const assign = /^([A-Za-z_][A-Za-z0-9_]*)\+?=/.exec(w);
    if (assign) {
      out.assigns.push(assign[1]);
      continue;
    }
    wrapper = WRAPPER_EFFECTS[w.split('/').pop()] ?? wrapper;
    const value = wrapper ? optionValue(prefix, i, wrapper) : undefined;
    if (value !== undefined && wrapper.effect === 'chdir') out.chdir = value;
    else if (value !== undefined) out.outputs.push(value);
  }
  return out;
}

/** `env -S '<cmd>'` / `--split-string` runs a string as the command — opaque to this scanner. */
function envSplitString(prefix) {
  const envAt = prefix.findIndex((w) => w.split('/').pop() === 'env');
  return envAt >= 0 && prefix.slice(envAt + 1).some((w) => /^-S/.test(w) || w.startsWith('--split-string'));
}

/**
 * Command text for pattern matching: words re-joined (quotes removed) with git global options
 * stripped, so `git -C /x --no-pager log` is judged as `git log`.
 */
export function commandText(words) {
  return stripGitGlobalOptions(words.join(' '));
}

/** A word to resolve as a path: path-like, or something that expands (`$X`, `~`). */
function isPathCandidate(value, literal = false) {
  return looksLikePath(value) || (!literal && (value.includes('$') || value.startsWith('~')));
}

/** Brace / glob expansion can turn `..` into anything (`{.,../..}`, `../*`): not resolvable. */
const EXPANDING_UP_RE = /\.\..*[{}[\]*?]|[{}[\]*?].*\.\./;

/** `literal`: the word was written so that it cannot expand (see `wordExpands`). */
export function toAbs(raw, base, literal = false) {
  if (!raw || raw.includes(SUBST)) return null;
  if (!literal && (raw.startsWith('~') || raw.includes('$'))) return null;
  if (EXPANDING_UP_RE.test(raw)) return null;
  if (isAbsolute(raw)) return join(raw);
  return base ? join(base, raw) : null;
}

/** Value of a directory option at words[i], or undefined when words[i] is not one. */
function dirOptionAt(words, i, attachedPrefix, longName) {
  const w = words[i];
  if (w === attachedPrefix || w === longName) return { dir: words[i + 1], width: 2 };
  if (longName && w.startsWith(`${longName}=`)) return { dir: w.slice(longName.length + 1), width: 1 };
  if (w.length > attachedPrefix.length && w.startsWith(attachedPrefix)) {
    return { dir: w.slice(attachedPrefix.length), width: 1 };
  }
  return undefined;
}

/** git global options that take a separate value (skipped while looking for `-C`). */
const GIT_VALUE_OPTIONS = new Set(['-c', '--git-dir', '--work-tree', '--namespace']);

/**
 * Folds directory options cumulatively (each relative to the previous, as git and make do).
 * Returns every intermediate directory; the last one is where the command runs. An unresolvable
 * value makes the rest unknown (`[..., null]`).
 */
function foldDirs(words, cwd, { onlyLeadingOptions, longName }) {
  const out = [];
  let base = cwd;
  for (let i = 1; i < words.length; ) {
    if (onlyLeadingOptions && !words[i].startsWith('-')) break;
    const opt = dirOptionAt(words, i, '-C', longName);
    if (opt) {
      base = toAbs(opt.dir, base);
      out.push(base);
      i += opt.width;
    } else {
      i += onlyLeadingOptions && GIT_VALUE_OPTIONS.has(words[i]) ? 2 : 1;
    }
  }
  return out;
}

/**
 * Directories a command explicitly acts on (`git -C` global options, `make -C` / `--directory`
 * anywhere), folded cumulatively. `null` entries mean "could not resolve".
 */
export function directoryOptions(words, cwd) {
  if (words[0] === 'git') return foldDirs(words, cwd, { onlyLeadingOptions: true, longName: null });
  if (words[0] === 'make') return foldDirs(words, cwd, { onlyLeadingOptions: false, longName: '--directory' });
  return [];
}

function looksLikePath(w) {
  return w.includes('/') || w === '.' || w === '..';
}

/**
 * The words of one command that name a path, each with the absolute path it resolves to:
 *   - redirect targets, relative to the shell's working directory (`cwd`)
 *   - every word that looks like a path (contains `/`, or is `.` / `..`), and the value after `=`
 *     in `--opt=<value>`, relative to where the command runs (`dir`)
 * `path` is null when the word could not be resolved (`$VAR/…`, `~/…`, a substitution, or an
 * unknown base directory) — callers that exempt must not. A word that cannot expand
 * (`seg.literal`) is judged by its spelling: its `$` and `~` are text (`'a$'`).
 *
 * @returns {Array<{word: string, path: string|null}>}
 */
export function pathArgs(seg, cwd = seg.cwd, dir = seg.effectiveDir) {
  const found = seg.redirects.map(({ target, literal }) => ({ word: target, path: toAbs(target, cwd, literal) }));
  for (let i = 1; i < seg.words.length; i++) {
    const w = seg.words[i];
    const value = w.startsWith('-') && w.includes('=') ? w.slice(w.indexOf('=') + 1) : w;
    if (isPathCandidate(value, seg.literal[i])) found.push({ word: w, path: toAbs(value, dir, seg.literal[i]) });
  }
  return found;
}

/**
 * Directories one command runs in: `env -C d cmd` runs cmd in d (a one-command cd), folded before
 * git / make `-C`.
 */
function runDirs(chdir, words, dir) {
  if (chdir === null) return directoryOptions(words, dir);
  const base = dir && toAbs(chdir, dir);
  return [base, ...directoryOptions(words, base)];
}

/** Is `abs` inside `root` (or equal to it)? */
export function isInside(abs, root) {
  const rel = relative(root, abs);
  return rel === '' || (!rel.startsWith('..') && !isAbsolute(rel));
}

/** Where a `cd` goes from `base`; null unless its one operand is spelled out (`cd`, `cd -`, `cd $X`). */
function cdTarget({ words, literal }, base) {
  const at = words.findIndex((w, i) => i > 0 && !/^-(?:[LPe@qs]+|-)$/.test(w));
  if (at !== words.length - 1 || at < 1 || /^[-+]\d*$/.test(words[at])) return null;
  return toAbs(words[at], base, literal[at]);
}

/** Is there a directory at `path` now? */
export function isDirectory(path) {
  try {
    return statSync(path).isDirectory();
  } catch {
    return false;
  }
}

/** Most directories, and most readings of one command, told apart before they become unknown. */
const MAX_BRANCHES = 16;

/** Union of sets of directories; null in one stands for a directory that is not known. */
function either(...sets) {
  const all = [...new Set(sets.flat())];
  return all.length > MAX_BRANCHES ? [null] : all;
}

const isPipe = (sep) => sep === '|' || sep === '|&';

/**
 * One shell — the command itself, a `( … )` or a substitution — as the walk reaches each command in
 * it: the directories it may be in, and the variables whose value is known. `pos` is its place in
 * the running and-or list:
 *   ok, ko   where it may be if the list so far succeeded, or failed
 *   list     where that list started
 *   from     where the last pipeline started; `moved` adds where a `cd` in it may have led
 *   earlier  `ok` and `ko` as they stood before that pipeline
 */
class Shell {
  constructor(dirs, vars = []) {
    this.vars = new Map(vars);
    this.setting = [];
    this.blocks = [{ kind: '', dirs, seen: dirs, vars: this.vars }];
    this.began = false;
    this.begin(dirs);
  }

  begin(dirs) {
    this.setting = [];
    this.pos = { ok: dirs, ko: [], list: dirs, from: dirs, moved: dirs, earlier: { ok: [], ko: [] } };
  }

  /** Where the command joined by `sep` starts. */
  enter(sep) {
    // What the command before it set is known here unless that ran in a subshell of its own.
    if (sep !== '&' && !isPipe(sep)) for (const [name, values] of this.setting) this.vars.set(name, values);
    this.setting = [];
    const { ok, ko, list, from } = this.pos;
    if (sep === '&&') return ok;
    if (sep === '||') return ko.length ? ko : list;
    if (isPipe(sep)) return from;
    const block = this.blocks.at(-1);
    if (block.kind === 'case') return block.seen; // the branch before this one may not have run
    return sep === '&' ? list : either(ok, ko);
  }

  /** Records a command that ran in `dirs`; `after` is where it leaves the shell. */
  leave(sep, dirs, after = { ok: dirs, ko: dirs }) {
    const { pos } = this;
    if (sep === '||' && !pos.ko.length) return; // what stands before it cannot fail, so it never ran
    for (const block of this.blocks) block.seen = either(block.seen, after.ok);
    const piped = isPipe(sep);
    const moved = either(piped ? pos.moved : dirs, after.ok);
    const end = piped ? { ok: moved, ko: moved } : after;
    const earlier = piped ? pos.earlier : { ok: sep === '||' ? pos.ok : [], ko: sep === '&&' ? pos.ko : [] };
    this.pos = {
      ok: either(earlier.ok, end.ok),
      ko: either(earlier.ko, end.ko),
      list: piped || sep === '&&' || sep === '||' ? pos.list : dirs,
      from: piped ? pos.from : dirs,
      moved,
      earlier,
    };
  }

  /** Can what follows `sep` be skipped? Not when it starts a list, or all before it cannot fail. */
  reaches(sep) {
    if (this.blocks.at(-1).kind === 'case') return false;
    return sep === '&&' ? this.pos.ko.length === 0 : sep !== '||' && !isPipe(sep);
  }

  open(kind, sep, dirs) {
    this.blocks.push({ kind, sep, dirs, seen: dirs, pos: this.pos, vars: new Map(this.vars) });
    this.begin(dirs);
  }

  /** `else` / `elif`: from where the block started, or wherever the branch before it led. */
  other() {
    const block = this.blocks.at(-1);
    this.vars = new Map(block.vars);
    this.begin(block.seen);
    return block.seen;
  }

  /** `fi`, `done`, `esac`, `}`: the block they end was one command of the list around it. */
  close() {
    if (this.blocks.length === 1) return this.other(); // ends nothing the walk saw open
    const block = this.blocks.pop();
    this.setting = [];
    this.vars = block.vars;
    this.pos = block.pos;
    this.leave(block.sep, block.dirs, { ok: block.seen, ko: block.seen });
    return block.dirs;
  }
}

/** The segment's text with every variable in `vars` replaced by its value, once per combination. */
function readings(raw, vars) {
  if (!vars.size || !raw.includes('$')) return [raw];
  let texts = [raw];
  for (const [name, values] of vars) {
    const ref = new RegExp(String.raw`\\[\s\S]|\$(?:\{${name}\}|${name}(?!\w))`, 'g');
    const fill = (text, value) =>
      text.replace(PIECE_RE, (piece, sq, _dq, esc) =>
        sq !== undefined || esc !== undefined ? piece : piece.replace(ref, (m) => (m[0] === '$' ? value : m)),
      );
    if (fill(raw, '') === raw) continue;
    texts = texts.flatMap((text) => values.map((value) => fill(text, value)));
    if (texts.length > MAX_BRANCHES) return [raw];
  }
  return texts;
}

/** Does `text` name the variable only once outside an expansion: where it sets it? */
function isSetOnce(text, name) {
  const named = new RegExp(String.raw`(?<![\w$./])(?<!\$\{)(?<!(?:^|\s)-)${name}(?![\w./])`, 'g');
  return (text.match(named) || []).length === 1;
}

/** Where a `cd` read as `cmds` leads from `dirs`; `plain`: it runs in this shell; `sure`: it cannot fail either. */
function cdFrom(cmds, dirs) {
  const to = either(cmds.flatMap((cmd) => dirs.map((dir) => cdTarget(cmd, dir))));
  const plain = cmds.every((cmd) => cmd.plain && cmd.words[0] === 'cd');
  // A redirect that cannot be opened stops the `cd` itself.
  const redirected = cmds.some((cmd) => cmd.redirects.some(({ target }) => target !== '/dev/null'));
  return { to, plain, sure: plain && !redirected && to.every((dir) => dir && isDirectory(dir)) };
}

/** Walks one scan's segments; `start` is where its shell may begin (see the header for the rules). */
class Walk {
  constructor(segs, text, start) {
    this.segs = segs;
    this.text = text;
    this.start = start;
    this.cmds = segs.map((seg) => readCommand(seg.raw));
    this.shells = new Map();
    this.starts = new Map();
    this.i = 0;
    /** Directories a command that reads a heredoc may have run in. */
    this.ranIn = [];
    /** A sourced file or an `eval` can set anything; so can a command that reads into variables. */
    this.untracked = this.cmds.some((cmd) => /^(?:eval|source|\.)$/.test(cmd.words[0] ?? '') || readsIntoVariables(cmd));
  }

  run() {
    const out = [];
    for (this.i = 0; this.i < this.segs.length; this.i++) out.push(...this.visit(this.i));
    if (!this.ranIn.length) this.ranIn = this.start;
    return out;
  }

  visit(i) {
    const seg = this.segs[i];
    const shell = this.shellOf(seg.scope);
    const { dirs, sep } = this.startOf(i);
    const cmds = readings(seg.raw, shell.vars).map(readCommand);
    const isCd = cmds.some((cmd) => cmd.words[0] === 'cd');
    if (!isCd) this.ranIn = either(this.ranIn, dirs);
    if (sep !== null) {
      const sure = cmds.every((cmd) => cmd.sets.length && !cmd.words.length && !seg.raw.includes(SUBST));
      if (!cmds[0].opens.includes('for')) this.noteVariables(shell, sep, cmds);
      if (isCd) shell.leave(sep, dirs, this.afterCd(shell, cmds, dirs));
      else shell.leave(sep, dirs, { ok: dirs, ko: sure ? [] : dirs });
    }
    return cmds.flatMap((cmd) => dirs.map((cwd) => report(seg, cmd, cwd, dirs)));
  }

  /** The shell a scope runs in, made from the one around it the first time it is asked for. */
  shellOf(scope) {
    if (this.shells.has(scope)) return this.shells.get(scope);
    const { parent, kind, sep } = this.segs[SCOPES][scope - 1];
    let shell;
    if (parent === null) {
      shell = new Shell(this.start);
    } else if (kind === 'subst') {
      // A substitution arrives before the segment it stands in, and runs where that one starts.
      const outer = this.shellOf(parent);
      const at = this.segs.findIndex((seg, j) => j > this.i && seg.scope === parent);
      shell = new Shell(at < 0 ? outer.enter(sep) : this.startOf(at).dirs, outer.vars);
    } else {
      const outer = this.shellOf(parent);
      const joined = outer.began ? sep : '';
      outer.began = true;
      const dirs = outer.enter(joined);
      shell = new Shell(dirs, outer.vars);
      outer.leave(joined, dirs);
    }
    this.shells.set(scope, shell);
    return shell;
  }

  /** Where segment `i` starts, after its reserved words opened or closed their blocks. */
  startOf(i) {
    if (!this.starts.has(i)) this.starts.set(i, this.enterSegment(i));
    return this.starts.get(i);
  }

  enterSegment(i) {
    const seg = this.segs[i];
    const cmd = this.cmds[i];
    const shell = this.shellOf(seg.scope);
    let sep = shell.began ? seg.sep : '';
    shell.began = true;
    if (CLOSING_RESERVED.has(cmd.head)) return { dirs: shell.close(), sep: null };
    if (cmd.head === 'else' || cmd.head === 'elif') {
      shell.other();
      sep = '';
    }
    let dirs = shell.enter(sep);
    for (const kind of cmd.opens) {
      shell.open(kind, sep, dirs);
      sep = '';
      if (kind === 'for') this.noteVariables(shell, sep, readings(seg.raw, shell.vars).map(readCommand), true);
      if (isLoop(kind)) {
        dirs = this.loopStarts(i, shell, dirs);
        Object.assign(shell.blocks.at(-1), { dirs, seen: dirs });
        shell.begin(dirs);
      }
    }
    return { dirs, sep };
  }

  /** Where a round of the loop that segment `i` opens in `dirs` may start: its `cd`s are followed until no round adds a directory. */
  loopStarts(i, shell, dirs) {
    const { scope } = this.segs[i];
    const moves = [];
    let jumps = false;
    for (let j = i, open = 0; j < this.segs.length; j++) {
      if (this.segs[j].scope !== scope) continue;
      const { head, opens, words } = this.cmds[j];
      open += opens.length;
      if (CLOSING_RESERVED.has(head) && --open === 0) break;
      jumps ||= words[0] === 'continue';
      if (words[0] !== 'cd') continue;
      const alone = open === 1 && !/^(?:&&|\|[|&]?)$/.test(this.segs[j].sep) && !/^(?:&|\|&?)$/.test(this.sepAfter(j));
      moves.push({ cmds: readings(this.segs[j].raw, shell.vars).map(readCommand), alone });
    }
    if (!moves.length) return dirs;
    let starts = dirs;
    for (let round = 0; round <= MAX_BRANCHES; round++) {
      let now = starts;
      const passed = [];
      for (const { cmds, alone } of moves) {
        const { to, sure } = cdFrom(cmds, now);
        now = alone && sure ? to : either(now, to);
        if (jumps) passed.push(...now);
      }
      const next = either(starts, now, passed);
      if (next.length === starts.length && next.every((dir) => starts.includes(dir))) return starts;
      starts = next;
    }
    return [null];
  }

  /** What joins the command after segment `j`, or the subshell there, to it. */
  sepAfter(j) {
    const { scope } = this.segs[j];
    const next = this.segs[j + 1];
    if (!next || next.scope === scope) return next?.sep ?? '';
    const scopes = this.segs[SCOPES];
    let inner = scopes[next.scope - 1];
    while (inner.parent !== null && inner.parent !== scope) inner = scopes[inner.parent - 1];
    return inner.sep;
  }

  /** Remembers what a segment sets, when it is certain to run and the only place that sets it. */
  noteVariables(shell, sep, cmds, now = false) {
    if (this.untracked || !(now || shell.reaches(sep))) return;
    for (const [k, [name]] of cmds[0].sets.entries()) {
      const values = cmds.map((cmd) => cmd.sets[k][1]);
      if (values.includes(null) || SHELL_SET_RE.test(name) || !isSetOnce(this.text, name)) continue;
      const known = [name, [...new Set(values.flat())]];
      if (now) shell.vars.set(...known);
      else shell.setting.push(known);
    }
  }

  /** Where a `cd` read as `cmds` and run in `dirs` leaves the shell. */
  afterCd(shell, cmds, dirs) {
    const { to, plain, sure } = cdFrom(cmds, dirs);
    if (!plain) return { ok: either(dirs, to), ko: either(dirs, to) };
    return { ok: to, ko: sure && !shell.blocks.some((block) => block.kind === 'case') ? [] : dirs };
  }
}

/** One command, run in `cwd`, one of the `dirs` it may run in. */
function report(seg, cmd, cwd, dirs) {
  const isCd = cmd.words[0] === 'cd';
  const acted = isCd ? [] : runDirs(cmd.chdir, cmd.words, cwd);
  return {
    raw: seg.raw,
    words: cmd.words,
    literal: cmd.literal,
    braced: cmd.braced,
    redirects: cmd.redirects,
    assigns: cmd.assigns,
    opaque: cmd.opaque,
    appended: cmd.appended,
    cwd,
    mayRunIn: dirs,
    isCd,
    cdTo: isCd ? cdTarget(cmd, cwd) : null,
    dirs: acted,
    effectiveDir: acted.length ? acted[acted.length - 1] : cwd,
  };
}

/**
 * Walks the commands in order with the directories each may run in (rules in the header): one entry
 * per command, directory and value of its variables. `cwd` is null in an entry whose directory
 * could not be resolved; `mayRunIn` lists all of them; `appended`: `xargs` adds words to it. Throws
 * ShellParseError (from the scanner).
 *
 * @param {string} command
 * @param {string|null} cwd
 * @returns {Array<{raw: string, words: string[], literal: boolean[], braced: boolean[],
 *   redirects: Array<{target: string, literal: boolean, writes: boolean}>, assigns: string[],
 *   opaque: boolean, appended: boolean, cwd: string|null, mayRunIn: Array<string|null>, isCd: boolean,
 *   cdTo: string|null, dirs: Array<string|null>, effectiveDir: string|null}>}
 */
export function walkSegments(command, cwd) {
  return walkFrom(command, [cwd || null]);
}

function walkFrom(command, start) {
  if (typeof command !== 'string' || !command.trim()) return [];
  const joined = joinLineContinuations(command);
  // `stripHeredocData` puts the bodies a shell reads after the command; here each runs on its own,
  // where the command that reads it may be.
  const programs = heredocProgramBodies(joined);
  const all = stripHeredocData(joined);
  const text = programs.length ? all.slice(0, -(programs.join('\n').length + 1)) : all;
  const main = new Walk(new Scanner(text, [], 0).run(), text, start);
  const out = main.run();
  for (const body of expandingHeredocBodies(joined)) {
    const segs = [];
    liftBodySubstitutions(body, segs);
    if (segs.length) out.push(...new Walk(segs, body, main.ranIn).run());
  }
  for (const body of programs) out.push(...walkFrom(body, main.ranIn));
  return out;
}
