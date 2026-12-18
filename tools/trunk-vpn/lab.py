#!/usr/bin/env python3
"""Prototype for docs/proposals/trunk-over-vpn.md (work package 2).

Builds this network in one container and runs real FreeSWITCH and WireGuard:

    pbx --- rtr --- inet --- prov     direct path, WAN 198.51.100.10
     |               |
     +== wg-a == cust-a               customer A,  WAN 203.0.113.20
     +== wg-b == cust-b               customer B,  WAN 198.18.2.20

`prov` is the SIP provider (FreeSWITCH, DNS, STUN). It accepts each customer
account only from the WAN address of that customer. The `pbx` profiles use the
settings of the TalkOps profile `external`. All credentials are lab values.
"""

import math
import os
import re
import socket
import struct
import subprocess
import sys
import time

PROVIDER, PROVIDER2, DNS = "192.0.2.10", "192.0.2.11", "192.0.2.53"
PBX, DIRECT_WAN = "192.168.10.2", "198.51.100.10"
VPNS = {
    "a": {"net": "10.77.0", "wan": "203.0.113.20", "gw": "203.0.113.1", "table": 7001},
    "b": {"net": "10.78.0", "wan": "198.18.2.20", "gw": "198.18.2.1", "table": 7002},
}
OUT = "/lab/out"
results = []


# --- helpers ---------------------------------------------------------------


def sh(cmd, ns=None, check=True):
    if ns:
        cmd = ["ip", "netns", "exec", ns, "sh", "-c", cmd]
    else:
        cmd = ["sh", "-c", cmd]
    res = subprocess.run(cmd, capture_output=True, text=True)
    if check and res.returncode:
        raise RuntimeError(f"{ns}: {cmd[-1]}\n{res.stdout}{res.stderr}")
    return (res.stdout + res.stderr).strip()


def spawn(cmd, ns, log):
    return subprocess.Popen(
        ["ip", "netns", "exec", ns, "sh", "-c", "exec " + cmd],
        stdout=open(log, "w"),
        stderr=subprocess.STDOUT,
    )


def fs(instance, cmd):
    return sh(f"fs_cli -p lab -x '{cmd}'", instance, check=False)


def wait(what, seconds):
    """Waits for a true value; returns it and the seconds that it took."""
    start = time.monotonic()
    while True:
        value = what()
        took = time.monotonic() - start
        if value or took > seconds:
            return value, round(took, 1)
        time.sleep(0.25)


