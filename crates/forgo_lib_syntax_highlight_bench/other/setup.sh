#!/bin/sh
# Install Shiki (JavaScript, run with Node) into target/other/node, never
# globally, at the pinned version, for the report's Shiki rows.
set -eu
SHIKI_VERSION=4.6.1
here=$(cd "$(dirname "$0")" && pwd)
dest="$here/../target/other/node"
mkdir -p "$dest"
npm install --silent --no-audit --no-fund --prefix "$dest" "shiki@$SHIKI_VERSION"
