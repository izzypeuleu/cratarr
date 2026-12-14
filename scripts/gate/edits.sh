#!/bin/sh
# The one-line edits a landing is compared by (0.19, decision 0114; the owner, 2026-12-06: timing kept as a series): the
# workspace and its tests built first, then a line added at four heights of the crates (decision 0106's November measure:
# the pure rules at the bottom, the store, records in the middle, the api at the top), each built again with its tests, so
# the cost of a change by its height is a number a landing can be held to. Run in the Dockerfile's edits stage (its own
# target, incremental, no compile cache between: a developer's edit loop). Its lines in /report/times, `<step> <seconds>s
# exit <status>`; /report/status the first failure's, else 0.
cd /app/server || exit 1
mkdir -p /report
: >/report/times
status=0
timed() {
  name=$1
  shift
  start=$(date +%s)
  "$@" >"/report/$name.log" 2>&1
  s=$?
  echo "$name $(($(date +%s) - start))s exit $s" >>/report/times
  if [ "$s" -ne 0 ] && [ "$status" = 0 ]; then status=$s; fi
  return "$s"
}
timed base-build cargo build --workspace --locked
timed base-tests cargo test --workspace --no-run --locked
for f in rules/src/lib.rs crates/store/src/lib.rs crates/records/src/lib.rs crates/api/src/lib.rs; do
  n=${f#crates/}
  n=${n%%/*}
  echo "#[allow(dead_code)] const GATE_EDIT: u8 = 1;" >>"$f"
  timed "edit-$n-build" cargo build --workspace --locked
  timed "edit-$n-tests" cargo test --workspace --no-run --locked
done
echo "$status" >/report/status
