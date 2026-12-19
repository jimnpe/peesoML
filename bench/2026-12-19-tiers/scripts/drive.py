#!/usr/bin/env python3
"""Drive peeso-cli `run` (tiers) or `chat` (plain mmap) with a question list; time each answer."""
import json, os, subprocess, sys, threading, time

def stat(pid):
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return int(f[7]), int(f[9])  # minflt, majflt (fields 10, 12)

def status(pid):
    d = {}
    for l in open(f"/proc/{pid}/status"):
        k, _, v = l.partition(":")
        if k in ("VmHWM", "VmRSS", "RssAnon", "RssFile"): d[k] = int(v.split()[0]) // 1024
    return d

def main():
    # drive.py <run|chat> <questions> <out.json> <cgroup dir or -> <command...>
    mode, qfile, outjson, cg = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
    cmd = sys.argv[5:]
    qs = [l.rstrip("\n") for l in open(qfile) if l.strip()]
    def pre():
        if cg != "-":
            open(os.path.join(cg, "cgroup.procs"), "w").write(str(os.getpid()))
    t0 = time.monotonic()
    p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, preexec_fn=pre, bufsize=0)
    buf = bytearray(); cond = threading.Condition(); err = []
    peak = {"anon": 0, "file": 0, "rss": 0}
    def rd():
        while True:
            b = p.stdout.read1(65536) if hasattr(p.stdout, "read1") else os.read(p.stdout.fileno(), 65536)
            with cond:
                if not b: buf.extend(b"\0EOF"); cond.notify_all(); return
                buf.extend(b); cond.notify_all()
    def rde():
        for l in p.stderr: err.append(l.decode(errors="replace"))
    def samp():
        while p.poll() is None:
            try:
                s = status(p.pid); peak["anon"] = max(peak["anon"], s.get("RssAnon", 0))
                peak["file"] = max(peak["file"], s.get("RssFile", 0)); peak["rss"] = max(peak["rss"], s.get("VmRSS", 0))
            except Exception: pass
            time.sleep(0.005)
    for f in (rd, rde, samp): threading.Thread(target=f, daemon=True).start()
    pos = [0]
    def wait_for(pred, timeout=900):
        end = time.monotonic() + timeout
        with cond:
            while True:
                s = buf[pos[0]:].decode(errors="replace")
                r = pred(s)
                if r is not None: pos[0] += r; return True
                if "\0EOF" in s: return False
                left = end - time.monotonic()
                if left <= 0: return False
                cond.wait(left)
    def find(tok):
        return lambda s: (s.index(tok) + len(tok)) if tok in s else None
    if mode == "run":
        ok = wait_for(find("peeso> "))
    else:
        while not any("chat ready" in e for e in err) and p.poll() is None: time.sleep(0.002)
    startup = time.monotonic() - t0
    f0 = stat(p.pid)
    times = []; answers = []
    for q in qs:
        ts = time.monotonic()
        p.stdin.write((q + "\n").encode()); p.stdin.flush()
        if mode == "run":
            def got(s):
                if "Feedback [" in s: return s.index("Feedback [")
                if "(no concept" in s and "\n" in s[s.index("(no concept"):]: return s.index("\n", s.index("(no concept")) + 1
                return None
            ok = wait_for(got); dt = time.monotonic() - ts
            with cond: answers.append(buf[pos[0]-400 if pos[0] > 400 else 0:pos[0]].decode(errors="replace").split("peeso> ")[-1].strip())
            with cond: s = buf[pos[0]:].decode(errors="replace")
            if s.startswith("Feedback ["):
                p.stdin.write(b"\n"); p.stdin.flush()
            ok = ok and wait_for(find("peeso> "))
        else:
            tok = "> " + q.strip() + "\n"
            ok = wait_for(find(tok)); dt = time.monotonic() - ts
            def line(s):
                return (s.index("\n") + 1) if "\n" in s else None
            a0 = pos[0]; wait_for(line)
            with cond: answers.append(buf[a0:pos[0]].decode(errors="replace").strip())
        if not ok: print("FAILED at", q, file=sys.stderr); break
        times.append(dt)
        try: fz = stat(p.pid); sz = status(p.pid)
        except Exception: fz = (0, 0); sz = {}
        print(f"PROGRESS {len(times)} {dt:.2f}s minflt {fz[0]-f0[0]} majflt {fz[1]-f0[1]} hwm {sz.get('VmHWM')} anon {peak['anon']} file {peak['file']} :: {q} => {answers[-1][:90]!r}", file=sys.stderr, flush=True)
    f1 = stat(p.pid); st = status(p.pid)
    cgpeak = int(open(os.path.join(cg, "memory.max_usage_in_bytes")).read()) // 2**20 if cg != "-" else None
    cgfail = int(open(os.path.join(cg, "memory.failcnt")).read()) if cg != "-" else None
    p.stdin.write(b"exit\n"); p.stdin.flush(); p.wait(timeout=120)
    json.dump({"startup_s": startup, "times": times, "minflt": f1[0] - f0[0], "majflt": f1[1] - f0[1],
               "minflt_total": f1[0], "majflt_total": f1[1], "hwm_mb": st.get("VmHWM"),
               "peak_anon_mb": peak["anon"], "peak_file_mb": peak["file"], "peak_rss_mb": peak["rss"],
               "n": len(times), "answers": answers, "cg_peak_mb": cgpeak, "cg_failcnt": cgfail, "stderr_tail": err[-3:]}, open(outjson, "w"), indent=1)
main()
