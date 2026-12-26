"""Offline system tests. Pass absolute paths to real Xray and V2RayOrbit binaries."""
import argparse
import contextlib
import http.server
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess as sp
import tempfile
import threading
import time

HOST = "127.0.0.1"
NAMES = ["a.example.test", "b.example.test", "c.example.test"]


def certificates(root):
    def openssl(*args):
        sp.run([os.environ.get("OPENSSL", "openssl"), *args], cwd=root,
               check=True, stdout=sp.DEVNULL, stderr=sp.PIPE)
    (root / "openssl.conf").write_text("[req]\ndistinguished_name=dn\n[dn]\n")
    (root / "extensions").write_text(
        "subjectAltName=" + ",".join("DNS:" + n for n in NAMES) +
        "\nbasicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\n")
    for name in ("local", "leaf"):
        base = ["req", "-config", "openssl.conf", "-new", "-nodes", "-subj", "/CN=" + name,
                "-newkey", "rsa:2048", "-keyout", name + ".key"]
        if name == "local":
            openssl(*base, "-x509", "-days", "1", "-out", "ca.pem",
                    "-addext", "basicConstraints=critical,CA:TRUE")
        else:
            openssl(*base, "-out", "leaf.csr")
    openssl("x509", "-req", "-in", "leaf.csr", "-CA", "ca.pem", "-CAkey", "local.key",
            "-CAcreateserial", "-out", "leaf.pem", "-days", "1", "-extfile", "extensions")


