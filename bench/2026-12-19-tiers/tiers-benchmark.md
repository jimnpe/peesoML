# Tiers benchmark: hot/warm/cold SNN tiers vs plain mmap (2026-12-19)

Branch: main = knowledge-online at ec25a94. Machine: cloud VM, 4 CPUs, 16 GB RAM, kernel 6.18.

## Summary

- **Which paths use the tiers.** Only the old `peeso-cli run` REPL answers through the tiers (`PeesoSession::query`). It runs `stimulate` (a brute-force similarity scan over every cold vector), then warm LIF potentials and `tick_multi` (spikes, Hot ring-buffer promotion, STDP), then `realize_hot`. `peeso-cli chat`, the answering path used in every scored run, answers from plain mmap: a name lookup, then edge reads. In `chat` the kernel holds personal memory only (warm bridges from personal.hdc, plus LTP on remember/forget). No hot tier and no ticks are used for any answer.
- **On the full knowledge set (ConceptNet + Wikidata + LOD), the tiers path is not usable.**
  - The first question took **299 s**. The second did not finish within the remaining ~20 min cap.
  - The memory high-water mark was 1,225 MB (260 MB anon + 1,014 MB file-backed), because it touches the whole 1 GB ConceptNet image.
  - In the **256 MB cgroup it was OOM-killed** before its first answer (anon-rss 261 MB).
  - Plain mmap on the same knowledge (plus the IT pack): **median 0.4 ms, p95 61 ms** on 200 questions, peak 208 MB, with no difference between cold and warm cache or between no limit and 256 MB.
- **On a small set both paths can run (seed base + Wikidata + LOD, about 30k nodes)**, plain mmap is about 500x faster per answer: median 0.07 ms vs 46 ms.
  - The tiers' answers are mostly wrong. They hit 1 of 148 keyword-checked dev questions, against 11 for mmap on the same images and 101 for mmap on full knowledge.
  - Most tier answers are the same LOD hub, "Class (rdf-schema#Class)". Only 14 distinct answers came back in 200 questions.
- **Cold vs warm cache made almost no difference anywhere.** Answering reads few pages per question, and `chat` loads names at startup with read(), which does not count as page faults. Caveat: "cold" means the guest page cache was dropped (`drop_caches`). The host may still cache the disk, so a real cold disk would be slower at startup.
- **Verdict: keep answering on plain mmap.** The tiers are not on the answering path and should not be put there as they are. The cost is in `tick_multi`; gdb samples during the slow question all sat there. It does linear scans per spike:
  - `find_cold_meta` runs a `position()` over all 756k metas for every outgoing edge.
  - The synapse dedup and the STDP pre/post lookups scan the whole warm list.
  - `stimulate` also scans every vector.

  I have not fixed or tuned any of this. That is for you to decide.

## Setup

- **Questions:**
  - "200 dev questions": the dev list has 183 (166 graph, 12 recall, 5 remember), plus the first 17 IT questions from the Phase 3 list.
  - 50-turn scripted chat: IT troubleshooting with follow-ups on the same topic, three remember/recall pairs, a "where did you learn that?", greetings, and a repeat of the first question at the end. The list is in the appendix.
- **Tiers:** `peeso-cli run --base base.hdc (seed, 88 nodes) --lod <images> --personal <fresh> --seed data/common_sense_seed.toml`. Feedback was skipped (Enter).
- **Plain mmap:** `peeso-cli chat --echo ...` with a fresh personal store each run.
  - Set A: `--concepts wikidata.hdc --lod lod_base.hdc --seed`.
  - Set B: `--concepts cn.hdc --wikidata wikidata.hdc --lod lod_base.hdc --seed --pack it-basics.hdc`.
- **Timing:** wall time from writing the question to stdin to the answer line arriving (a Python pipe driver).
  - Page faults are minflt/majflt from /proc/pid/stat during the questions, then in total including startup.
  - Peak memory is VmHWM, plus RssAnon and RssFile sampled every 5 ms.
  - The cgroup peak is memory.max_usage_in_bytes, which includes charged page cache.
- **Conditions:**
  - Cold: `sync; echo 3 > /proc/sys/vm/drop_caches` before the run.
  - Warm: run straight after the cold run.
  - 256 MB: a cgroup v1 memory limit of 268,435,456 bytes, with swap off.

## Results

The fault columns show faults during the questions, then the total including startup. Each figure is minor / major.

