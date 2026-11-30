#!/usr/bin/env python3
"""Issue #5: the Electron/Vue YARA against the native Rune client, on one daemon binary, one seeded
profile and one machine. Standard library only. Raw results and a summary go to --out.

Each run starts the frontend fresh, waits until the chat is usable, idles, opens the big
conversation, scrolls up through its history for 3 s, and records memory (PSS: shared pages are
split between the processes that map them, so nothing is counted twice), CPU time and frame timing.

  python3 bench/bench.py --runs 5 --out evidence/bench
"""
import argparse, base64, json, os, socket, statistics, struct, subprocess, sys, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
REPO = os.path.dirname(os.path.dirname(CRATE))
DIST = os.path.join(REPO, "dist", "linux-unpacked")
DAEMON = os.path.join(DIST, "resources", "bin", "reticulumd")
ASSETS = os.path.join(DIST, "resources", "public")
ELECTRON = os.path.join(DIST, "yara-reticulum")
NATIVE = os.path.join(CRATE, "target", "release", "yara-rune")
NATIVE_BENCH = os.path.join(CRATE, "target", "bench", "release", "yara-rune")
PROFILE = "/tmp/yb/p"
PORT = 9460
API = f"http://127.0.0.1:{PORT}"
CDP_PORT = 9333
CLK = os.sysconf("SC_CLK_TCK")
SCROLL_STEPS, SCROLL_EVERY, SCROLL_DY = 90, 0.033, 120


# ---------- processes ----------

def children_map():
    kids = {}
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                with open(f"/proc/{p}/stat") as f:
                    ppid = int(f.read().rsplit(")", 1)[1].split()[1])
                kids.setdefault(ppid, []).append(int(p))
            except OSError:
                pass
    return kids


def tree(pid):
    kids, out, todo = children_map(), [], [pid]
    while todo:
        p = todo.pop()
        out.append(p)
        todo += kids.get(p, [])
    return out


def cmd(pid):
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            return f.read().replace(b"\0", b" ").decode(errors="replace")
    except OSError:
        return ""


def mem(pids):
    """(PSS, RSS) in MiB summed over `pids`."""
    pss = rss = 0
    for p in pids:
        try:
            with open(f"/proc/{p}/smaps_rollup") as f:
                for line in f:
                    if line.startswith("Pss:"):
                        pss += int(line.split()[1])
                    elif line.startswith("Rss:"):
                        rss += int(line.split()[1])
        except OSError:
            pass
    return pss / 1024, rss / 1024


def cpu(pids):
    """User+system CPU seconds used so far by `pids`."""
    total = 0
    for p in pids:
        try:
            with open(f"/proc/{p}/stat") as f:
                fields = f.read().rsplit(")", 1)[1].split()
            total += int(fields[11]) + int(fields[12])
        except OSError:
            pass
    return total / CLK


def api_up():
    try:
        urllib.request.urlopen(API + "/api/v1/app/info", timeout=0.3).read()
        return True
    except OSError:
        return False


def wait_api_down():
    for _ in range(100):
        if not api_up():
            return
        time.sleep(0.1)
    sys.exit("the daemon on port %d did not stop" % PORT)


def stop(proc):
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


def daemon_cmd():
    """The daemon exactly as the Electron launcher starts it for this profile."""
    return [DAEMON, "--db", f"{PROFILE}/reticulum.db", "--identity", f"{PROFILE}/identity", "--config", f"{PROFILE}/managed-config.toml",
            "--rpc-unix", f"{PROFILE}/rpc.sock", "--meshchat-bind", f"127.0.0.1:{PORT}", "--meshchat-assets", ASSETS]


# ---------- Chrome DevTools protocol (minimal WebSocket client) ----------

