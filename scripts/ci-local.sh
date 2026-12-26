#!/usr/bin/env sh
# Runs the same checks as .github/workflows/ci.yml (server, web, helper jobs)
# against the committed tree. On success it records HEAD in .git/ci-passed,
# which scripts/require-ci.mjs checks before letting `git push` through.
set -eu
cd "$(dirname "$0")/.."

if [ -n "$(git status --porcelain)" ]; then
  echo "ci-local: working tree is dirty; commit or stash first so CI checks what you push" >&2
  exit 1
fi
head=$(git rev-parse HEAD)
marker="$(git rev-parse --git-dir)/ci-passed"
rm -f "$marker"

step() { echo; echo "==> $*"; }

step "server: cargo fmt --check";            cargo fmt --check
step "server: cargo clippy";                 cargo clippy --all-targets --locked -- -D warnings
step "server: cargo test";                   cargo test --locked
step "server: TypeScript API types are up to date"
git diff --exit-code -- web/src/lib/api/gen

step "web: bun install --frozen-lockfile";   (cd web && bun install --frozen-lockfile)
step "web: bun run check";                   (cd web && bun run check)
step "web: bun run test";                    (cd web && bun run test)
step "web: bun run build";                   (cd web && bun run build)

# Oracle's Windows installer only puts java/javac on PATH, not jar.
if ! command -v jar >/dev/null 2>&1; then
  jhome=$(java -XshowSettings:properties -version 2>&1 | sed -n 's/^ *java.home = //p' | tr -d '\r')
  if command -v cygpath >/dev/null 2>&1; then jhome=$(cygpath -u "$jhome"); fi
  PATH="$jhome/bin:$PATH"
fi
step "helper: build";                        sh helper/build.sh

if [ -n "$(git status --porcelain)" ]; then
  echo "ci-local: checks changed tracked files:" >&2
  git status --short >&2
  exit 1
fi

echo "$head" > "$marker"
echo; echo "ci-local: all checks passed for $head"
