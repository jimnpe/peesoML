#!/usr/bin/env python3
"""Prints one table row per result JSON: median and p95 answer ms, faults, peak memory."""
import glob, json, os, statistics, sys

out = sys.argv[1]
print("run | median ms | p95 ms | faults during questions (minor / major) | faults in total | VmHWM MB | anon + file MB | cgroup peak MB | startup s")
for f in sorted(glob.glob(os.path.join(out, "*.json"))):
    d = json.load(open(f)); t = sorted(d["times"])
    if not t:
        print(f"{os.path.basename(f)[:-5]} | no answers"); continue
    p95 = t[max(0, round(0.95 * len(t)) - 1)]
    print(f"{os.path.basename(f)[:-5]} | {1000 * statistics.median(t):.2f} | {1000 * p95:.1f} | {d['minflt']} / {d['majflt']} | "
          f"{d['minflt_total']} / {d['majflt_total']} | {d['hwm_mb']} | {d['peak_anon_mb']} + {d['peak_file_mb']} | {d['cg_peak_mb'] or '-'} | {d['startup_s']:.2f}")