class CDP:
    def __init__(self, url):
        host, path = url[len("ws://"):].split("/", 1)
        h, p = host.split(":")
        self.s = socket.create_connection((h, int(p)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall(f"GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            buf += self.s.recv(4096)
        self.rest = buf.split(b"\r\n\r\n", 1)[1]
        self.n = 0

    def _read(self, n):
        while len(self.rest) < n:
            self.rest += self.s.recv(65536)
        out, self.rest = self.rest[:n], self.rest[n:]
        return out

    def _send(self, text):
        data = text.encode()
        mask = os.urandom(4)
        head = b"\x81"
        if len(data) < 126:
            head += bytes([0x80 | len(data)])
        elif len(data) < 65536:
            head += bytes([0x80 | 126]) + struct.pack(">H", len(data))
        else:
            head += bytes([0x80 | 127]) + struct.pack(">Q", len(data))
        self.s.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def _recv(self):
        msg = b""
        while True:
            b0, b1 = self._read(2)
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack(">H", self._read(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._read(8))[0]
            msg += self._read(n)
            if b0 & 0x80:
                return json.loads(msg)

    def eval(self, expr, timeout=60):
        self.n += 1
        self.s.settimeout(timeout)
        self._send(json.dumps({"id": self.n, "method": "Runtime.evaluate", "params": {"expression": expr, "returnByValue": True, "awaitPromise": True}}))
        while True:
            m = self._recv()
            if m.get("id") == self.n:
                return m.get("result", {}).get("result", {}).get("value")


def cdp_page():
    try:
        pages = json.load(urllib.request.urlopen(f"http://127.0.0.1:{CDP_PORT}/json/list", timeout=0.3))
    except OSError:
        return None
    for p in pages:
        if p.get("type") == "page" and p.get("url", "").startswith(API):
            return p["webSocketDebuggerUrl"]
    return None


SCROLLER = "[...document.querySelectorAll('*')].find(e => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 50 && e.innerText.includes('Bench message 2000'))"
COUNT = "new Set(document.body.innerText.match(/Bench message \\d+/g) || []).size"


# ---------- one run of each frontend ----------

def frontend_pids(root):
    return [p for p in tree(root) if "reticulumd" not in cmd(p)]


def daemon_pids(root):
    return [p for p in tree(root) if "reticulumd" in cmd(p)]


def idle(pids_fn):
    time.sleep(2)
    c0 = cpu(pids_fn())
    time.sleep(10)
    pids = pids_fn()
    pss, rss = mem(pids)
    return {"idle_cpu_pct": round((cpu(pids) - c0) / 10 * 100, 2), "idle_pss_mib": round(pss, 1), "idle_rss_mib": round(rss, 1), "processes": len(pids)}


def lines(proc, limit):
    """`proc`'s output lines, giving up after `limit` seconds (a run must never hang)."""
    import queue, threading
    q = queue.Queue()
    threading.Thread(target=lambda: [q.put(l) for l in proc.stdout] and None or q.put(None), daemon=True).start()
    end = time.monotonic() + limit
    while True:
        try:
            line = q.get(timeout=max(0.0, end - time.monotonic()))
        except queue.Empty:
            raise RuntimeError("timed out waiting for the native client's markers")
        if line is None:
            return
        yield line


def run_electron(sender):
    wait_api_down()
    env = dict(os.environ, RUST_POC_STATE_DIR=PROFILE, RUST_POC_BIND=f"127.0.0.1:{PORT}", YARA_IMPORT_MESHCHAT="0")
    t0 = time.monotonic()
    proc = subprocess.Popen([ELECTRON, "--user-data-dir=/tmp/yb/electron", f"--remote-debugging-port={CDP_PORT}"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    r = {"frontend": "electron"}
    try:
        cdp = None
        while time.monotonic() - t0 < 60:
            if "daemon_ready_s" not in r and api_up():
                r["daemon_ready_s"] = time.monotonic() - t0
            url = cdp_page()
            if url:
                cdp = cdp or CDP(url)
                if cdp.eval("!!document.body && document.body.innerText.includes('Bench Sender') && document.body.innerText.includes('Bench Profile')"):
                    r["usable_s"] = time.monotonic() - t0
                    break
            time.sleep(0.02)
        r["frontend_startup_s"] = r["usable_s"] - r["daemon_ready_s"]
        r.update(idle(lambda: frontend_pids(proc.pid)))
        r["daemon_pss_mib"] = round(mem(daemon_pids(proc.pid))[0], 1)
        # Open the big conversation and wait for its newest page.
        t = time.monotonic()
        cdp.eval("[...document.querySelectorAll('*')].find(e => e.children.length == 0 && e.textContent.trim() == 'Bench Sender').click(); true")
        while not cdp.eval("document.body.innerText.includes('Bench message 2000')"):
            if time.monotonic() - t > 30:
                raise RuntimeError("Electron never showed the conversation")
            time.sleep(0.005)
        r["open_s"] = time.monotonic() - t
        time.sleep(1)
        # 3 s of scrolling up (one 120 px step every 33 ms), with every animation frame's time.
        c0 = cpu(frontend_pids(proc.pid))
        res = cdp.eval(f"""(async () => {{
            const el = {SCROLLER}; const times = []; let on = true;
            const tick = t => {{ times.push(t); if (on) requestAnimationFrame(tick); }}; requestAnimationFrame(tick);
            for (let i = 0; i < {SCROLL_STEPS}; i++) {{ el.scrollTop -= {SCROLL_DY}; await new Promise(r => setTimeout(r, {SCROLL_EVERY * 1000})); }}
            on = false; await new Promise(r => setTimeout(r, 2000));
            return {{ t: times, count: {COUNT} }};
        }})()""")
        r["scroll_cpu_s"] = round(cpu(frontend_pids(proc.pid)) - c0, 3)
        r["frame_times_ms"] = [round(b - a, 3) for a, b in zip(res["t"], res["t"][1:])]
        r["messages_loaded"] = res["count"]
        pss, rss = mem(frontend_pids(proc.pid))
        r["loaded_pss_mib"], r["loaded_rss_mib"] = round(pss, 1), round(rss, 1)
    finally:
        stop(proc)
    return r


def run_native(sender, script):
    r = {"frontend": "native"}
    wait_api_down()
    # 1. Startup and idle, with the plain release build, the daemon started as the launcher starts it.
    t0 = time.monotonic()
    d = subprocess.Popen(daemon_cmd(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    n = None
    try:
        while not api_up():
            time.sleep(0.005)
        r["daemon_ready_s"] = time.monotonic() - t0
        t1 = time.monotonic()
        n = subprocess.Popen([NATIVE, "--daemon", f"127.0.0.1:{PORT}"], env=dict(os.environ, YARA_BENCH="1"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        for line in lines(n, 60):
            if line.startswith("bench usable"):
                break
        r["frontend_startup_s"] = time.monotonic() - t1
        r["usable_s"] = time.monotonic() - t0
        r.update(idle(lambda: [n.pid]))
        r["daemon_pss_mib"] = round(mem([d.pid])[0], 1)
        stop(n)
        # 2. Open and scroll, with the tooling build (Rune's window script and frame trace).
        trace = "/tmp/yb/out/native-trace.jsonl"
        if os.path.exists(trace):
            os.remove(trace)
        n = subprocess.Popen([NATIVE_BENCH, "--daemon", f"127.0.0.1:{PORT}", "--native", "--trace", trace, "--window-script", script],
                             env=dict(os.environ, YARA_BENCH="1"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        opened = first = None
        last = 0
        c0 = None
        for line in lines(n, 60):
            w = line.split()
            if line.startswith("bench open"):
                opened = int(w[2])
            elif line.startswith("bench messages") and opened is not None:
                last = int(w[2])
                if first is None and last > 0:
                    first = int(w[3])
                    c0 = cpu([n.pid])
            elif line.startswith("rune-script-done"):
                break
        r["open_s"] = (first - opened) / 1000
        r["scroll_cpu_s"] = round(cpu([n.pid]) - c0, 3)
        r["messages_loaded"] = last
        pss, rss = mem([n.pid])
        r["loaded_pss_mib"], r["loaded_rss_mib"] = round(pss, 1), round(rss, 1)
        stop(n)
        n = None
        frames = [json.loads(l) for l in open(trace) if '"quality"' in l]
        # Rune draws only when something changes: a gap over 100 ms is idle time, not a late frame.
        ts = [f["t"] for f in frames]
        gaps = [b - a for a, b in zip(ts, ts[1:])]
        r["frame_times_ms"] = [round(g, 3) for g in gaps if g <= 100]
        r["idle_gaps"] = sum(g > 100 for g in gaps)
        r["frame_cpu_ms"] = [round(f["quality"]["cpu_ms"], 3) for f in frames]
    finally:
        stop(n)
        stop(d)
    return r


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(round(p / 100 * (len(xs) - 1))))] if xs else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--out", default=os.path.join(CRATE, "evidence", "bench"))
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    os.makedirs("/tmp/yb/out", exist_ok=True)
    sender = open("/tmp/yb/hashes").read().split()[1]
    script = "/tmp/yb/out/native-scroll.json"
    ev = [{"t": 0.5, "type": "click", "key": f"c-{sender}", "wait_s": 30}, {"type": "mark", "name": "opened", "t": 3.0}]
    for i in range(SCROLL_STEPS):
        ev.append({"t": round(3.5 + i * SCROLL_EVERY, 3), "type": "wheel", "key": "messages", "dy": SCROLL_DY})
    ev.append({"type": "mark", "name": "end", "t": round(3.5 + SCROLL_STEPS * SCROLL_EVERY + 2, 3)})
    json.dump(ev, open(script, "w"))
    runs = []
    for i in range(a.runs):
        for f in (run_electron, run_native) if i % 2 == 0 else (run_native, run_electron):
            r = f(sender) if f is run_electron else f(sender, script)
            r["run"] = i + 1
            print(json.dumps({k: v for k, v in r.items() if not isinstance(v, list)}), flush=True)
            runs.append(r)
            time.sleep(2)
    json.dump(runs, open(os.path.join(a.out, "raw.json"), "w"), indent=1)
    summary = {}
    for fe in ("electron", "native"):
        rs = [r for r in runs if r["frontend"] == fe]
        s = {}
        for k in ("usable_s", "daemon_ready_s", "frontend_startup_s", "idle_pss_mib", "idle_rss_mib", "idle_cpu_pct", "daemon_pss_mib", "open_s", "scroll_cpu_s", "loaded_pss_mib", "loaded_rss_mib", "messages_loaded", "processes"):
            v = [r[k] for r in rs if r.get(k) is not None]
            if v:
                s[k] = {"median": round(statistics.median(v), 4), "min": round(min(v), 4), "max": round(max(v), 4)}
        ft = [x for r in rs for x in r.get("frame_times_ms", [])]
        s["frame_interval_ms"] = {"p50": pct(ft, 50), "p95": pct(ft, 95), "p99": pct(ft, 99), "max": max(ft) if ft else None, "frames": len(ft), "over_25ms": sum(x > 25 for x in ft), "over_50ms": sum(x > 50 for x in ft)}
        fc = [x for r in rs for x in r.get("frame_cpu_ms", [])]
        if fc:
            s["frame_cpu_ms"] = {"p50": pct(fc, 50), "p95": pct(fc, 95), "p99": pct(fc, 99), "max": max(fc), "frames": len(fc), "over_16_7ms": sum(x > 16.7 for x in fc)}
        summary[fe] = s
    json.dump(summary, open(os.path.join(a.out, "summary.json"), "w"), indent=1)
    print(json.dumps(summary, indent=1))


if __name__ == "__main__":
    main()
