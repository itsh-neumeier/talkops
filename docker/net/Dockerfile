# syntax=docker/dockerfile:1
#
# TalkOps network service for SIP trunks over WireGuard (ADR 0056). The only
# TalkOps image that needs NET_ADMIN. Build context: repository root.

ARG RUST_VERSION=1.97
ARG DEBIAN_RELEASE=trixie

FROM rust:${RUST_VERSION}-${DEBIAN_RELEASE} AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p talkops-net \
    && cp target/release/talkops-net /usr/local/bin/talkops-net

FROM debian:${DEBIAN_RELEASE}-slim
LABEL org.opencontainers.image.title="talkops-net" \
      org.opencontainers.image.description="TalkOps host network service (WireGuard for SIP trunks)" \
      org.opencontainers.image.source="https://github.com/itsh-neumeier/talkops" \
      org.opencontainers.image.licenses="AGPL-3.0-only"

RUN apt-get update && apt-get install -y --no-install-recommends iproute2 nftables wireguard-tools \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 talkops \
    && install -d -o 10001 -g 10001 -m 2770 /run/talkops-net

COPY --from=build /usr/local/bin/talkops-net /usr/local/bin/talkops-net

# Linux gives NET_ADMIN to a program of another user only with file
# capabilities, and `no-new-privileges` blocks these. So the service runs as
# root without any other capability. The group gives TalkOps access to the
# socket.
USER 0:10001
ENTRYPOINT ["/usr/local/bin/talkops-net"]
CMD ["serve"]
HEALTHCHECK --interval=30s --timeout=10s --start-period=10s --retries=3 CMD ["/usr/local/bin/talkops-net", "healthcheck"]
