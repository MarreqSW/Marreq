#!/bin/sh
# Real client address behind an outer reverse proxy.
#
# Behind a proxy, every connection reaches this nginx from the proxy's address
# (in Docker, usually the bridge gateway), so Rocket would count every user's
# failed logins against that one address. MARREQ_TRUSTED_PROXIES lists the
# proxies whose X-Forwarded-For is believed, separated by spaces or commas:
# addresses, CIDR ranges, or `gateway` for the container's default gateway.
# Unset (the default): X-Forwarded-For is ignored, as any client can send it.
set -eu

conf=/etc/nginx/conf.d/00-marreq-real-ip.conf
rm -f "$conf"

proxies=$(printf '%s' "${MARREQ_TRUSTED_PROXIES:-}" | tr ',' ' ')
set -f
# shellcheck disable=SC2086 # split into words on purpose
set -- $proxies
if [ "$#" -eq 0 ]; then
  exit 0
fi

rules=
for proxy in "$@"; do
  if [ "$proxy" = gateway ]; then
    proxy=$(ip route | awk '$1 == "default" { print $3; exit }')
    if [ -z "$proxy" ]; then
      echo "30-marreq-real-ip: no default gateway; 'gateway' ignored" >&2
      continue
    fi
  fi
  case "$proxy" in
    *[!0-9a-fA-F.:/]*)
      echo "30-marreq-real-ip: MARREQ_TRUSTED_PROXIES: '$proxy' is not an address, a CIDR range or 'gateway'" >&2
      exit 1
      ;;
  esac
  rules="${rules}set_real_ip_from $proxy;
"
done

if [ -z "$rules" ]; then
  exit 0
fi
{
  printf '%s' "$rules"
  echo 'real_ip_header X-Forwarded-For;'
  # Skip trusted hops from the right; the first other address is the client.
  echo 'real_ip_recursive on;'
} > "$conf"
echo "30-marreq-real-ip: client address taken from X-Forwarded-For of: $*"
