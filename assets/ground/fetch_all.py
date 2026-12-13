r"""Downloads every CC0 set of materials.py (Poly Haven and ambientCG, 2k) into ROOT/<set>/
for pack.py; used by the release workflow.

    python -I assets/ground/fetch_all.py ROOT
"""
import json, os, sys, urllib.request, zipfile, io
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from materials import SETS
ROOT = sys.argv[1]
UA = {"User-Agent": "asset-fetch/1.0"}
def get(u):
    with urllib.request.urlopen(urllib.request.Request(u, headers=UA), timeout=300) as r: return r.read()
MAPS = {"Diffuse": "diff", "nor_gl": "nor_gl", "Rough": "rough", "Displacement": "disp"}
for path in SETS.values():
    src, aid = path.split('/')
    d = os.path.join(ROOT, src, aid); os.makedirs(d, exist_ok=True)
    if src == 'ambientcg':
        z = zipfile.ZipFile(io.BytesIO(get(f"https://ambientcg.com/get?file={aid}_2K-JPG.zip")))
        for n in z.namelist():
            if n.endswith('.jpg') and '/' not in n: open(os.path.join(d, n), 'wb').write(z.read(n))
    else:
        files = json.loads(get(f"https://api.polyhaven.com/files/{aid}"))
        for key, name in MAPS.items():
            e = files[key]["2k"]; url = (e.get("jpg") or e["png"])["url"]
            open(os.path.join(d, name + os.path.splitext(url)[1]), 'wb').write(get(url))
    print(path, sorted(os.listdir(d)), flush=True)
