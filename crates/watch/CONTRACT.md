# `watch` Crate Contract

The Watching phase: learns which SMART readings come before a drive failure, from a bounded
slice of the Backblaze Drive Stats dataset, as facts labelled "observed" with their counts
and the dataset's credit. Removable: nothing else needs this crate.

## Inputs
- Backblaze daily CSV files (one row per drive per day; columns found by header name), read
  as a stream (`unzip -p data_Q1_2023.zip '*.csv' | peeso-cli watch slice ...`).
- A list of drive models (the slice) and the readings kept: SMART 5, 187, 188, 197, 198, 199
  raw values. Readings that move together (>= 95% the same range on train drive-days where
  either is non-zero) are merged into one condition listing both.
- For `watch drives`: the user's `smartctl` (smartmontools, an external program).

## Outputs
- `<slice>.rows` (fixed 40-byte records: drive, day, model, failure flag, readings) and
  `<slice>.drives` (index, serial, model): derived data, kept outside the repo, never shipped
  (the dataset itself may not be sold or redistributed as ours).
- `watch.hdc` with `.names`, `.edgecredits`, `.source` (Backblaze Drive Stats, with its terms):
  one `Causes` edge per kept condition ("ST12000NM0008: pending sectors (SMART 197) 1") →
  "drive failure within 30 days", each credited "observed: k of n drive-days, d of m drives".
- `watch.observed.tsv`: the full counts table, including conditions that were not kept.
- `watch.hdc.facts`: the same facts, machine-readable, with the dev-chosen alarm threshold;
  pooled "any model" facts (model `*`) only when leave-one-model-out showed they transfer.
- An evaluation report: day-level precision/recall/F1 and drive-level precision and median
  days of warning on held-out drives, against the "never fails" and reallocated-sectors
  baselines; merged vs separate readings; leave-one-model-out transfer.
- `peeso-cli watch drives`: one line per disk from `smartctl -j -a` (read-only; each command
  is printed): "check this drive" with the matching fact and its Backblaze numbers, "looks
  normal", or "no data for this drive model". It never says a drive will fail.

## Rules
- Whole drives are held out (fixed hash of the serial: 60% train, 20% dev, 20% test).
  Counts come from train drives only; thresholds are chosen on dev drives only; test drives
  are scored once.
- Days in the last 30 days of the slice are left out of labels (their future is unknown).
- Fixed counting rules only. No neural network, no gradient descent, no tuning on test.

## Forbidden Operations
- Never write `base.hdc`, `personal.hdc` or any other image.
- Never store the raw dataset in the repo.
