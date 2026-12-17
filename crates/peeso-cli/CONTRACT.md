# `peeso-cli` Crate Contract

## Inputs
- CLI subcommands and flags (`compile-base`, `run --base ... --personal ... --trace`).
- Seed knowledge file path (`data/common_sense_seed.toml`).
- User terminal queries and interactive feedback signals (`1` = 👍, `0` = 👎, `Enter` = skip).

## Outputs
- Compiled immutable 4 KB-aligned `base.hdc` binary images (`ReadOnlyBase`, resting salience `0.10`, `plasticity_flags = 0`).
- Persistent plastic personal overlay `personal.hdc` updated via dopamine LTP / penalty LTD feedback.
- Interactive REPL responses and optional `--trace` Hot/Warm/Cold promotion diagnostics.

## Forbidden Operations
- **NO HDC bitwise math** (`bind`, `bundle`, `similarity`, `matching_bits`, bit shifts, or XOR/XNOR operations).
- **NO raw pointer logic** (`*const`, `*mut`, `unsafe` dereferences, or direct `mmap`/`mlock` syscalls).
- Must NEVER bypass `codec-lang`, `storage-mmap`, or `snn-kernel` public contracts or mutate `base.hdc` at runtime.