| run | median ms | p95 ms | faults during questions | faults in total | VmHWM MB | anon + file MB | cgroup peak MB | startup s |
|---|---|---|---|---|---|---|---|---|
| A tiers, 200 q, no limit, cold | 46.3 | 83.8 | 455 / 12 | 1141 / 20 | 44 | 2 + 42 | - | 0.02 |
| A tiers, 200 q, no limit, warm | 46.6 | 84.1 | 454 / 0 | 1144 / 0 | 44 | 2 + 42 | - | 0.01 |
| A tiers, 200 q, 256 MB, cold | 46.7 | 85.4 | 456 / 12 | 1217 / 20 | 44 | 2 + 42 | 41 | 0.03 |
| A tiers, 200 q, 256 MB, warm | 46.2 | 84.0 | 454 / 0 | 1219 / 0 | 44 | 2 + 42 | 42 | 0.03 |
| A mmap, 200 q, no limit, cold | 0.07 | 0.4 | 10 / 5 | 7283 / 21 | 25 | 19 + 6 | - | 0.06 |
| A mmap, 200 q, no limit, warm | 0.06 | 0.3 | 11 / 0 | 7290 / 0 | 25 | 18 + 6 | - | 0.04 |
| A mmap, 200 q, 256 MB, cold | 0.07 | 0.4 | 10 / 5 | 7353 / 21 | 25 | 18 + 6 | 32 | 0.07 |
| A mmap, 200 q, 256 MB, warm | 0.07 | 0.2 | 11 / 0 | 7362 / 0 | 25 | 19 + 6 | 33 | 0.05 |
| A tiers, chat 50, no limit, cold | 27.7 | 65.9 | 427 / 24 | 1112 / 32 | 43 | 1 + 42 | - | 0.02 |
| A tiers, chat 50, no limit, warm | 27.2 | 65.1 | 423 / 0 | 1116 / 0 | 43 | 1 + 41 | - | 0.01 |
| A tiers, chat 50, 256 MB, cold | 27.0 | 65.1 | 435 / 24 | 1197 / 32 | 43 | 1 + 41 | 41 | 0.04 |
| A tiers, chat 50, 256 MB, warm | 26.8 | 66.0 | 430 / 0 | 1198 / 0 | 44 | 1 + 42 | 41 | 0.03 |
| A mmap, chat 50, no limit, cold | 0.07 | 0.7 | 5 / 6 | 7274 / 22 | 25 | 17 + 6 | - | 0.05 |
| A mmap, chat 50, no limit, warm | 0.07 | 0.4 | 10 / 0 | 7289 / 0 | 25 | 18 + 6 | - | 0.04 |
| A mmap, chat 50, 256 MB, cold | 0.08 | 0.5 | 5 / 6 | 7343 / 22 | 26 | 17 + 6 | 32 | 0.08 |
| A mmap, chat 50, 256 MB, warm | 0.08 | 0.5 | 10 / 0 | 7363 / 0 | 25 | 17 + 6 | 33 | 0.06 |
| B mmap, 200 q, no limit, cold | 0.56 | 62.6 | 444 / 27 | 62884 / 43 | 208 | 155 + 57 | - | 0.54 |
| B mmap, 200 q, no limit, warm | 0.42 | 61.3 | 448 / 0 | 62896 / 0 | 208 | 156 + 57 | - | 0.48 |
| B mmap, 200 q, 256 MB, cold | 0.55 | 61.2 | 445 / 27 | 62959 / 43 | 208 | 155 + 57 | 194 | 0.56 |
| B mmap, 200 q, 256 MB, warm | 0.43 | 61.8 | 448 / 0 | 62973 / 0 | 208 | 155 + 57 | 202 | 0.50 |
| B mmap, chat 50, no limit, cold | 0.32 | 1.5 | 25 / 8 | 62463 / 24 | 186 | 157 + 30 | - | 0.54 |
| B mmap, chat 50, no limit, warm | 0.28 | 0.9 | 31 / 0 | 62481 / 0 | 186 | 157 + 30 | - | 0.46 |
| B mmap, chat 50, 256 MB, cold | 0.31 | 2.0 | 25 / 8 | 62545 / 24 | 186 | 158 + 30 | 191 | 0.61 |
| B mmap, chat 50, 256 MB, warm | 0.22 | 1.0 | 30 / 0 | 62559 / 0 | 186 | 157 + 30 | 198 | 0.63 |
| **B tiers, no limit, cold** | **299,290 (q1)** | q2 not done in ~20 min | 9771 / 898 (q1) | - | 1225 | 260 + 1014 | - | - |
| **B tiers, 256 MB, cold** | **OOM-killed before answer 1** | - | - | - | - | anon 261 at kill | 256 (failcnt 10,197) | - |

