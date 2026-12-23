#!/usr/bin/env bash
# The libraries' public sites: made, shown on this computer, checked and
# deployed. See README.md.
#
#   sites/sites.sh build        make them, in target/sites
#   sites/sites.sh show NAME    make them, and serve NAME's on this computer
#   sites/sites.sh changes      make them, and show what differs from what is
#                               public now
#   sites/sites.sh check        make them and run a deployment without sending it
#   sites/sites.sh deploy       CI only, once approved
#   sites/sites.sh verify       are the public sites what's in target/sites?
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
SITES="../target/sites"
REPOSITORY="https://api.github.com/repos/forgo/forgo-rust"
export WRANGLER_SEND_METRICS=false WRANGLER_HIDE_BANNER=true

build() {
  (cd .. && cargo run --quiet --release --locked -p forgo_docs -- --sites)
}

tool() {
  # Exactly the locked versions, and none of their install scripts.
  [ -d node_modules ] || npm ci --ignore-scripts --no-audit --no-fund
}

# The commit last deployed, from GitHub's record of the `sites` environment;
# nothing if there's none. Fails if GitHub can't be asked, as every site would
# look new.
deployed() {
  local auth=()
  [ -z "${GITHUB_TOKEN:-}" ] || auth=(--header "Authorization: Bearer $GITHUB_TOKEN")
  api() { curl --fail --silent --show-error --max-time 30 ${auth[@]+"${auth[@]}"} "$REPOSITORY/$1"; }
  local list id sha status
  list="$(api 'deployments?environment=sites&per_page=100' | node -e '
    const all = JSON.parse(require("fs").readFileSync(0));
    for (const d of all) console.log(d.id, d.sha);')" || return 1
  while read -r id sha; do
    [ -n "$id" ] || continue
    # The newest that succeeded: not one waiting, refused or failed.
    status="$(api "deployments/$id/statuses?per_page=100")" || return 1
    if grep -q '"state": *"success"' <<< "$status"; then
      echo "$sha"
      return
    fi
  done <<< "$list"
}

# Makes the sites as they were at the commit last deployed, in
# target/sites-before, and compares. Leaves in target/sites-changes:
# `summary.md` to read, `changes.diff` in full, `names` (the sites to
# deploy) and `sites/`, their files. With "all", every site is to deploy.
changes() {
  local all="${1:-}" sha name host lines
  build
  cd ../target
  rm -rf sites-before sites-changes
  mkdir -p sites-before/sites sites-changes/sites
  sha="$(deployed)"
  if [ -n "$sha" ]; then
    git cat-file -e "$sha^{commit}" 2>/dev/null || git fetch --quiet --depth 1 origin "$sha"
    mkdir sites-before/source
    git -C .. archive "$sha" | tar -x -C sites-before/source
    (cd sites-before/source && cargo run --quiet --release --locked -p forgo_docs -- --sites) > /dev/null
    [ ! -d sites-before/source/target/sites ] || cp -R sites-before/source/target/sites/. sites-before/sites/
    # Its own build is no longer needed.
    rm -rf sites-before/source
  fi
  : > sites-changes/names
  : > sites-changes/changes.diff
  {
    echo "### What would change for the public"
    echo
    if [ -n "$sha" ]; then
      echo "Compared with commit \`${sha:0:7}\`, the last one deployed."
    else
      echo "Nothing has been deployed before."
    fi
    for name in $( (ls sites-before/sites; ls sites) | sort -u); do
      host="$name.forgo.software"
      echo
      if [ ! -d "sites/$name" ]; then
        echo "**$host**: no longer listed. This doesn't take it down: delete its Worker in Cloudflare."
        continue
      fi
      mkdir -p "sites-before/sites/$name"
      if diff -r "sites-before/sites/$name" "sites/$name" > /dev/null; then
        if [ "$all" != all ]; then
          echo "**$host**: no change, not deployed."
          continue
        fi
        echo "**$host**: no change, deployed again because every site was asked for."
      else
        { git diff --no-index --no-ext-diff --no-color --src-prefix=public-now/ --dst-prefix=new/ \
          "sites-before/sites/$name" "sites/$name" || true; } |
          sed -E '/^(diff|---|\+\+\+) /s#(public-now/|new/)(sites-before/)?sites/#\1#g' > one.diff
        cat one.diff >> sites-changes/changes.diff
        [ -n "$(ls -A "sites-before/sites/$name")" ] || printf '**New site.** '
        echo "**$host**:$(git diff --no-index --shortstat "sites-before/sites/$name" "sites/$name" || true)"
        lines="$(wc -l < one.diff | tr -d ' ')"
        echo
        echo "<details open><summary>Changes</summary>"
        echo
        echo '~~~~~~~~~~~~diff'
        # A summary may have 1 MiB: no more than this of each site.
        head -n 200 one.diff | LC_ALL=C cut -c 1-240 | iconv -c -f UTF-8 -t UTF-8
        echo '~~~~~~~~~~~~'
        # What the summary leaves out, it says.
        ! LC_ALL=C grep -q '.\{241\}' one.diff || echo "Lines longer than 240 bytes are cut."
        [ "$lines" -le 200 ] || echo "The first 200 of $lines lines. All of them are in \`changes.diff\`, in this run's artifact."
        echo "</details>"
        rm one.diff
      fi
      echo "$name" >> sites-changes/names
      cp -R "sites/$name" sites-changes/sites/
    done
  } > sites-changes/summary.md
  cd ../sites
}

