// Claude Code PreToolUse hook: refuses `git push` unless scripts/ci-local.sh
// passed for the current HEAD (it writes the commit to .git/ci-passed).
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
const command = String(input.tool_input?.command ?? '');

// Only `git push`, and not branch/tag deletions, which push no new code.
const pushes = command.match(/\bgit\b(?:\s+-C\s+\S+)?\s+push\b[^\n;&|]*/g) ?? [];
const guarded = pushes.filter((p) => !/\s(--delete|-d)\b|\s:\S/.test(p));
if (guarded.length === 0) process.exit(0);

const git = (...args) =>
	execFileSync('git', args, { cwd: input.cwd || process.cwd(), encoding: 'utf8' }).trim();

let head, passed = '';
try {
	head = git('rev-parse', 'HEAD');
	const dir = resolve(input.cwd || process.cwd(), git('rev-parse', '--git-dir'));
	passed = readFileSync(join(dir, 'ci-passed'), 'utf8').trim();
} catch {
	// No marker yet, or not a repository: fall through to deny if we have a HEAD.
}
if (head && passed === head) process.exit(0);

console.log(
	JSON.stringify({
		hookSpecificOutput: {
			hookEventName: 'PreToolUse',
			permissionDecision: 'deny',
			permissionDecisionReason:
				`Local CI has not passed for HEAD ${head ?? '(unknown)'}` +
				(passed ? ` (last pass: ${passed})` : '') +
				'. Run `sh scripts/ci-local.sh` on a clean tree, fix any failures, then push.'
		}
	})
);