def record(ident, text, ok, detail=""):
    results.append((ident, text, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'}  {ident:<4} {text}  [{detail}]", flush=True)


def counter(ns, name):
    out = sh(f"nft list counter inet lab {name}", ns)
    return int(re.search(r"packets (\d+)", out).group(1))


def leaks():
    """Packets with a VPN source address that the direct router received."""
    return counter("rtr", "leak")


# --- network ---------------------------------------------------------------


def link(ns1, if1, addr1, ns2, if2, addr2):
    sh(f"ip link add {if1} netns {ns1} type veth peer name {if2} netns {ns2}")
    for ns, dev, addr in ((ns1, if1, addr1), (ns2, if2, addr2)):
        sh(f"ip addr add {addr} dev {dev}; ip link set {dev} up", ns)


def router(ns, wan, gateway):
    sh(
        f"""sysctl -qw net.ipv4.ip_forward=1
        ip route add default via {gateway}
        nft -f - <<'N'
        table inet lab {{
          counter leak {{}}
          counter dns {{}}
          counter rtp_out {{}}
          counter rtp_in {{}}
          counter sip2 {{}}
          counter fragments {{}}
          chain raw {{
            type filter hook prerouting priority -450;
            ip frag-off & 0x3fff != 0 counter name fragments
          }}
          chain from_lan {{
            type filter hook prerouting priority -300;
            iifname "lan" ip saddr {{ 10.77.0.0/24, 10.78.0.0/24 }} counter name leak
          }}
          chain transit {{
            type filter hook forward priority 0;
            udp dport 53 counter name dns
            ip daddr {PROVIDER2} counter name sip2
            ip daddr {PROVIDER} udp dport 16384-32768 counter name rtp_out
            ip saddr {PROVIDER} udp sport 16384-32768 counter name rtp_in
          }}
          chain source_nat {{
            type nat hook postrouting priority 100;
            oifname "{wan}" masquerade
          }}
        }}
N""",
        ns,
    )


def build_network():
    for ns in ("pbx", "rtr", "inet", "prov", "cust-a", "cust-b"):
        sh(f"ip netns add {ns}")
        sh("ip link set lo up", ns)
    link("pbx", "eth0", f"{PBX}/24", "rtr", "lan", "192.168.10.1/24")
    link("rtr", "wan", f"{DIRECT_WAN}/24", "inet", "to-rtr", "198.51.100.1/24")
    link("prov", "eth0", f"{PROVIDER}/24", "inet", "to-prov", "192.0.2.1/24")
    for k, v in VPNS.items():
        link(f"cust-{k}", "wan", f"{v['wan']}/24", "inet", f"to-{k}", f"{v['gw']}/24")
        router(f"cust-{k}", "wan", v["gw"])
        # Customer line with PPPoE.
        sh("ip link set wan mtu 1492", f"cust-{k}")
        sh(f"ip link set to-{k} mtu 1492", "inet")
    router("rtr", "wan", "198.51.100.1")
    sh("sysctl -qw net.ipv4.ip_forward=1", "inet")
    # The Internet has no route to private addresses.
    sh("ip route add blackhole 10.0.0.0/8; ip route add blackhole 192.168.0.0/16", "inet")
    sh(f"ip addr add {PROVIDER2}/24 dev eth0; ip addr add {DNS}/24 dev eth0", "prov")
    sh("ip route add default via 192.0.2.1", "prov")
    sh(
        f"""nft -f - <<'N'
        table ip lab {{ chain from_lan {{
          type nat hook prerouting priority -100;
          ip daddr {PROVIDER2} udp dport 5060 dnat to {PROVIDER}
        }}
        }}
N""",
        "prov",
    )
    sh("ip route add default via 192.168.10.1", "pbx")
    # Strict reverse-path filter, the strongest host setting.
    sh("sysctl -qw net.ipv4.conf.all.rp_filter=1 net.ipv4.conf.default.rp_filter=1", "pbx")
    os.makedirs("/etc/netns/pbx", exist_ok=True)
    with open("/etc/netns/pbx/resolv.conf", "w") as f:
        f.write(f"nameserver {DNS}\noptions timeout:1 attempts:1\n")


def key(name):
    path = f"/lab/{name}.key"
    if not os.path.exists(path):
        sh(f"umask 077; wg genkey > {path}; wg pubkey < {path} > {path}.pub")
    return path, open(path + ".pub").read().strip()


def customer_gateway(k):
    v = VPNS[k]
    private, _ = key(f"cust-{k}")
    _, peer = key(f"pbx-{k}")
    sh(
        f"""ip link add wg0 type wireguard
        wg set wg0 listen-port 51820 private-key {private} \
          peer {peer} allowed-ips {v["net"]}.2/32
        ip addr add {v["net"]}.1/24 dev wg0; ip link set wg0 mtu 1432 up""",
        f"cust-{k}",
    )


def vpn_address(k):
    """Stable local address, policy rule and both failure guards."""
    v = VPNS[k]
    addr = f"{v['net']}.2"
    sh(
        f"""ip link add sip-{k} type dummy; ip link set sip-{k} up
        ip route add unreachable default metric 4278198272 table {v["table"]}
        ip rule add from {addr} lookup {v["table"]} priority {v["table"]}
        nft add table inet guard
        nft 'add chain inet guard out {{ type filter hook output priority 0; }}'
        nft 'add rule inet guard out ip saddr {addr} oifname != {{ "wg-{k}", "lo" }} counter drop'
        ip addr add {addr}/32 dev sip-{k}""",
        "pbx",
    )


def vpn_up(k, endpoint=None):
    v = VPNS[k]
    private, _ = key(f"pbx-{k}")
    _, peer = key(f"cust-{k}")
    sh(
        f"""ip link add wg-{k} type wireguard
        wg set wg-{k} private-key {private} peer {peer} allowed-ips 0.0.0.0/0 \
          endpoint {endpoint or v["wan"]}:51820 persistent-keepalive 25
        ip link set wg-{k} mtu 1432 up
        ip route add default dev wg-{k} table {v["table"]} metric 100""",
        "pbx",
    )


# --- FreeSWITCH ------------------------------------------------------------

MODULES = (
    "mod_console mod_event_socket mod_sofia mod_commands mod_dptools mod_dialplan_xml "
    "mod_sndfile mod_tone_stream"
).split()


def params(values):
    return "".join(f'<param name="{k}" value="{v}"/>' for k, v in values.items())


def write_conf(instance, sofia, dialplan, directory=""):
    base = f"/lab/{instance}"
    for d in ("conf", "log", "db", "run", "cache", "storage"):
        os.makedirs(f"{base}/{d}", exist_ok=True)
    modules = "".join(f'<load module="{m}"/>' for m in MODULES)
    acl = f'<list name="provider" default="deny"><node type="allow" cidr="{PROVIDER}/32"/></list>'
    doc = f"""<document type="freeswitch/xml">
<section name="configuration">
<configuration name="modules.conf"><modules>{modules}</modules></configuration>
<configuration name="switch.conf"><settings>{params({"rtp-start-port": 16384, "rtp-end-port": 32768, "loglevel": "debug"})}</settings></configuration>
<configuration name="console.conf"><mappings><map name="all" value="console,debug,info,notice,warning,err,crit,alert"/></mappings><settings>{params({"colorize": "false", "loglevel": "debug"})}</settings></configuration>
<configuration name="event_socket.conf"><settings>{params({"listen-ip": "127.0.0.1", "listen-port": 8021, "password": "lab"})}</settings></configuration>
<configuration name="acl.conf"><network-lists>{acl}</network-lists></configuration>
<configuration name="sofia.conf"><global_settings>{params({"log-level": 0})}</global_settings><profiles>{sofia}</profiles></configuration>
</section>
<section name="dialplan">{dialplan}</section>
<section name="directory">{directory}</section>
</document>"""
    with open(f"{base}/conf/freeswitch.xml", "w") as f:
        f.write(doc)


def gateway(name, proxy="sip.provider.test"):
    return f'<gateway name="gw-{name}">' + params(
        {
            "username": f"acc-{name}",
            "password": f"lab-{name}",
            "realm": "sip.provider.test",
            "proxy": proxy,
            "register": "true",
            "expire-seconds": 60,
            "retry-seconds": 5,
            "ping": 15,
        }
    ) + "</gateway>"


def profile(name, ip, gateways, extra=None):
    """The settings of `external` in crates/talkops-api/src/fsxml/sofia.rs.

    `rtp-timer-name` is an addition. `None` in `extra` removes a setting.
    """
    settings = {
        "context": "public",
        "dialplan": "XML",
        "sip-ip": ip,
        "rtp-ip": ip,
        "sip-port": 5080,
        "auth-calls": "false",
        "inbound-codec-prefs": "G722,PCMA,PCMU",
        "outbound-codec-prefs": "G722,PCMA,PCMU",
        "inbound-late-negotiation": "true",
        "dtmf-type": "rfc2833",
        "rtp-timeout-sec": 300,
        "rtp-timer-name": "soft",
        **(extra or {}),
    }
    settings = {k: v for k, v in settings.items() if v is not None}
    return (
        f'<profile name="{name}"><gateways>{"".join(gateways)}</gateways>'
        f"<settings>{params(settings)}</settings></profile>"
    )


def pbx_conf(gateways, vpn_a_extra=None, vpn_b_extra=None):
    """`gateways`: profile -> gateway names."""
    g = {p: [gateway(n) for n in names] for p, names in gateways.items()}
    sofia = profile("external", "$${local_ip_v4}", g["external"])
    sofia += profile("vpn-a", "10.77.0.2", g["vpn-a"], vpn_a_extra)
    # Customer B tests address discovery and the access list.
    sofia += profile(
        "vpn-b",
        "10.78.0.2",
        g["vpn-b"],
        {
            "apply-inbound-acl": "provider",
            "ext-sip-ip": f"stun:{PROVIDER}",
            "ext-rtp-ip": f"stun:{PROVIDER}",
            **(vpn_b_extra or {}),
        },
    )
    write_conf("pbx", sofia, answer("public", f"{OUT}/pbx-in-${{sofia_profile_name}}.wav", 440))


def answer(context, wav, tone):
    return (
        f'<context name="{context}"><extension name="all"><condition>'
        '<action application="set" data="RECORD_STEREO=true"/>'
        '<action application="answer"/>'
        f'<action application="record_session" data="{wav}"/>'
        f'<action application="playback" data="tone_stream://%(1000,0,{tone});loops=-1"/>'
        "</condition></extension></context>"
        '<context name="tone"><extension name="all"><condition>'
        '<action application="playback" data="tone_stream://%(1000,0,${destination_number});loops=-1"/>'
        "</condition></extension></context>"
    )


def provider_conf():
    users = ""
    for name, source in (("d", DIRECT_WAN), ("a", VPNS["a"]["wan"]), ("b", VPNS["b"]["wan"])):
        users += f'<user id="acc-{name}"><params>' + params(
            {"password": f"lab-{name}", "auth-acl": f"{source}/32"}
        ) + "</params></user>"
    settings = params(
        {
            "context": "provider",
            "dialplan": "XML",
            "sip-ip": PROVIDER,
            "rtp-ip": PROVIDER,
            "sip-port": 5060,
            "auth-calls": "true",
            "apply-nat-acl": "rfc1918.auto",
            "force-register-domain": "sip.provider.test",
            "force-register-db-domain": "sip.provider.test",
            # A provider sends audio without waiting for the first packet.
            "rtp-timer-name": "soft",
            "inbound-codec-prefs": "PCMA",
            "outbound-codec-prefs": "PCMA",
        }
    )
    write_conf(
        "prov",
        f'<profile name="provider"><settings>{settings}</settings></profile>',
        answer("provider", f"{OUT}/prov-${{destination_number}}.wav", 880),
        f'<domain name="sip.provider.test"><groups><group name="g"><users>{users}</users></group></groups></domain>',
    )


def start_fs(instance):
    base = f"/lab/{instance}"
    proc = spawn(
        f"stdbuf -oL -eL freeswitch -nonat -np -c -conf {base}/conf -log {base}/log -db {base}/db"
        f" -run {base}/run -cache {base}/cache -storage {base}/storage",
        instance,
        f"{base}/console.log",
    )
    ready, _ = wait(lambda: "is ready" in fs(instance, "status"), 60)
    if not ready:
        raise RuntimeError(open(f"{base}/console.log").read()[-3000:])
    return proc


def profile_command(name, action):
    """FreeSWITCH refuses `stop` and `restart` in the first 10 seconds."""
    command = f"sofia profile {name} {action}"
    done, _ = wait(lambda: "must be up for at least" not in fs("pbx", command), 15)
    if not done:
        raise RuntimeError(f"{command}: refused")


def gateway_state(name):
    out = fs("pbx", f"sofia status gateway gw-{name}")
    state = re.search(r"^State\s+(\S+)", out, re.M)
    return state.group(1) if state else "missing"


def registered(name, seconds=40):
    return wait(lambda: gateway_state(name) == "REGED", seconds)


def ext_sip_ip():
    found = re.search(r"^Ext-SIP-IP\s+(\S+)", fs("pbx", "sofia status profile vpn-b"), re.M)
    return found.group(1) if found else ""


def provider_view():
    """account -> source address that the provider sees."""
    out = fs("prov", "sofia status profile provider reg")
    users = re.findall(r"^User:\s+(\S+?)@", out, re.M)
    return dict(zip(users, re.findall(r"^IP:\s+(\S+)", out, re.M)))


def originate(instance, target, wav, tone):
    out = fs(
        instance,
        f"originate {{originate_timeout=15}}{target} {tone} XML tone",
    )
    if not out.startswith("+OK"):
        print(f"      {instance}: {target}: {out}", flush=True)
        return ""
    uuid = out.removeprefix("+OK ").strip()
    fs(instance, f"uuid_setvar {uuid} RECORD_STEREO true")
    fs(instance, f"uuid_record {uuid} start {OUT}/{wav}.wav")
    return uuid


def call_out(name, number):
    """Starts a call on a trunk; returns the channel ID."""
    return originate("pbx", f"sofia/gateway/gw-{name}/{number}", f"pbx-{number}", 440)


def call_in(name):
    """The provider calls the registered contact of the account."""
    contact = fs("prov", f"sofia_contact provider/acc-{name}@sip.provider.test")
    return originate("prov", contact, f"prov-in-{name}", 880)


def alive(uuid, instance="pbx"):
    return fs(instance, f"uuid_exists {uuid}") == "true"


def hears(path, freq):
    """True when the last second of the received (left) channel has the tone.

    The WAV header is complete only after the recording. All recordings are
    16 bit, stereo, 8 kHz (PCMA calls).
    """
    rate = 8000
    if not os.path.exists(path):
        return False
    with open(path, "rb") as f:
        raw = f.read()[44:]
    raw = raw[: len(raw) // 4 * 4][-4 * rate :]
    if len(raw) < 4 * rate:
        return False
    data = struct.unpack(f"<{len(raw) // 2}h", raw)[::2]

    def power(f):
        re_ = sum(x * math.cos(2 * math.pi * f * i / rate) for i, x in enumerate(data))
        im = sum(x * math.sin(2 * math.pi * f * i / rate) for i, x in enumerate(data))
        return math.hypot(re_, im) / len(data)

    other = 440 if freq == 880 else 880
    return power(freq) > 100 and power(freq) > 10 * power(other)


def audio_both(pbx_wav, prov_wav, seconds=15):
    return wait(
        lambda: hears(f"{OUT}/{pbx_wav}.wav", 880) and hears(f"{OUT}/{prov_wav}.wav", 440), seconds
    )[0]


def dns(address):
    """Publishes the provider host with SRV and a short TTL."""
    global dns_proc
    if dns_proc:
        dns_proc.terminate()
        dns_proc.wait()
    dns_proc = spawn(
        f"dnsmasq -k -h -R -p 53 --listen-address={DNS} --bind-interfaces --local-ttl=2"
        " --log-queries --log-facility=-"
        f" --host-record=sbc.provider.test,{address} --host-record=sip.provider.test,{address}"
        " --srv-host=_sip._udp.sip.provider.test,sbc.provider.test,5060,10,10",
        "prov",
        "/lab/dns.log",
    )


dns_proc = None


def stun_server():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind((PROVIDER, 3478))
    while True:
        data, (ip, port) = sock.recvfrom(2048)
        if len(data) < 20 or data[:2] != b"\x00\x01":
            continue
        print(ip, port, flush=True)
        mapped = struct.pack("!HHBBH4s", 1, 8, 0, 1, port, socket.inet_aton(ip))
        sock.sendto(struct.pack("!HH", 0x0101, len(mapped)) + data[4:20] + mapped, (ip, port))


def probe(target):
    """Sends an INVITE as a host in the customer network; prints the answer."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.connect((target, 5080))
    ip, port = sock.getsockname()
    sdp = f"v=0\r\no=- 1 1 IN IP4 {ip}\r\ns=-\r\nc=IN IP4 {ip}\r\nt=0 0\r\nm=audio 40000 RTP/AVP 8\r\n"
    tag = f"{time.time_ns()}"
    sock.send(
        (
            f"INVITE sip:100@{target}:5080 SIP/2.0\r\nVia: SIP/2.0/UDP {ip}:{port};branch=z9hG4bK{tag}\r\n"
            f"Max-Forwards: 70\r\nFrom: <sip:x@{ip}>;tag={tag}\r\nTo: <sip:100@{target}>\r\n"
            f"Call-ID: {tag}\r\nCSeq: 1 INVITE\r\nContact: <sip:x@{ip}:{port}>\r\n"
            f"Content-Type: application/sdp\r\nContent-Length: {len(sdp)}\r\n\r\n{sdp}"
        ).encode()
    )
    sock.settimeout(3)
    last = "no answer"
    try:
        while True:
            last = sock.recv(4096).split(b"\r\n")[0].decode()
            if not last.startswith("SIP/2.0 1"):
                break
    except OSError:
        pass
    print(last)


# --- tests -----------------------------------------------------------------


def main():
    os.makedirs(OUT, exist_ok=True)
    build_network()
    dns(PROVIDER)
    spawn("python3 /lab/lab.py stun", "prov", "/lab/stun.log")
    customer_gateway("a")
    customer_gateway("b")
    provider_conf()
    start_fs("prov")

    # 1. FreeSWITCH starts before any VPN address exists.
    all_direct = {"external": ["d", "a"], "vpn-a": [], "vpn-b": []}
    pbx_conf(all_direct)
    pbx = start_fs("pbx")
    ok, took = registered("d")
    running = fs("pbx", "sofia status")
    record("P1", "Direct trunk registers while VPN profiles cannot bind", ok and "10.77.0.2" not in running, f"{took} s")
    canary = call_out("d", 1000)
    record("P2", "Direct call has audio in both directions", bool(canary) and audio_both("pbx-1000", "prov-1000"))
    state = gateway_state("a")
    record("P3", "Provider rejects the customer account on the direct path", state != "REGED", state)

    # 2. The VPN appears later. The account moves to the new profile.
    for k in VPNS:
        vpn_address(k)
        vpn_up(k)
    vpn = {"external": ["d"], "vpn-a": ["a"], "vpn-b": ["b"]}
    pbx_conf(vpn, {"rtp-timer-name": None})
    fs("pbx", "reloadxml")
    fs("pbx", "sofia profile external killgw gw-a")
    wait(lambda: gateway_state("a") == "missing", 15)
    for k in VPNS:
        fs("pbx", f"sofia profile vpn-{k} start")
    ok_a, took_a = registered("a")
    ok_b, took_b = registered("b")
    record("P4", "VPN profiles start later; both customer accounts register", ok_a and ok_b, f"{took_a} s, {took_b} s")
    seen = provider_view()
    want = {"acc-d": DIRECT_WAN, "acc-a": VPNS["a"]["wan"], "acc-b": VPNS["b"]["wan"]}
    record("P5", "Same provider address, one WAN for each trunk", seen == want, str(seen))

    # 3. Address discovery. FreeSWITCH does not bind the STUN query to sip-ip.
    sources = sorted({line.split()[0] for line in open("/lab/stun.log") if line.strip()})
    found = ext_sip_ip()
    record("P6", "STUN of a VPN profile bypasses the tunnel (known limit)", sources == [DIRECT_WAN], f"STUN source {sources}, ext-sip-ip {found}")
    silent = call_out("a", 1003)
    heard = wait(lambda: hears(f"{OUT}/prov-1003.wav", 440), 12)[0]
    record("P7", "Without an RTP timer an announcement behind NAT stays silent (control)", bool(silent) and not heard)
    fs("pbx", f"uuid_kill {silent}")
    pbx_conf(vpn, None, {"ext-sip-ip": VPNS["b"]["wan"], "ext-rtp-ip": VPNS["b"]["wan"]})
    fs("pbx", "reloadxml")
    profile_command("vpn-a", "restart")
    profile_command("vpn-b", "restart")
    wait(lambda: ext_sip_ip() == VPNS["b"]["wan"], 30)
    registered("a")
    ok, took = registered("b")
    record("P8", "An explicit customer address works; the direct call continues", ok and ext_sip_ip() == VPNS["b"]["wan"] and alive(canary), f"{took} s")

    # 4. Concurrent calls.
    before = {ns: (counter(ns, "rtp_out"), counter(ns, "rtp_in")) for ns in ("cust-a", "cust-b")}
    out_a, out_b = call_out("a", 1001), call_out("b", 1002)
    ok = bool(out_a and out_b) and audio_both("pbx-1001", "prov-1001") and audio_both("pbx-1002", "prov-1002")
    record("P9", "Outgoing calls on both VPN trunks have audio in both directions", ok)
    flow = {ns: (counter(ns, "rtp_out") - b[0], counter(ns, "rtp_in") - b[1]) for ns, b in before.items()}
    record("P10", "RTP uses the selected WAN in both directions", all(min(f) > 50 for f in flow.values()), str(flow))
    in_a, in_b = call_in("a"), call_in("b")
    ok = bool(in_a and in_b) and audio_both("pbx-in-vpn-a", "prov-in-a") and audio_both("pbx-in-vpn-b", "prov-in-b")
    record("P11", "Incoming calls on both VPN trunks have audio in both directions", ok)
    for uuid in (in_a, in_b):
        fs("prov", f"uuid_kill {uuid}")

    # 5. Inbound protection. A probe comes from the customer network.
    def ask(k):
        return sh(f"python3 /lab/lab.py probe {VPNS[k]['net']}.2", f"cust-{k}", check=False)

    plain, acl = ask("a"), ask("b")
    record("P12", "Without protection a customer host can place a call (control)", " 200 " in plain, plain)
    record("P13", "Sofia access list rejects a foreign INVITE", " 403 " in acl, acl)
    sh(
        f"""nft 'add chain inet guard in {{ type filter hook input priority 0; }}'
        nft 'add rule inet guard in iifname "wg-a" ct state established,related accept'
        nft 'add rule inet guard in iifname "wg-a" ip saddr != {PROVIDER} counter drop'""",
        "pbx",
    )
    blocked = ask("a")
    call = call_in("a")
    record("P14", "Firewall blocks the foreign INVITE, provider calls still arrive", blocked == "no answer" and bool(call), blocked)
    fs("prov", f"uuid_kill {call}")

    # 6. MTU on a PPPoE line: full tunnel packets without fragmentation.
    ping = f"ping -c1 -W2 -M do -I 10.77.0.2 {PROVIDER} -s "
    fragments = counter("cust-a", "fragments")
    fits = " 0% packet loss" in sh(ping + str(1432 - 28), "pbx", check=False)
    fits = fits and counter("cust-a", "fragments") == fragments
    sh("ip link set wg-a mtu 1452", "pbx")
    large = " 0% packet loss" in sh(ping + str(1452 - 28), "pbx", check=False)
    sh("ip link set wg-a mtu 1432", "pbx")
    split = counter("cust-a", "fragments") - fragments
    record("P15", "MTU 1432 passes a PPPoE line whole, 1452 gives fragments", fits and split > 0, f"1452: {split} fragments, arrived: {large}")

    # 7. DNS path.
    record("P16", "DNS of all trunks uses the direct path (known limit)", counter("rtr", "dns") > 0 and counter("cust-a", "dns") == 0, f"direct {counter('rtr', 'dns')}, customer A {counter('cust-a', 'dns')}")
    base = counter("cust-a", "sip2")
    dns(PROVIDER2)
    moved, took = wait(lambda: counter("cust-a", "sip2") > base, 90)
    record("P17", "A changed DNS record is used without a restart", moved, f"{took} s")
    dns(PROVIDER)

    # 8. Failures during calls. Guards active.
    for label, fail, heal in (
        ("interface deleted", "ip link del wg-a", lambda: vpn_up("a")),
        ("VPN route removed", "ip route del default dev wg-a table 7001", lambda: sh("ip route add default dev wg-a table 7001 metric 100", "pbx")),
        ("whole VPN table flushed", "ip route flush table 7001", lambda: sh("ip route add default dev wg-a table 7001 metric 100; ip route add unreachable default metric 4278198272 table 7001", "pbx")),
        ("policy rule removed", "ip rule del priority 7001", lambda: sh("ip rule add from 10.77.0.2 lookup 7001 priority 7001", "pbx")),
    ):
        if not alive(out_a):
            out_a = call_out("a", 1001)
        start = leaks()
        sent = int(re.search(r"packets (\d+)", sh("nft list chain inet guard out | grep 10.77", "pbx")).group(1))
        sh(fail, "pbx")
        fs("pbx", "sofia profile vpn-a register gw-a")
        # SIP has tried the failed path; RTP has 50 packets a second.
        wait(lambda: gateway_state("a") != "REGED", 15)
        time.sleep(3)
        dropped = int(re.search(r"packets (\d+)", sh("nft list chain inet guard out | grep 10.77", "pbx")).group(1)) - sent
        heal()
        again, took = registered("a", 60)
        reached = provider_view().get("acc-a") == VPNS["a"]["wan"]
        record(f"F{len([r for r in results if r[0][0] == 'F']) + 1}", f"{label}: nothing on the direct path, registration recovers", leaks() == start and again and reached, f"leaked {leaks() - start}, firewall dropped {dropped}, recovery {took} s")

    # 9. Control: the same failure without guards leaks.
    start = leaks()
    sh("nft flush chain inet guard out; ip route del unreachable default table 7001; ip route del default dev wg-a table 7001", "pbx")
    fs("pbx", "sofia profile vpn-a register gw-a")
    leaked, _ = wait(lambda: leaks() > start, 15)
    record("F5", "Without guards the same failure leaks (control)", leaked, f"leaked {leaks() - start}")
    sh(
        """ip route add default dev wg-a table 7001 metric 100
        ip route add unreachable default metric 4278198272 table 7001
        nft 'add rule inet guard out ip saddr 10.77.0.2 oifname != { "wg-a", "lo" } counter drop'
        nft 'add rule inet guard out ip saddr 10.78.0.2 oifname != { "wg-b", "lo" } counter drop'""",
        "pbx",
    )
    registered("a", 60)

    # 10. The customer line gets a new address.
    new_wan = "203.0.113.99"
    start = leaks()
    sh(f"ip addr del {VPNS['a']['wan']}/24 dev wan; ip addr add {new_wan}/24 dev wan; ip route add default via {VPNS['a']['gw']}", "cust-a")
    sh(f"sed -i 's#{VPNS['a']['wan']}/32#{new_wan}/32#' /lab/prov/conf/freeswitch.xml")
    fs("prov", "reloadxml")
    # WireGuard follows a peer that sends first. The keepalive interval is 25 s.
    roamed, took = wait(lambda: new_wan in sh("wg show wg-a endpoints", "pbx"), 30)
    if not roamed:
        sh(f"wg set wg-a peer {key('cust-a')[1]} endpoint {new_wan}:51820", "pbx")
    back, took2 = wait(lambda: provider_view().get("acc-a") == new_wan, 90)
    record("F6", "New customer WAN address: registration recovers", back and leaks() == start, f"endpoint changed without help: {bool(roamed)} after {took} s; registration {took2} s")

    # 11. Profile lifecycle.
    profile_command("vpn-a", "restart")
    ok, took = registered("a", 60)
    record("L1", "Restart of one VPN profile recovers", ok, f"{took} s")
    other = alive(out_b)
    refused = fs("pbx", "sofia profile vpn-a stop").splitlines()[0]
    record("L2", "FreeSWITCH refuses a stop directly after a start (known limit)", "at least 10 seconds" in refused, refused)
    profile_command("vpn-a", "stop")
    stopped, _ = wait(lambda: "10.77.0.2" not in fs("pbx", "sofia status"), 20)
    record("L3", "VPN B call survives all changes of VPN A", other and alive(out_b) and bool(stopped), f"profile stopped: {bool(stopped)}")
    # The canary started before the first VPN existed.
    record("L4", "Direct call survives every step with audio", alive(canary) and hears(f"{OUT}/pbx-1000.wav", 880) and hears(f"{OUT}/prov-1000.wav", 440))

    # 12. Detection of the local address with a wrong default route.
    fs("pbx", "shutdown")
    pbx.wait(timeout=60)
    sh("ip route replace default dev wg-b", "pbx")
    pbx = start_fs("pbx")
    without = fs("pbx", "global_getvar local_ip_v4")
    fs("pbx", "shutdown")
    pbx.wait(timeout=60)
    sh("ip addr add 10.78.0.2/32 dev wg-b", "pbx")
    pbx = start_fs("pbx")
    with_addr = fs("pbx", "global_getvar local_ip_v4")
    record("L5", "A default route through the tunnel changes local_ip_v4 (control)", with_addr != PBX, f"address on dummy only: {without}; address on tunnel: {with_addr}")

    failed = [r for r in results if not r[2]]
    print(f"\n{len(results) - len(failed)} passed, {len(failed)} failed")
    if failed or "-v" in sys.argv:
        for instance in ("pbx", "prov"):
            print(f"--- {instance}")
            print(sh(f"grep -E 'Hangup|\\[ERR\\]|\\[CRIT\\]' /lab/{instance}/console.log | tail -n 60", check=False))
    return 1 if failed else 0


if __name__ == "__main__":
    if sys.argv[1:2] == ["stun"]:
        stun_server()
    elif sys.argv[1:2] == ["probe"]:
        probe(sys.argv[2])
    else:
        sys.exit(main())
