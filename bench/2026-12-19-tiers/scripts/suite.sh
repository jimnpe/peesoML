#!/usr/bin/env bash
# suite.sh <label> <run|chat> <questions> -- <command...>
# Runs the command four times (no limit / 256 MB cgroup x cold / warm page cache) through
# drive.py and writes $OUT/<label>-<limit>-<cache>.json. PERS in the command is replaced by
# a fresh personal store under $WORK. Needs root (drop_caches, cgroup v1 memory controller).
set -u
label=$1 mode=$2 q=$3; shift 4
here=$(cd "$(dirname "$0")" && pwd)
: "${OUT:?set OUT}" "${WORK:?set WORK}"
CG=/sys/fs/cgroup/memory$(awk -F: '$2=="memory"{print $3}' /proc/self/cgroup)/bench256
mkdir -p "$CG" "$OUT" "$WORK" && echo 268435456 > "$CG/memory.limit_in_bytes"
for lim in nolimit 256; do
  cg=-; [ $lim = 256 ] && cg=$CG
  for cache in cold warm; do
    [ $cache = cold ] && { sync; echo 3 > /proc/sys/vm/drop_caches; }
    [ "$cg" != - ] && { echo 0 > "$CG/memory.max_usage_in_bytes"; echo 0 > "$CG/memory.failcnt"; }
    rm -f "$WORK/pers_$label".hdc*
    cmd=("$@"); cmd=("${cmd[@]//PERS/$WORK/pers_$label.hdc}")
    timeout "${CAP:-3000}" python3 -I "$here/drive.py" "$mode" "$q" "$OUT/$label-$lim-$cache.json" "$cg" "${cmd[@]}" 2> "$OUT/$label-$lim-$cache.log"
    echo "$label $lim $cache done"
  done
done
