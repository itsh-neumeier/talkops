#!/usr/bin/env bash
# Builds and runs the prototype. The container has no network of its own; all
# namespaces, routes and firewall rules stay inside it. `--privileged` is
# necessary for nested network namespaces and their sysctl values.
set -euo pipefail
cd "$(dirname "$0")"
docker build -q -t talkops-trunk-vpn-lab --build-arg "TALKOPS_VERSION=${TALKOPS_VERSION:-1.8.25}" .
docker run --rm --privileged --network none --name talkops-trunk-vpn-lab talkops-trunk-vpn-lab "$@"
