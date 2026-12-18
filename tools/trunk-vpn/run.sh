#!/usr/bin/env bash
# Builds and runs a test in a simulated network:
#
#   run.sh            prototype of the routing and the SIP profiles
#   run.sh service    network service talkops-net (image `talkops-net:lab`,
#                     or the image in NET_IMAGE)
#
# The container has no network of its own; all namespaces, routes and firewall
# rules stay inside it. `--privileged` is necessary for nested network
# namespaces and their sysctl values. The service itself gets only NET_ADMIN.
set -euo pipefail
cd "$(dirname "$0")"
image=talkops-trunk-vpn-lab
docker build -q -t "$image" --build-arg "TALKOPS_VERSION=${TALKOPS_VERSION:-1.8.25}" .
if [ "${1:-}" = service ]; then
  shift
  image=talkops-trunk-vpn-service-lab
  docker build -q -t "$image" --build-arg "NET_IMAGE=${NET_IMAGE:-talkops-net:lab}" -f service.Dockerfile .
fi
docker run --rm --privileged --network none --name "$image" "$image" "$@"
