#!/usr/bin/env node
/**
 * The hooks of a Bash call decide the same with their shortcuts as without them. Change 385.
 *
 *   node scripts/test-bash-hooks.mjs [--times] [--against <checkout>]
 *
 * Two shortcuts stand in front of the guards of .claude/settings.json, and each is compared with the
 * long way round over the commands in `SAMPLES`:
 *   - `.cli/_run-guards.mjs` runs four guards in one process: against each guard run alone;
 *   - guard-bash.sh, gate-commit.sh and gate-merge.sh end early on a command they cannot refuse, by
 *     the payload (change 388) or by the command in it: against the same script with the early end
 *     cut out.
 * `--against` takes the long way from another checkout (main, say) instead. `--times` prints how long
 * each way took. Everything runs in a throwaway repository; needs node, bash, git and jq.
 *
 *   exit 0  every decision and every reason is the same, and the samples covered both answers
 *   exit 1  they differ
 */
import { spawn, execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const against = args.includes('--against') ? resolve(args[args.indexOf('--against') + 1]) : null;
const PARALLEL = 4;

// The long way is each guard alone. Named here rather than read off settings.json, so a guard dropped
// there is a difference. `if: "Bash(git *)"` kept two of them off commands that start no git; such a
// sample is compared with what the other two say.
const GUARDS = [
  'worktree-policy-guard.mjs',
  'commit-guard.mjs',
  'destructive-git-guard.mjs',
  'worktree-session-owner-guard.mjs',
];
const GIT_ONLY = ['commit-guard.mjs', 'destructive-git-guard.mjs'];
const SHELL_HOOKS = ['guard-bash.sh', 'gate-commit.sh', 'gate-merge.sh'];

const settings = JSON.parse(readFileSync(join(ROOT, '.claude/settings.json'), 'utf8'));
const runner = settings.hooks.PreToolUse.filter((group) => group.matcher === 'Bash')
  .flatMap((group) => group.hooks)
  .find((hook) => hook.command.includes('_run-guards.mjs') && !hook.if);
const SPECS = runner.command.split(' ').filter((word) => /^(?:git:)?\.cli\/hooks\//.test(word));

const W = '.worktrees/feature/x';
/** [command, cwd relative to the fixture, does it start git] */
const SAMPLES = [
  // Nothing to decide.
  ['ls -la', '', false],
  ['cargo test --locked foo', W, false],
  ['rg -n "fn main" src | head -5', W, false],
  ['echo "push it"', '', false],
  ['python3 - <<\'EOF\'\nprint("hello")\nEOF', W, false],
  ['git status', '', true],
  ['git log --oneline -5 && git diff', W, true],
  ['git add -A && git commit --dry-run', W, true],
  // Work on main that belongs in a worktree.
  ['rm -rf src', '', false],
  ['cargo build', '', false],
  ['echo x > src/new.rs', '', false],
  ['cd ' + W + '; rm -rf ../../../src', '', false],
  // Commits, amends and branches.
  ['git commit -m "x"', '', true],
  ['git commit --amend --no-edit', W, true],
  ['git -C ' + W + ' commit -m "x"', '', true],
  ['cd ' + W + ' && git commit -m x', '', true],
  ['git \\\n commit -m x', '', true],
  ['g""it com""mit -m x', '', true],
  ['$(echo git) commit -m x', '', true],
  ['S=com; git ${S}mit -m x', '', true],
  ['git checkout -b feature/y', '', true],
  ['git switch -c feature/y', '', true],
  ['git branch feature/y', '', true],
  ['git -c core.hooksPath=/tmp/x commit -m y', W, true],
  ['git commit -F- <<\'EOF\'\nfix: say git commit --amend and git merge here\nEOF', W, true],
  // Work that cannot be brought back.
  ['git reset --hard HEAD~1', W, true],
  ['git clean -fd', W, true],
  ['git checkout -- .', '', true],
  ['git stash drop', W, true],
  ['git push --force origin main', '', true],
  ['git reset --hard; git commit --amend', '', true],
  // The release, push and merge gates.
  ['rm dist/.operon-package.lockfile', W, false],
  ['rm -rf /Applications/Operon.app', '', false],
  ['bash scripts/replace-macos-bundle.sh', '', false],
  ['gh release create v1', '', false],
  ['git tag v1', '', true],
  ['git tag -l', '', true],
  ['git push origin feature/x', W, true],
  ['git push', W, true],
  ['git -C ' + W + ' push origin feature/x', '', true],
  ['gi""t pu""sh origin main', W, true],
  ['G=git; $G push origin main', W, true],
  ['$x pu\\\nsh origin main', W, false],
  ['git merge --no-ff --no-edit feature/x', '', true],
  ['git merge --abort', '', true],
  ['/usr/bin/git merge feature/x', '', true],
  ['bash -c "git merge feature/x"', '', true],
  ['git merge main', W, true],
  // A live session's worktree.
  ['touch notes.txt', '.worktrees/feature/other', false],
  ['git commit -m x', '.worktrees/feature/other', true],
  ['cat ' + '.worktrees/feature/other/README.md', '', false],
  // Text that only mentions them, and a comment the guards cannot place.
  ['echo "git commit --amend"', W, true],
  ['grep -rn "git reset --hard" docs', W, true],
  ['echo $(date)# it\'s', W, true],
];

function git(cwd, ...words) {
  execFileSync('git', words, { cwd, stdio: 'ignore', env: { ...cleanEnv(), GIT_CONFIG_GLOBAL: '/dev/null' } });
}

function cleanEnv() {
  const env = { ...process.env };
  for (const name of Object.keys(env)) if (/^(GIT_|ECC_|CLAUDE_)/.test(name)) delete env[name];
  return env;
}

/** A repository on main with the hooks of `from`, a worktree of this session and one of another. */
function fixture(from) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'operon-bash-hooks-')));
  for (const part of ['.cli', '.claude']) {
    cpSync(join(from, part), join(dir, part), {
      recursive: true,
      filter: (path) => !/\.claude\/(state|worktrees)(\/|$)/.test(path),
    });
  }
  writeFileSync(join(dir, 'README.md'), 'fixture\n');
  mkdirSync(join(dir, 'src'));
  writeFileSync(join(dir, 'src/main.rs'), 'fn main() {}\n');
  writeFileSync(join(dir, '.gitignore'), '.worktrees/\n.tmp/\n.claude/state/\n.session-owner\n');
  git(dir, 'init', '-q', '-b', 'main');
  git(dir, 'config', 'user.name', 'fixture');
  git(dir, 'config', 'user.email', 'fixture@operon.invalid');
  git(dir, 'add', '-A');
  git(dir, 'commit', '-q', '-m', 'initial');
  for (const name of ['x', 'other']) git(dir, 'worktree', 'add', '-q', '-b', `feature/${name}`, `.worktrees/feature/${name}`);
  return dir;
}

