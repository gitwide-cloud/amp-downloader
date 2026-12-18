import json
import sys
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent / "app/src/main/python"))
from amp_runner import invoke

with tempfile.TemporaryDirectory() as folder:
    path = Path(folder)
    (path / "provider.json").write_text(json.dumps({"hosts":["*.example.org"]}))
    (path / "main.py").write_text("""
import json, sys
req = json.loads(sys.stdin.buffer.read())
if req["verb"] == "fetch":
    with open(req["out"], "xb") as out:
        out.write(b"test")
print(json.dumps({"ok":True,"verb":req["verb"]}))
""")
    output = path / "output"
    for verb in ("ping","inspect","list","resolve","fetch"):
        assert not output.exists()
        for host, allowed in [("badexample.org",False),("a.example.org",True)]:
            req = json.dumps({"verb":verb,"url":"https://"+host+"/track"})
            data = json.loads(invoke(folder, req, str(output)))
            assert data["ok"] == (verb=="ping" or allowed)
    assert output.read_bytes() == b"test"
