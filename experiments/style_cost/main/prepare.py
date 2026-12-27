"""Make one program's trees on the machine with the tool: `prepare.py SUBJECT PLACES_JSON STYLE_COST OUT PACKAGE FIRST MOST`."""

import json, shutil, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "pilot"))
import variants

subject, places_json, tool, out = (Path(a).resolve() for a in sys.argv[1:5])
package, first, most = sys.argv[5], int(sys.argv[6]), int(sys.argv[7])
places = json.loads(places_json.read_text())
trees = out / "trees"
shutil.rmtree(out, ignore_errors=True)
trees.mkdir(parents=True)
ignore = shutil.ignore_patterns(".git", "target")
for name, choice in [("chains", None), ("loops", ["all"])] + [
    (f"pick{share}_{j}", ["fraction", str(share / 100), str(SEED)])
    for share in (25, 50) for j in range(1, 7) for SEED in [1000 * share + j]
]:
    shutil.copytree(subject, trees / name, ignore=ignore)
    if choice:
        n = variants.apply(tool, places_json, trees / name, *choice)
        print(name, n)
edits = variants.edit_targets(subject, places, 20, seed=2)
(out / "edits.json").write_text(json.dumps(edits))
(out / "limits.json").write_text(json.dumps({"package": package, "first": first, "most": most}))
# Every edit at once must compile in both full trees.
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "pilot"))
import measure

for name in ("chains", "loops"):
    probe = out / "probe"
    shutil.rmtree(probe, ignore_errors=True)
    shutil.copytree(trees / name, probe)
    for file, function in edits:
        (probe / file).write_text(measure.edited((probe / file).read_text(), function))
    errors = variants.builds(probe, out / "check_target")
    print(name, "edits", "FAIL " + errors[0][:2000] if errors else "compile")
shutil.rmtree(out / "probe")
shutil.rmtree(out / "check_target")
