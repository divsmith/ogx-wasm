#!/usr/bin/env bash
# Spike D. Non-interactive. HEADED=0 skips the headed cross-check window.
# Needs the repo-root node_modules (npm install) and Google Chrome.
set -euo pipefail
cd "$(dirname "$0")"
exec node run.mjs
