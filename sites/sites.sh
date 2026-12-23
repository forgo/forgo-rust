#!/usr/bin/env bash
# The libraries' public sites: made, shown on this computer, checked and
# deployed. See README.md.
#
#   sites/sites.sh build        make them, in target/sites
#   sites/sites.sh show NAME    make them, and serve NAME's on this computer
#   sites/sites.sh check        what CI does to a pull request: make them and
#                               run a deployment without sending it
#   sites/sites.sh deploy       CI only, once approved
#   sites/sites.sh verify       are the public sites what's in target/sites?
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
SITES="../target/sites"
export WRANGLER_SEND_METRICS=false WRANGLER_HIDE_BANNER=true

build() {
  (cd .. && cargo run --quiet --release --locked -p forgo_docs -- --sites)
}

tool() {
  # Exactly the locked versions, and none of their install scripts.
  [ -d node_modules ] || npm ci --ignore-scripts --no-audit --no-fund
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
    sed -n '2,11s/^# \{0,1\}//p' sites.sh >&2
    exit 2
    ;;
esac
