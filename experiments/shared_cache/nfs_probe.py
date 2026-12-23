"""Test publishing and locking by several machines on one network directory.

Usage: nfs_probe.py MODE DIR START_EPOCH_S   (same DIR and START on every machine; prints one JSON line)
Modes, each run by N_WORKERS processes per machine:
  rename     publish shared blobs with write-to-temporary-then-rename, reading peers' blobs meanwhile
  link       the same but never replacing: hard-link the temporary file to its final name
  inplace    the same but writing the final file directly: a control that should show partial reads
  lock1      add 1 to a shared counter under one `flock`
  lock16     the same, spread over 16 locks and counters
  nolock     the same without a lock: a control that should lose updates
  holder     take the lock, print, and wait to be killed;  waiter: time how long the lock takes to get
Writes at most N_KEYS * BLOB_BYTES per worker.
"""

import errno
import fcntl
import hashlib
import json
import os
import random
import socket
import sys
import time
from multiprocessing import Pool
from pathlib import Path

N_WORKERS, N_KEYS, BLOB_BYTES, N_ADDS = 4, 100, 128 * 1024, 60


def blob(key: int) -> bytes:
    """Content is determined by the key, as for a compiler cache; ends with its own checksum."""
    body = random.Random(key).randbytes(BLOB_BYTES - 32)
    return body + hashlib.sha256(body).digest()


def publish(args: tuple[str, str, float, int]) -> dict[str, int]:
    mode, root, start_s, worker = args
    counts = dict.fromkeys(["read_ok", "read_partial", "absent", "written", "lost_race", "stale", "os_error"], 0)
    keys = list(range(N_KEYS))
    blobs = [blob(k) for k in keys]
    time.sleep(max(0, start_s - time.time()))
    for key in keys:
        path = Path(root) / f"{key % 16:x}" / str(key)
        for _ in range(3):
            try:
                data = path.read_bytes()
                counts["read_ok" if data == blobs[key] else "read_partial"] += 1
            except FileNotFoundError:
                counts["absent"] += 1
                if mode in ("rename", "link"):
                    tmp = path.with_name(f".{key}.{socket.gethostname()}.{os.getpid()}")
                    tmp.write_bytes(blobs[key])
                    if mode == "rename":
                        tmp.rename(path)
                    else:
                        try:
                            os.link(tmp, path)
                        except FileExistsError:
                            counts["lost_race"] += 1
                        tmp.unlink()
                else:
                    with path.open("wb") as f:
                        for at in range(0, BLOB_BYTES, 16384):
                            f.write(blobs[key][at : at + 16384])
                            f.flush()
                counts["written"] += 1
            except OSError as e:
                counts["stale" if e.errno == errno.ESTALE else "os_error"] += 1
    return counts


def add(args: tuple[str, str, float, int]) -> dict[str, float]:
    mode, root, start_s, worker = args
    n_shards = 16 if mode == "lock16" else 1
    waits_s = []
    rng = random.Random(f"{socket.gethostname()}{worker}")
    time.sleep(max(0, start_s - time.time()))
    begin_s = time.time()
    for _ in range(N_ADDS):
        with open(Path(root) / f"counter{rng.randrange(n_shards)}", "r+") as f:
            asked_s = time.time()
            if mode != "nolock":
                fcntl.flock(f, fcntl.LOCK_EX)
            waits_s.append(time.time() - asked_s)
            n = int(f.read() or 0)
            f.seek(0)
            f.write(str(n + 1))
            f.flush()
            os.fsync(f.fileno())
    return {"adds": N_ADDS, "seconds": time.time() - begin_s, "max_wait_s": max(waits_s)}


def main() -> None:
    mode, root, start_s = sys.argv[1], sys.argv[2], float(sys.argv[3])
    if mode in ("holder", "waiter"):
        with open(Path(root) / "counter0", "r+") as f:
            begin_s = time.time()
            fcntl.flock(f, fcntl.LOCK_EX)
            print(mode, "got the lock after", round(time.time() - begin_s, 2), "s", flush=True)
            time.sleep(60 if mode == "holder" else 0)
        return
    work = publish if mode in ("rename", "link", "inplace") else add
    with Pool(N_WORKERS) as pool:
        results = pool.map(work, [(mode, root, start_s, w) for w in range(N_WORKERS)], chunksize=1)
    combine = {k: (max if k in ("seconds", "max_wait_s") else sum)(r[k] for r in results) for k in results[0]}
    print(json.dumps({"mode": mode, "host": socket.gethostname(), **{k: round(v, 2) for k, v in combine.items()}}))


if __name__ == "__main__":
    main()
