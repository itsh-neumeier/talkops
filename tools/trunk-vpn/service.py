#!/usr/bin/env python3
"""Test of the network service `talkops-net` (ADR 0056).

Uses the network of `lab.py`, but the real service makes the tunnels, the
routes and the firewall rules. The service has only the capability NET_ADMIN,
as in docker-compose.yml. All keys are lab values.
"""

import json
import os
import re
import signal
import socket
import sys
import time
import uuid

import lab
from lab import DIRECT_WAN, DNS, PBX, PROVIDER, VPNS, alive, fs, record, registered, sh, wait

SOCKET = "/run/talkops-net/net.sock"
LOG = "/lab/net.log"
IDS = {k: str(uuid.uuid4()) for k in VPNS}
TAG = {k: i.replace("-", "")[:6] for k, i in IDS.items()}
TABLE = {k: 0x54000000 | int(t, 16) for k, t in TAG.items()}


def start_service():
    setpriv = "setpriv --no-new-privs --bounding-set -all,+net_admin --inh-caps -all --regid 10001 --clear-groups"
    proc = lab.spawn(f"{setpriv} talkops-net >> {LOG} 2>&1", "pbx", "/dev/null")
    ready, _ = wait(lambda: request({"op": "status"}) is not None, 10)
    if not ready:
        raise RuntimeError(open(LOG).read())
    return proc


def request(message):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(60)
        try:
            s.connect(SOCKET)
        except OSError:
            return None
        s.sendall(json.dumps(message).encode() + b"\n")
        data = b""
        while part := s.recv(65536):
            data += part
    return json.loads(data)


def connection(k, **changes):
    return {
        "id": IDS[k],
        "endpoint": f"gw-{k}.customer.test:51820",
        "peer_public_key": lab.key(f"cust-{k}")[1],
        "private_key": open(lab.key(f"pbx-{k}")[0]).read().strip(),
        "preshared_key": None,
        "local_address": f"{VPNS[k]['net']}.2",
        "mtu": 1432,
        "keepalive": 25,
        "provider_networks": [f"{PROVIDER}/32"],
        "stun_server": f"{PROVIDER}:3478",
        **changes,
    }


def apply(*connections):
    return request({"op": "apply", "connections": list(connections)})


def status(k):
    found = [c for c in request({"op": "status"})["connections"] if c["id"] == IDS[k]]
    return found[0] if found else {}


def dns(gateways):
    if lab.dns_proc:
        lab.dns_proc.terminate()
        lab.dns_proc.wait()
    hosts = {"sip.provider.test": PROVIDER, "sbc.provider.test": PROVIDER}
    hosts |= {f"gw-{k}.customer.test": a for k, a in gateways.items()}
    records = " ".join(f"--host-record={h},{a}" for h, a in hosts.items())
    lab.dns_proc = lab.spawn(
        f"dnsmasq -k -h -R -p 53 --listen-address={DNS} --bind-interfaces --local-ttl=2 {records}"
        " --srv-host=_sip._udp.sip.provider.test,sbc.provider.test,5060,10,10",
        "prov",
        "/lab/dns.log",
    )


def leftovers(*keys):
    """Managed resources of these connections that the kernel still has."""
    links = sh("ip -o link", "pbx") + sh("ip -N rule", "pbx") + sh("nft list ruleset", "pbx")
    found = [t for k in keys for t in (TAG[k], str(TABLE[k]), f"{VPNS[k]['net']}.2") if t in links]
    for k in keys:
        if sh(f"ip route show table {TABLE[k]}", "pbx", check=False).startswith(("default", "unreach")):
            found.append(f"table {TABLE[k]}")
    return found