class Responder(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        host = self.headers["Host"]
        self.server.hits.append(host)
        code = self.server.codes.get(host, self.server.default)
        if code == "slow":
            time.sleep(2)
            return
        self.send_response(code)
        if code == 302:
            self.send_header("Location", "https://" + NAMES[2] + "/")
        self.end_headers()

    def log_message(self, *_):
        pass


@contextlib.contextmanager
def responder(root):
    with http.server.ThreadingHTTPServer((HOST, 0), Responder) as server:
        server.hits, server.codes, server.default = [], {}, 204
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(root / "leaf.pem", root / "leaf.key")
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def ports():
    with contextlib.ExitStack() as stack:
        sockets = [stack.enter_context(socket.socket()) for _ in range(4)]
        for sock in sockets:
            sock.bind((HOST, 0))
        return [s.getsockname()[1] for s in sockets]


def lab(root, xray, binary, a, b):
    api, first, second, current = ports()
    cfg = {
        "api_port": api, "active_inbound": "current", "balancer": "lab",
        "active": {"socks_port": first, "inbound": "probe-a", "outbound": "node-a"},
        "spare": {"socks_port": second, "inbound": "probe-b", "outbound": "node-b"},
        "ca_file": str(root / "ca.pem"), "timeout_ms": 1000,
        "targets": ["https://" + name + "/ready" for name in NAMES]
    }
    core = {
        "log": {"loglevel": "warning"},
        "api": {"tag": "api", "listen": f"{HOST}:{api}",
                "services": ["RoutingService", "ObservatoryService"]},
        # This native probe intentionally fails certificate verification. Its
        # result must never overrule a successful pinned, validated probe.
        "observatory": {"subjectSelector": ["node-a"],
                        "probeURL": f"https://{HOST}:{a.server_port}/",
                        "probeInterval": "60s"},
        "inbounds": [{"listen": HOST, "port": port, "protocol": "socks", "tag": name,
                      "settings": {"auth": "noauth", "udp": False}}
                     for port, name in [(first, "probe-a"), (second, "probe-b"), (current, "current")]],
        "outbounds": [{"tag": "node-" + tag, "protocol": "freedom",
                       "settings": {"redirect": f"{HOST}:{server.server_port}"}}
                      for tag, server in (("a", a), ("b", b))],
        "routing": {"balancers": [{"tag": "lab", "selector": ["node-"]}], "rules": [
            {"type": "field", "inboundTag": ["probe-a", "current"], "outboundTag": "node-a"},
            {"type": "field", "inboundTag": ["probe-b"], "outboundTag": "node-b"}]}
    }
    path = root / "core.json"
    path.write_text(json.dumps(core))
    conf = root / "monitor.json"
    state = root / "state.json"
    proc = sp.Popen([xray, "run", "-config", str(path)], cwd=root, stdout=sp.DEVNULL)
    passed = []

    def case(name, reason, **changes):
        conf.write_text(json.dumps({**cfg, **changes}))
        sp.run([binary, "once", str(conf), str(state)], check=True, timeout=16)
        raw = state.read_text()
        result = json.loads(raw)
        assert result["reason"] == reason, (name, result)
        assert result["proposal"] == ("node-b" if reason == "confirmed" else None)
        assert ".example.test" not in raw and "ca.pem" not in raw
        passed.append(name)
        return result

    try:
        for _ in range(100):
            if proc.poll() is not None:
                raise RuntimeError("Xray exited")
            try:
                with socket.create_connection((HOST, api), .2):
                    break
            except OSError:
                time.sleep(.05)
        else:
            raise TimeoutError("Xray startup")
        result = case("separate paths", "healthy")
        assert result["spare"]["result"] == "verified" and a.hits == b.hits == [NAMES[0]]
        a.default = 503
        result = case("verified spare", "confirmed")
        assert len(result["rounds"]) == 2 and result["requests_used"] == 10
        assert result["hints"][0]["alive"] is False, result
        passed.append("native observatory")
        assert a.hits == b.hits and len(a.hits) == 6
        case("no route API", "route_unknown", api_port=None)
        case("no active binding", "route_unknown", active_inbound=None)
        case("unknown group", "route_unknown", balancer="missing")
        case("wrong route", "route_mismatch", active={**cfg["active"], "outbound": "other"})
        case("manual lock", "manual_lock", manual_lock=True)
        case("insufficient pair budget", "budget_exhausted", request_limit=3)
        case("no budget", "budget_exhausted", request_limit=0)
        case("untrusted CA", "shared_failure", ca_file=None)
        b.default = 503
        case("shared failure", "shared_failure")
        b.default, a.default = 204, 204
        a.codes = {NAMES[0]: 200}
        case("login page", "inconclusive")
        a.codes = {NAMES[0]: 302}
        case("redirect", "inconclusive")
        a.codes = {NAMES[0]: 503, NAMES[2]: 503}
        case("third destination breaks tie", "confirmed")
        a.codes = {NAMES[0]: "slow"}
        result = case("deadline", "manual_lock", manual_lock=True, timeout_ms=400)
        assert result["active"]["result"] == "timeout", result
        conf.write_text(json.dumps({**cfg, "manual_lock": True}))
        hits = len(a.hits)
        with sp.Popen([binary, "once", str(conf), str(state)], stderr=sp.PIPE) as once:
            for _ in range(100):
                if len(a.hits) > hits:
                    break
                time.sleep(.01)
            assert len(a.hits) > hits
            conf.write_text(json.dumps(cfg))
            assert once.wait(timeout=5) == 1
            invalidated = json.loads(state.read_text())
            assert invalidated["reason"] == "stale" and invalidated["proposal"] is None
            passed.append("configuration changed")
        wan = root / "wan"
        case("missing WAN state", "wan_down", wan_file=str(wan))
        wan.write_text("up 1")
        conf.write_text(json.dumps({**cfg, "wan_file": str(wan)}))
        hits = len(a.hits)
        watcher = sp.Popen([binary, "watch", str(conf)], stdout=sp.PIPE, text=True)
        try:
            for _ in range(100):
                if len(a.hits) > hits:
                    break
                time.sleep(.01)
            assert len(a.hits) > hits
            wan.write_text("up 2")
            a.codes = {}
            rows = []
            def read_two():
                for _ in range(2):
                    rows.append(json.loads(watcher.stdout.readline()))
            reader = threading.Thread(target=read_two, daemon=True)
            reader.start()
            reader.join(7)
            assert [r["reason"] for r in rows] == ["network_changed", "healthy"], rows
            passed.append("cancel stale checks and recover")
        finally:
            watcher.terminate()
            watcher.wait(timeout=5)
        assert json.loads(path.read_text()) == core and proc.poll() is None
        print(len(passed), "loopback scenarios passed with", xray)
    finally:
        proc.terminate()
        proc.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("xray", type=Path)
    parser.add_argument("monitor", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        certificates(root)
        with responder(root) as a, responder(root) as b:
            lab(root, args.xray.resolve(), args.monitor.resolve(), a, b)
