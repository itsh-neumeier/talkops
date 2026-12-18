# Test image for the network service: the prototype image plus the binary of
# the image talkops-net. Not for production use.
ARG NET_IMAGE=talkops-net:lab
FROM ${NET_IMAGE} AS net
FROM talkops-trunk-vpn-lab
COPY --from=net /usr/local/bin/talkops-net /usr/local/bin/talkops-net
COPY service.py /lab/service.py
ENTRYPOINT ["python3", "-u", "/lab/service.py"]
