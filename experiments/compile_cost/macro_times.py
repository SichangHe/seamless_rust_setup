"""Time per procedural macro in one compile, summed over its uses.

Usage: macro_times.py PROFILE_JSON   (`rustc -Zself-profile -Zself-profile-events=default,args`, converted by `crox`)
"""

import collections
import json
import sys

data = json.load(open(sys.argv[1]))
events = [e for e in (data if isinstance(data, list) else data["traceEvents"]) if e["name"] in ("expand_proc_macro", "expand_derive_proc_macro_outer")]
derives = [e for e in events if e["name"] == "expand_derive_proc_macro_outer"]


def inside_derive(e: dict) -> bool:
    """The profiler reports a derive twice; count its outer event only."""
    return e["name"] == "expand_proc_macro" and any(d["ts"] <= e["ts"] and e["ts"] + e["dur"] <= d["ts"] + d["dur"] for d in derives)


us, n = collections.Counter(), collections.Counter()
for e in events:
    if not inside_derive(e):
        us[e["args"]["arg0"]] += e["dur"]
        n[e["args"]["arg0"]] += 1
for macro, total in us.most_common():
    print(f"{total / 1000:8.1f} ms {n[macro]:4d}  {macro}")
print(f"{sum(us.values()) / 1000:8.1f} ms total")