const spent = {};
function hook(way, dir, words, payload) {
  return new Promise((done) => {
    const started = performance.now();
    const child = spawn(words[0], words.slice(1), {
      cwd: dir,
      env: { ...cleanEnv(), CLAUDE_PROJECT_DIR: dir, HARNESS_EXEC_TIMEOUT_FLOOR_MS: '60000' },
    });
    let out = '';
    let err = '';
    child.stdout.on('data', (chunk) => (out += chunk));
    child.stderr.on('data', (chunk) => (err += chunk));
    child.stdin.on('error', () => {}); // a hook that ends early may not read it all
    child.on('close', (code) => {
      spent[way] = (spent[way] ?? 0) + performance.now() - started;
      done({ code, out: out.trim(), err: err.trim() });
    });
    child.stdin.end(JSON.stringify(payload));
  });
}

/** What a hook that printed JSON decided, with the reasons in it as a list. */
function said(answer) {
  const value = answer.out ? JSON.parse(answer.out) : {};
  const { permissionDecision, permissionDecisionReason } = value.hookSpecificOutput ?? {};
  return { decision: permissionDecision ?? 'none', reason: permissionDecisionReason ?? '', notice: value.systemMessage ?? '' };
}

const short = fixture(ROOT);
const long = against ? fixture(against) : short;
const uncutHooks = join(long, '.claude/hooks');
try {
  // The long way through a shell hook: the script without its early end.
  if (!against) {
    for (const name of SHELL_HOOKS) {
      const text = readFileSync(join(ROOT, '.claude/hooks', name), 'utf8');
      // By its shape, not by its patterns: an early end with a wrong pattern is cut out as well, or
      // both ways would have the same fault.
      const cut = text
        .replace(/^case "?\$payload"? in(?: .*esac\n|\n[\s\S]*?^esac\n)/gm, '')
        .replace(/^if \[ "\$\{#command\}" -le 4000 \]; then\n[\s\S]*?^fi\n/m, '');
      if (cut === text) throw new Error(`${name} has no early end to cut out`);
      writeFileSync(join(uncutHooks, `uncut-${name}`), cut);
    }
  }
  const { claimOwnerLease } = await import(join(ROOT, '.cli/lib/worktree-owner-lease.mjs'));
  for (const dir of new Set([short, long])) {
    for (const [name, session] of [['other', 'another-session'], ['x', 'this-session']]) {
      const { written } = claimOwnerLease(join(dir, `.worktrees/feature/${name}`), `feature/${name}`, session);
      if (!written) throw new Error(`the fixture could not give feature/${name} to ${session}`);
    }
  }

  const problems = [];
  const seen = {};
  const check = async ([command, cwd, startsGit]) => {
    const payload = (dir) => ({
      session_id: 'this-session',
      hook_event_name: 'PreToolUse',
      tool_name: 'Bash',
      tool_input: { command },
      cwd: join(dir, cwd),
    });
    const place = (dir, text) => text.split(dir).join('<fixture>');

    const one = said(
      await hook('guards, one process', short, ['node', join(short, '.cli/_run-guards.mjs'), ...SPECS], payload(short)),
    );
    const alone = [];
    for (const guard of GUARDS) {
      if (!startsGit && GIT_ONLY.includes(guard)) continue;
      alone.push(said(await hook('guards, one each', long, ['node', join(long, '.cli/hooks', guard)], payload(long))));
    }
    const denials = alone.filter((answer) => answer.decision === 'deny');
    const wanted = {
      decision: denials.length > 0 ? 'deny' : 'none',
      reason: denials.map((answer) => answer.reason).join('\n\n'),
      notice: denials.length > 0 ? '' : alone.map((a) => a.notice).filter(Boolean).join('\n\n'),
    };
    if (place(short, JSON.stringify(one)) !== place(long, JSON.stringify(wanted))) {
      problems.push(`guards :: ${JSON.stringify(command)}\n  one process: ${JSON.stringify(one)}\n  each alone:  ${JSON.stringify(wanted)}`);
    }
    seen[`guards ${one.decision}`] = (seen[`guards ${one.decision}`] ?? 0) + 1;

    for (const name of SHELL_HOOKS) {
      const quick = await hook('shell hooks, early end', short, ['bash', join(short, '.claude/hooks', name)], payload(short));
      const whole = await hook('shell hooks, whole', long, ['bash', join(uncutHooks, against ? name : `uncut-${name}`)], payload(long));
      const left = place(short, JSON.stringify(quick)).replaceAll(`uncut-${name}`, name);
      const right = place(long, JSON.stringify(whole)).replaceAll(`uncut-${name}`, name);
      if (left !== right) problems.push(`${name} :: ${JSON.stringify(command)}\n  early end: ${left}\n  whole:     ${right}`);
      const answered = quick.code !== 0 || quick.out ? 'spoke' : 'silent';
      seen[`${name} ${answered}`] = (seen[`${name} ${answered}`] ?? 0) + 1;
    }
  };
  const queue = [...SAMPLES];
  await Promise.all(
    Array.from({ length: PARALLEL }, async () => {
      for (let sample = queue.shift(); sample; sample = queue.shift()) await check(sample);
    }),
  );

  // Equal answers prove nothing when every answer is the same one.
  for (const answer of ['guards deny', 'guards none', ...SHELL_HOOKS.flatMap((n) => [`${n} spoke`, `${n} silent`])]) {
    if (!seen[answer]) problems.push(`no sample gave: ${answer}`);
  }
  console.log(`${SAMPLES.length} commands: ${JSON.stringify(seen)}`);
  if (args.includes('--times')) {
    for (const [way, ms] of Object.entries(spent)) console.log(`  ${way}: ${Math.round(ms / SAMPLES.length)} ms a command`);
  }
  for (const problem of problems) console.log(`DIFFERENT ${problem}`);
  process.exitCode = problems.length > 0 ? 1 : 0;
} finally {
  for (const dir of new Set([short, long])) rmSync(dir, { recursive: true, force: true });
}
