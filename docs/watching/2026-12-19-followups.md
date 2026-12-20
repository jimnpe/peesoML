# Watching follow-ups: merged readings, per-drive scores, transfer, real drives (2026-12-19)

Branch `watching`. Same slice and split as the first held-out run (Backblaze Drive Stats
2023, 4 models, 66,092 drives). Test drives were scored again with the new rules. Nothing was
tuned on them.

## Summary

1. **Correlated readings.** On all three Seagate models, SMART 197 and 198 merge into one fact ("current pending sectors and offline uncorrectable sectors"). On HGST nothing merges.
   - Facts went from 54 to 45. Scores are unchanged (test F1 0.148), because the merged readings carried the same information.
   - The rule: readings merge when at least 95% of the train drive-days where either one is non-zero have both in the same range. Counting all-zero days would make every pair agree.
2. **Per drive (test).** Drive precision is the share of flagged drives that later failed. Warning is the median number of days from first flag to failure.

   | rule | drive precision | median days of warning |
   |---|---|---|
   | learned facts | 62.2% (140 of 225 flagged drives) | 13 |
   | reallocated sectors ≥ 1024 | 55.4% | 14 |
   | reallocated sectors > 0 | 21.5% | 80 |

   The 80 days for "> 0" is long because many drives with a few reallocated sectors fail much later, or never.
3. **Transfer (leave one model out).** Facts pooled over three models beat the dev-chosen reallocated threshold on all 4 held-out models. Under the rule fixed before the run (at least 3 of 4), unknown models are checked against the pooled "any model" facts, and the message says the facts come from other models.
   - On ST4000DM000 the pooled facts did better than its own facts (F1 0.186 vs 0.122).
   - On ST8000NM0055 they did the same as its own facts (0.145).
   - On ST12000NM0008 they did a little worse (0.146 vs 0.171).
   - HGST is weak either way: the pooled facts caught 2 of 24 failed drives, F1 0.066. Its own facts flag nothing at the shared 9.4% threshold, because its rates are lower. I noted this and did not tune it.
4. **`peeso-cli watch drives`.**
   - It runs `smartctl --scan -j`, then `smartctl -j -a -d <type> <device>` for each disk, and prints each command first. smartctl only reads SMART data.
   - With the real facts and a stand-in disk, the alarm reads: "sda (ST4000DM000-1F2168): check this drive. current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+. In Backblaze Drive Stats 2023 Q1-Q4, 55% of drive-days like this came within 30 days of a failure (907 of 1643 drive-days, 124 drives)."
   - With no alarm it says the drive "looks normal". An NVMe drive gets "no data for this kind of drive". An unknown model without pooled facts gets "no data for this drive model". It never says a drive will fail.
   - The golden test uses a stand-in smartctl. This VM has no SMART disks: real smartctl 7.4 found none, and the command says so.
   - smartmontools is in THIRD_PARTY_NOTICES.md as an external tool (GPL-2.0-or-later, run as a separate program, not linked).
- **Memory and time.** The full run takes 44 s with a 21 MB peak.

### Data

- Slice: Backblaze Drive Stats 2023 Q1-Q4 (4 models, train drives). Models: ST4000DM000, ST8000NM0055, ST12000NM0008, HGST HUH721212ALE604.
- Drives: 66092 (1802 failed in the slice). Split by a fixed hash of the serial: train 39627 (1105 failed), dev 13146 (383 failed), test 13319 (314 failed).
- A drive-day is positive when the drive failed within the next 30 days; the last 30 days of the slice are left out. Test: 4331435 drive-days, 8634 positive.

### Correlated readings

Two readings are merged when, on train drive-days where either is non-zero, at least 95% have both in the same range (and there are at least 100 such days).

- ST4000DM000: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198)
- ST8000NM0055: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198)
- ST12000NM0008: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198)
- HGST HUH721212ALE604: none merged

Facts kept (>= 10 drives, >= 100 drive-days, >= 2x the base rate): **45 merged** (was 54 with every reading separate).

### Held-out results (test drives)

Thresholds chosen on dev drives by F1. Drive precision = drives flagged that failed in the slice (after the first flag) ÷ all drives flagged; days of warning = failure day − first flag, for those drives.

| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |
|---|---|---|---|---|---|---|---|---|---|---|
| never fails | n/a | 0.0% | 0.000 | 0 | 0 | 8634 | 0 of 314 | 0 | n/a | n/a |
| reallocated sectors (SMART 5) >= 1 | 2.0% | 51.9% | 0.039 | 4481 | 214186 | 4153 | 201 of 314 | 937 | 21.5% | 80 |
| reallocated sectors (SMART 5) >= 1024 (chosen on dev) | 6.9% | 17.8% | 0.099 | 1541 | 20930 | 7093 | 98 of 314 | 177 | 55.4% | 14 |
| learned facts, merged, rate >= 9.4% | 10.9% | 23.2% | 0.148 | 1999 | 16294 | 6635 | 138 of 314 | 225 | 62.2% | 13 |
| learned facts, not merged, rate >= 9.4% | 10.9% | 23.2% | 0.148 | 1999 | 16294 | 6635 | 138 of 314 | 225 | 62.2% | 13 |

### Leave one model out

Facts pooled over the other 3 models ("any model"), thresholds chosen on those models' dev drives, tested on the held-out model's test drives. It transfers when the pooled facts beat the dev-chosen reallocated-sectors threshold (F1). Rule fixed before the run: pooled facts serve unknown models only if they transfer on at least 3 of 4 models; otherwise an unknown model gets "no data for this drive model".

**Result: transfers on 4 of 4 models, so unknown models are checked against pooled "any model" facts.**

##### Held out: ST4000DM000 (17 pooled facts from the other models; transfers: yes)

| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |
|---|---|---|---|---|---|---|---|---|---|---|
| never fails | n/a | 0.0% | 0.000 | 0 | 0 | 2606 | 0 of 96 | 0 | n/a | n/a |
| reallocated sectors (SMART 5) >= 1 | 4.6% | 31.2% | 0.081 | 813 | 16681 | 1793 | 47 of 96 | 104 | 45.2% | 20 |
| reallocated sectors (SMART 5) >= 2048 (chosen on the other models' dev drives) | 7.2% | 3.3% | 0.045 | 85 | 1099 | 2521 | 10 of 96 | 14 | 71.4% | 9 |
| pooled facts from the other models, rate >= 19.6% | 62.5% | 10.9% | 0.186 | 285 | 171 | 2321 | 39 of 96 | 44 | 88.6% | 5 |
| this model's own facts (trained on its train drives), rate >= 9.4% | 9.3% | 17.5% | 0.122 | 456 | 4427 | 2150 | 46 of 96 | 67 | 68.7% | 6 |

##### Held out: ST8000NM0055 (19 pooled facts from the other models; transfers: yes)

| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |
|---|---|---|---|---|---|---|---|---|---|---|
| never fails | n/a | 0.0% | 0.000 | 0 | 0 | 2709 | 0 of 96 | 0 | n/a | n/a |
| reallocated sectors (SMART 5) >= 1 | 1.4% | 78.8% | 0.027 | 2136 | 150568 | 573 | 78 of 96 | 576 | 13.5% | 132 |
| reallocated sectors (SMART 5) >= 32 (chosen on the other models' dev drives) | 2.8% | 66.3% | 0.054 | 1795 | 61443 | 914 | 68 of 96 | 275 | 24.7% | 110 |
| pooled facts from the other models, rate >= 23.1% | 14.9% | 14.2% | 0.145 | 384 | 2197 | 2325 | 28 of 96 | 36 | 77.8% | 14 |
| this model's own facts (trained on its train drives), rate >= 9.4% | 14.9% | 14.2% | 0.145 | 384 | 2197 | 2325 | 28 of 96 | 36 | 77.8% | 14 |

##### Held out: ST12000NM0008 (18 pooled facts from the other models; transfers: yes)

| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |
|---|---|---|---|---|---|---|---|---|---|---|
| never fails | n/a | 0.0% | 0.000 | 0 | 0 | 2689 | 0 of 98 | 0 | n/a | n/a |
| reallocated sectors (SMART 5) >= 1 | 3.3% | 52.1% | 0.062 | 1401 | 40885 | 1288 | 69 of 98 | 219 | 31.5% | 71 |
| reallocated sectors (SMART 5) >= 2048 (chosen on the other models' dev drives) | 5.4% | 10.4% | 0.071 | 281 | 4923 | 2408 | 27 of 98 | 50 | 54.0% | 4 |
| pooled facts from the other models, rate >= 20.2% | 18.2% | 12.2% | 0.146 | 328 | 1479 | 2361 | 33 of 98 | 44 | 75.0% | 5 |
| this model's own facts (trained on its train drives), rate >= 9.4% | 10.7% | 43.1% | 0.171 | 1159 | 9670 | 1530 | 64 of 98 | 122 | 54.1% | 23 |

##### Held out: HGST HUH721212ALE604 (13 pooled facts from the other models; transfers: yes)

| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |
|---|---|---|---|---|---|---|---|---|---|---|
| never fails | n/a | 0.0% | 0.000 | 0 | 0 | 630 | 0 of 24 | 0 | n/a | n/a |
| reallocated sectors (SMART 5) >= 1 | 2.1% | 20.8% | 0.038 | 131 | 6052 | 499 | 7 of 24 | 38 | 18.4% | 52 |
| reallocated sectors (SMART 5) >= 1024 (chosen on the other models' dev drives) | 0.0% | 0.0% | 0.000 | 0 | 241 | 630 | 0 of 24 | 1 | 0.0% | n/a |
| pooled facts from the other models, rate >= 20.8% | 7.5% | 5.9% | 0.066 | 37 | 454 | 593 | 2 of 24 | 6 | 33.3% | 33 |
| this model's own facts (trained on its train drives), rate >= 9.4% | n/a | 0.0% | 0.000 | 0 | 0 | 630 | 0 of 24 | 0 | n/a | n/a |


### Learned facts (merged, model-specific)

63 facts written to the image (model-specific plus pooled "any model").

| fact (observed) | drive-days | within 30 d of failure | rate | drives | failed drives | lift |
|---|---|---|---|---|---|---|
| st4000dm000: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+ | 1643 | 907 | 55.2% | 124 | 106 | 200.5x |
| st12000nm0008: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+ | 1581 | 680 | 43.0% | 82 | 71 | 173.0x |
| st4000dm000: reported uncorrectable errors (smart 187) 100+ | 1461 | 425 | 29.1% | 47 | 40 | 105.7x |
| st12000nm0008: reported uncorrectable errors (smart 187) 100+ | 5315 | 1142 | 21.5% | 104 | 87 | 86.4x |
| st8000nm0055: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+ | 946 | 182 | 19.2% | 19 | 12 | 59.8x |
| st12000nm0008: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 10-99 | 4703 | 858 | 18.2% | 131 | 83 | 73.4x |
| st8000nm0055: reported uncorrectable errors (smart 187) 100+ | 5602 | 1002 | 17.9% | 91 | 73 | 55.6x |
| st12000nm0008: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 2-9 | 4909 | 656 | 13.4% | 154 | 71 | 53.7x |
| st12000nm0008: reported uncorrectable errors (smart 187) 10-99 | 29245 | 3080 | 10.5% | 337 | 218 | 42.4x |
| st4000dm000: reallocated sectors (smart 5) 100+ | 13073 | 1235 | 9.4% | 136 | 92 | 34.3x |
| st4000dm000: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 10-99 | 35438 | 2999 | 8.5% | 316 | 175 | 30.7x |
| hgst huh721212ale604: current pending sectors (smart 197) 100+ | 3050 | 238 | 7.8% | 27 | 13 | 105.1x |
| st4000dm000: reported uncorrectable errors (smart 187) 10-99 | 65558 | 4219 | 6.4% | 414 | 221 | 23.4x |
| st4000dm000: reallocated sectors (smart 5) 10-99 | 14096 | 873 | 6.2% | 135 | 72 | 22.5x |
| st12000nm0008: reallocated sectors (smart 5) 100+ | 60776 | 3611 | 5.9% | 389 | 192 | 23.9x |
| st8000nm0055: reallocated sectors (smart 5) 100+ | 73856 | 4146 | 5.6% | 424 | 185 | 17.4x |
| st12000nm0008: reported uncorrectable errors (smart 187) 2-9 | 30218 | 1344 | 4.4% | 345 | 134 | 17.9x |
| st12000nm0008: reported uncorrectable errors (smart 187) 1 | 13309 | 574 | 4.3% | 218 | 74 | 17.3x |
| st8000nm0055: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 10-99 | 18219 | 766 | 4.2% | 185 | 46 | 13.1x |
| st8000nm0055: reported uncorrectable errors (smart 187) 10-99 | 54691 | 2228 | 4.1% | 350 | 151 | 12.7x |
| hgst huh721212ale604: current pending sectors (smart 197) 1 | 3471 | 123 | 3.5% | 56 | 6 | 47.7x |
| hgst huh721212ale604: reallocated sectors (smart 5) 10-99 | 6268 | 179 | 2.9% | 50 | 9 | 38.5x |
| hgst huh721212ale604: offline uncorrectable sectors (smart 198) 10-99 | 2212 | 61 | 2.8% | 14 | 3 | 37.1x |
| st8000nm0055: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 2-9 | 37378 | 1012 | 2.7% | 448 | 69 | 8.4x |
| st12000nm0008: reallocated sectors (smart 5) 10-99 | 51102 | 1265 | 2.5% | 380 | 103 | 10.0x |
| hgst huh721212ale604: offline uncorrectable sectors (smart 198) 2-9 | 3800 | 92 | 2.4% | 26 | 5 | 32.6x |
| hgst huh721212ale604: current pending sectors (smart 197) 10-99 | 10618 | 241 | 2.3% | 97 | 14 | 30.6x |
| hgst huh721212ale604: reallocated sectors (smart 5) 2-9 | 5098 | 111 | 2.2% | 57 | 7 | 29.3x |
| st4000dm000: reallocated sectors (smart 5) 2-9 | 26321 | 566 | 2.2% | 153 | 48 | 7.8x |
| hgst huh721212ale604: current pending sectors (smart 197) 2-9 | 12404 | 212 | 1.7% | 155 | 21 | 23.0x |
| st4000dm000: command timeouts (smart 188) 10-99 | 2569 | 39 | 1.5% | 11 | 3 | 5.5x |
| st8000nm0055: reported uncorrectable errors (smart 187) 1 | 9032 | 131 | 1.5% | 76 | 12 | 4.5x |
| st4000dm000: current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 2-9 | 56440 | 771 | 1.4% | 374 | 79 | 5.0x |
| st12000nm0008: reallocated sectors (smart 5) 2-9 | 36001 | 479 | 1.3% | 274 | 44 | 5.4x |
| st12000nm0008: command timeouts (smart 188) 100+ | 248148 | 3297 | 1.3% | 952 | 174 | 5.3x |
| st8000nm0055: reallocated sectors (smart 5) 10-99 | 169236 | 2094 | 1.2% | 817 | 104 | 3.8x |
| st8000nm0055: reported uncorrectable errors (smart 187) 2-9 | 155774 | 1863 | 1.2% | 708 | 104 | 3.7x |
| st8000nm0055: interface CRC errors (smart 199) 10-99 | 5923 | 59 | 1.0% | 20 | 3 | 3.1x |
| st4000dm000: command timeouts (smart 188) 2-9 | 12775 | 127 | 1.0% | 54 | 15 | 3.6x |
| st4000dm000: reported uncorrectable errors (smart 187) 2-9 | 168708 | 1600 | 0.9% | 714 | 102 | 3.4x |
| hgst huh721212ale604: reallocated sectors (smart 5) 1 | 4696 | 42 | 0.9% | 44 | 4 | 12.0x |
| st4000dm000: command timeouts (smart 188) 1 | 32433 | 282 | 0.9% | 129 | 22 | 3.2x |
| hgst huh721212ale604: interface CRC errors (smart 199) 1 | 4516 | 30 | 0.7% | 22 | 1 | 8.9x |
| hgst huh721212ale604: interface CRC errors (smart 199) 10-99 | 10455 | 60 | 0.6% | 51 | 2 | 7.7x |
| st12000nm0008: interface CRC errors (smart 199) 1 | 5321 | 30 | 0.6% | 46 | 1 | 2.3x |
