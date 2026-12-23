import json
import subprocess
import sys

meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", "x86_64-pc-windows-msvc"], capture_output=True, check=True).stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
todo, seen = [i for i, p in packages.items() if p["name"] == "rivoli"], set()
while todo:
    i = todo.pop()
    if i not in seen:
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
rows = sorted((packages[i]["name"], packages[i]["version"], packages[i]["license"]) for i in seen if packages[i]["source"])
short = lambda s: "GPL-3.0" if s.startswith("GPL-3.0-only") else s.replace("/", " OR ").replace(" OR ", " or ").replace(" AND ", " and ")
with open(sys.argv[1], "w", newline="\n") as f:
    f.writelines(f"{n}\t{v}\t{short(l)}\n" for n, v, l in rows)