# Whether HOST serves what's in DIR, byte for byte, with its headers.
same() {
  local host="$1" dir="$2" got
  got="$(mktemp -d)"
  # A new domain's name may not be known to this computer's DNS yet.
  local get=(curl --silent --show-error --max-time 20 --doh-url https://cloudflare-dns.com/dns-query)
  "${get[@]}" --fail --dump-header "$got/headers" --output "$got/index.html" "https://$host/" &&
    "${get[@]}" --fail --output "$got/site.css" "https://$host/site.css" &&
    [ "$("${get[@]}" --output "$got/404.html" --write-out '%{http_code}' "https://$host/no-such-page")" = 404 ] &&
    cmp "$got/index.html" "$dir/public/index.html" &&
    cmp "$got/site.css" "$dir/public/site.css" &&
    cmp "$got/404.html" "$dir/public/404.html" &&
    grep -qi '^content-security-policy: .*require-trusted-types-for' "$got/headers"
}

case "${1:-}" in
  build)
    build
    ;;
  show)
    name="${2:?which site? e.g. sites/sites.sh show yaml}"
    build
    tool
    exec npx --no-install wrangler dev --config "$SITES/$name/wrangler.json" --ip 127.0.0.1
    ;;
  changes)
    changes "${2:-}"
    sed '/^<details/,/^<\/details/d' ../target/sites-changes/summary.md
    if [ -t 1 ]; then
      git -C ../target diff --no-index sites-before/sites sites || true
    fi
    ;;
  check)
    build
    tool
    for site in "$SITES"/*/; do
      npx --no-install wrangler deploy --dry-run --config "${site}wrangler.json"
    done
    ;;
  deploy)
    if [ "${GITHUB_ACTIONS:-}" != true ]; then
      echo "Sites are deployed by the Sites workflow, once approved." >&2
      exit 1
    fi
    tool
    for site in "$SITES"/*/; do
      npx --no-install wrangler deploy --config "${site}wrangler.json"
    done
    ;;
  verify)
    for site in "$SITES"/*/; do
      host="$(node -p 'JSON.parse(require("fs").readFileSync(process.argv[1])).routes[0].pattern' "${site}wrangler.json")"
      # A new domain's certificate can take minutes.
      for attempt in $(seq "${ATTEMPTS:-1}"); do
        [ "$attempt" = 1 ] || sleep 15
        if same "$host" "$site"; then
          echo "$host is as built"
          continue 2
        fi
      done
      echo "$host isn't what was built" >&2
      exit 1
    done
    ;;
  *)
    sed -n '2,12s/^# \{0,1\}//p' sites.sh >&2
    exit 2
    ;;
esac
