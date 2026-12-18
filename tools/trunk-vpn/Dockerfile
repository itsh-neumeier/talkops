# Test image for the "trunk over VPN" prototype. Not for production use.
ARG TALKOPS_VERSION=1.8.25
FROM ghcr.io/itsh-neumeier/talkops-freeswitch:${TALKOPS_VERSION}
USER root
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        dnsmasq-base iproute2 iputils-ping nftables procps python3 wireguard-tools \
    && rm -rf /var/lib/apt/lists/*
COPY lab.py /lab/lab.py
HEALTHCHECK NONE
ENTRYPOINT ["python3", "/lab/lab.py"]