Notes:
- **B tiers:** only 3 questions were planned (dog, router, firewall used for), because each takes minutes. That made the full 200 + 50 matrix impossible to run; it would take days. The one answer it gave to "what is a dog?" was "[ConceptNet] squirrel: Something you find in a forest is a squirrel".
- **B mmap p95 of about 61 ms:** this comes from the 11 "what happens if..." questions (2-hop what-if). Everything else is under 2 ms.
- **The 256 MB limit never bit plain mmap:** the cgroup peak was 191–202 MB including page cache, failcnt 0. The ConceptNet name table in the heap (~155 MB anon) is most of it.
- **Answer quality on the 148 keyword-checked dev questions:** A tiers 1, A mmap 11, B mmap 101.

## Follow-up: memory-mapped name table (same day)

After the decisions on this report, the ConceptNet (and every graph's) name table is no longer
loaded at startup. `<image>.names` and a sorted index `<image>.names.idx` (built once, rebuilt
when the names file or the image changes) are memory-mapped and binary-searched. Set B plain
mmap again, same binary flags as above (`--inherit` on, as it was then). Answers are identical
word for word on all 200 questions and all 50 turns.

| run | median ms | p95 ms | faults during questions (minor / major) | faults in total | VmHWM MB | anon + file MB | cgroup peak MB | startup s |
|---|---|---|---|---|---|---|---|---|
| B2 mmap, 200 q, no limit, cold | 1.92 | 50.9 | 933 / 8922 | 6341 / 8969 | 104 | 13 + 90 | - | 0.05 |
| B2 mmap, 200 q, no limit, warm | 1.06 | 47.9 | 1555 / 0 | 6983 / 0 | 104 | 13 + 90 | - | 0.03 |
| B2 mmap, 200 q, 256 MB, cold | 1.60 | 51.6 | 936 / 8922 | 6414 / 8969 | 104 | 13 + 90 | 122 | 0.06 |
| B2 mmap, 200 q, 256 MB, warm | 1.06 | 47.3 | 1556 / 0 | 7056 / 0 | 104 | 13 + 90 | 124 | 0.04 |
| B2 mmap, chat 50, no limit, cold | 1.82 | 62.4 | 422 / 7644 | 5834 / 7691 | 69 | 13 + 55 | - | 0.05 |
| B2 mmap, chat 50, no limit, warm | 0.44 | 1.8 | 1188 / 0 | 6623 / 0 | 70 | 14 + 55 | - | 0.03 |
| B2 mmap, chat 50, 256 MB, cold | 1.99 | 70.1 | 453 / 7644 | 5936 / 7691 | 69 | 14 + 55 | 88 | 0.07 |
| B2 mmap, chat 50, 256 MB, warm | 0.44 | 2.2 | 1187 / 0 | 6694 / 0 | 70 | 14 + 56 | 89 | 0.04 |

- Peak memory 208 → 104 MB (anon 155 → 13 MB); startup 0.50 → 0.04 s; cgroup peak ~200 → ~123 MB.
- The price: name lookups now fault pages in. Warm median 0.42 → 1.06 ms; cold median about
  1.6–1.9 ms with ~8,900 major faults over 200 questions. p95 is unchanged or lower (the
  what-if questions dominate it).
- First open of an image builds its index (ConceptNet: 18 MB, about 4 s, once).

## Re-running

`scripts/run_all.sh` (as root, from the repo root, after `cargo build --release`; set CN, WD,
LOD, PACK, OUT, WORK), then `scripts/summary.py $OUT`. `results/` holds every run's JSON
(per-answer times and answers, faults, peaks) and the two B-tiers logs. `B-*` results are
from the binary before the name-table change, `B2-*` after.

## Appendix

The 50-turn chat script (questions/chat50.txt):

```
hi / what is a router? / what is a router used for? / where is a router found? / what is a modem? /
what is the difference between a router and a modem? / my wifi keeps dropping, what could cause that? /
what is wifi? / what is a microwave? / what is a microwave used for? / why does my wifi drop when the microwave is on? /
remember that my router is in the hallway. / where is my router? / what is a firewall? / what is a firewall used for? /
what is dns? / what is dns used for? / what is dhcp? / what is dhcp used for? / what is an ip address? /
my computer is running slow, what could cause that? / what is ram? / what is ram used for? / what is a hard drive? /
what is an ssd? / what is an ssd used for? / remember that my laptop has a 512 GB ssd. / what does my laptop have? /
what is ext4? / what is ntfs? / what is linux? / what is a kernel? / what is a server? /
remember that my server backup runs on Sunday nights. / when does my backup run? / what is a backup? /
what is a backup used for? / is a server a computer? / what is a computer? / what is a computer used for? /
where did you learn that? / what is a printer? / what is a printer used for? / my printer won't print, what should I try? /
what is a network switch? / what is ethernet? / what is a cable used for? / what is the opposite of fast? / thanks / what is a router?
```