def main():
    os.makedirs(lab.OUT, exist_ok=True)
    os.makedirs(os.path.dirname(SOCKET), exist_ok=True)
    sh(f"chgrp 10001 {os.path.dirname(SOCKET)}; chmod 2770 {os.path.dirname(SOCKET)}")
    lab.build_network()
    gateways = {k: v["wan"] for k, v in VPNS.items()}
    dns(gateways)
    lab.spawn("python3 /lab/lab.py stun", "prov", "/lab/stun.log")
    for k in VPNS:
        lab.customer_gateway(k)
    lab.provider_conf()
    lab.start_fs("prov")

    service = start_service()
    pid = sh("pidof talkops-net")
    caps = re.search(r"CapEff:\s+(\w+)", open(f"/proc/{pid}/status").read()).group(1)
    record("S1", "Service runs with NET_ADMIN only", int(caps, 16) == 1 << 12, f"CapEff {caps}")

    apply(connection("a"), connection("b"))
    ok, took = wait(lambda: all(status(k).get("state") == "ready" for k in VPNS), 30)
    seen = {k: status(k).get("public_address") for k in VPNS}
    record("S2", "Both tunnels are ready with the customer address", ok and seen == gateways, f"{took} s, {seen}")

    literal = {k: {"ext-sip-ip": seen[k], "ext-rtp-ip": seen[k]} for k in VPNS}
    lab.pbx_conf({"external": ["d"], "vpn-a": ["a"], "vpn-b": ["b"]}, literal["a"], literal["b"])
    lab.start_fs("pbx")
    ok = all([registered(n)[0] for n in ("d", "a", "b")])
    view = lab.provider_view()
    want = {"acc-d": DIRECT_WAN, "acc-a": gateways["a"], "acc-b": gateways["b"]}
    record("S3", "Same provider address, one WAN for each trunk", ok and view == want, str(view))

    canary, out_a, out_b = lab.call_out("d", 1000), lab.call_out("a", 1001), lab.call_out("b", 1002)
    ok = all([canary, out_a, out_b]) and all(lab.audio_both(f"pbx-{n}", f"prov-{n}") for n in (1000, 1001, 1002))
    incoming = lab.call_in("a")
    ok = ok and bool(incoming) and lab.audio_both("pbx-in-vpn-a", "prov-in-a")
    record("S4", "Outgoing and incoming calls have audio in both directions", ok)
    fs("prov", f"uuid_kill {incoming}")

    # Inbound protection.
    def ask(ns):
        return sh("python3 /lab/lab.py probe 10.77.0.2", ns, check=False)

    sh(f"ip route add 10.77.0.2/32 via {PBX}", "rtr")
    customer, lan = ask("cust-a"), ask("rtr")
    record("S5", "Foreign INVITE from the customer network and the LAN is dropped", customer == lan == "no answer", f"{customer}, {lan}")
    apply(connection("a", provider_networks=[f"{PROVIDER}/32", "10.77.0.1/32"]), connection("b"))
    allowed = ask("cust-a")
    apply(connection("a"), connection("b"))
    record("S6", "A permitted network reaches the profile (control)", " 200 " in allowed, allowed)

    # Failures. Nobody helps the service.
    wg, dummy = f"talkwg-{TAG['a']}", f"talksip-{TAG['a']}"
    for label, fail in (
        ("WireGuard interface deleted", f"ip link del {wg}"),
        ("dummy interface deleted", f"ip link del {dummy}"),
        ("VPN route removed", f"ip route del default dev {wg} table {TABLE['a']}"),
        ("routing table flushed", f"ip route flush table {TABLE['a']}"),
        ("policy rule removed", "ip rule del from 10.77.0.2"),
        ("firewall table deleted", "nft delete table inet talkops_vpn"),
        ("firewall table flushed", "nft flush table inet talkops_vpn"),
    ):
        start = lab.leaks()
        sh(fail, "pbx")
        fs("pbx", "sofia profile vpn-a register gw-a")

        def repaired():
            rules = sh("nft list table inet talkops_vpn", "pbx", check=False)
            routes = sh(f"ip route show table {TABLE['a']}", "pbx", check=False)
            return (
                f'ip saddr 10.77.0.2 oifname != {{ "lo", "{wg}" }}' in rules
                and "unreachable default" in routes
                and f"default dev {wg}" in routes
                and "10.77.0.2" in sh("ip rule", "pbx")
                and "10.77.0.2/32" in sh(f"ip -4 addr show dev {dummy}", "pbx", check=False)
            )

        fixed, took = wait(repaired, 25)
        again, took2 = registered("a", 90)
        record(
            f"F{len([r for r in lab.results if r[0][0] == 'F']) + 1}",
            f"{label}: nothing leaks, the service repairs it",
            fixed and again and lab.leaks() == start,
            f"leaked {lab.leaks() - start}, repair {took} s, registration {took2} s",
        )
    record("S7", "Direct call and VPN B call survive all failures of VPN A", alive(canary) and alive(out_b))

    # Restart of the service.
    if not alive(out_a):
        out_a = lab.call_out("a", 1001)
    start = lab.leaks()
    os.kill(int(sh("pidof talkops-net")), signal.SIGTERM)
    service.wait(timeout=10)
    kept = bool(leftovers("a")) and status_down()
    service = start_service()
    # Longer than one reconciliation interval.
    time.sleep(12)
    idle = request({"op": "status"})["configured"] is False and bool(leftovers("a"))
    apply(connection("a"), connection("b"))
    ok = kept and idle and all(map(alive, (canary, out_a, out_b))) and lab.leaks() == start
    record("S8", "Service restart keeps tunnels, guards and calls", ok)

    # Addresses that belong to the host.
    bad = [
        connection("b", id=str(uuid.uuid4()), local_address=a) for a in (PBX, "192.168.10.77", "10.77.0.2")
    ]
    answer = apply(connection("a"), connection("b"), *bad)
    errors = [c["error"] for c in answer["connections"]]
    ok = errors[:2] == [None, None] and all(errors[2:]) and answer["error"] is None
    record("S9", "Addresses of the host, its LAN and other VPNs are rejected", ok and registered("d")[0], errors[2])
    refused = request({"op": "apply", "connections": [connection("a", endpoint="x;reboot:1")]})
    record("S10", "An invalid request changes nothing", refused["error"] == "invalid request" and not status("a").get("error"))
    apply(connection("a"), connection("b"))

    # The customer line gets a new address. DNS follows, WireGuard does not.
    new_wan = "203.0.113.99"
    start = lab.leaks()
    sh(
        f"ip addr del {gateways['a']}/24 dev wan; ip addr add {new_wan}/24 dev wan;"
        f" ip route add default via {VPNS['a']['gw']}",
        "cust-a",
    )
    sh(f"sed -i 's#{gateways['a']}/32#{new_wan}/32#' /lab/prov/conf/freeswitch.xml")
    fs("prov", "reloadxml")
    dns(gateways | {"a": new_wan})
    ok, took = wait(lambda: status("a").get("public_address") == new_wan, 300)
    back, took2 = wait(lambda: lab.provider_view().get("acc-a") == new_wan, 90)
    record("S11", "New customer address: the service finds it without help", ok and back and lab.leaks() == start, f"{took} s, registration {took2} s")

    # Removal.
    lab.profile_command("vpn-a", "stop")
    apply(connection("b"))
    rest = leftovers("a")
    ok = not rest and alive(canary) and alive(out_b) and bool(leftovers("b"))
    record("S12", "Removal of VPN A leaves nothing; other calls continue", ok, str(rest))
    os.kill(int(sh("pidof talkops-net")), signal.SIGTERM)
    service.wait(timeout=10)
    sh("talkops-net cleanup", "pbx")
    rest = leftovers("a", "b")
    foreign = PBX in sh("ip -4 addr", "pbx") and "default via 192.168.10.1" in sh("ip route", "pbx")
    record("S13", "Cleanup removes all managed resources and nothing else", not rest and foreign and alive(canary), str(rest))

    log = open(LOG).read()
    secrets = [open(f"/lab/pbx-{k}.key").read().strip() for k in VPNS]
    record("S14", "The service log has no key", not any(s in log for s in secrets))

    failed = [r for r in lab.results if not r[2]]
    print(f"\n{len(lab.results) - len(failed)} passed, {len(failed)} failed")
    if failed:
        print(log[-6000:])
    return 1 if failed else 0


def status_down():
    return request({"op": "status"}) is None


if __name__ == "__main__":
    sys.exit(main())
