#!/usr/bin/env bash
# Checks the talkops-net image in a network namespace of its own, with the
# restrictions of docker-compose.yml. The tunnel test with SIP calls is
# tools/trunk-vpn/run.sh service.
set -euo pipefail

image=${1:?usage: image.sh <image>}
name="talkops-net-ci-$$"
trap 'docker rm -f "$name" "$name-none" >/dev/null 2>&1 || true
  docker volume rm "$name" >/dev/null 2>&1 || true' EXIT
options=(--network none --read-only --cap-drop ALL --security-opt no-new-privileges:true
  -v "$name:/run/talkops-net")

docker run -d --name "$name" "${options[@]}" --cap-add NET_ADMIN "$image" >/dev/null
for _ in $(seq 20); do
  docker exec "$name" talkops-net healthcheck 2>/dev/null && break
  sleep 0.5
done
docker exec "$name" talkops-net healthcheck
# TalkOps runs as 10001:10001 and can use the socket; another user cannot.
docker run --rm "${options[@]}" --user 10001:10001 "$image" healthcheck
if docker run --rm "${options[@]}" --user 65534:65534 "$image" healthcheck 2>/dev/null; then
  echo "the socket must not accept other users" >&2
  exit 1
fi
# NET_ADMIN is bit 12.
docker exec "$name" grep -q '^CapEff:[[:space:]]*0000000000001000$' /proc/1/status
# The programs and the kernel modules work; `cleanup` uses ip and nft.
docker exec "$name" talkops-net cleanup
docker exec "$name" wg --version
docker exec "$name" sh -c 'ip link add talkwg-000001 type wireguard && talkops-net cleanup && ! ip link show talkwg-000001 2>/dev/null' ||
  echo "note: this kernel has no WireGuard; tunnel check skipped"
[ -z "$(docker exec "$name" ip -o link show type wireguard 2>/dev/null)" ]

# Without the capability the service must fail, not report success.
if docker run --rm --name "$name-none" "${options[@]}" "$image" cleanup; then
  echo "cleanup must fail without NET_ADMIN" >&2
  exit 1
fi
echo "talkops-net image checks passed"
