"""One provider invocation in the Downloader's dedicated worker."""
import io
import json
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit


class Output(io.BytesIO):
    def write(self, data):
        if self.tell() + len(data) > 450000:
            raise ValueError("Provider reply too large")
        return super().write(data)


def invoke(directory, raw, target):
    root = Path(directory)
    manifest = json.loads((root / "provider.json").read_text())
    request = json.loads(raw)
    verb = request["verb"]
    if verb not in {"ping", "resolve", "fetch", "inspect", "list"}:
        raise ValueError("Unsupported request")
    if verb != "ping":
        url = urlsplit(request["url"])
        host = url.hostname or ""
        if (url.scheme != "https" or url.username is not None or url.port not in (None, 443)
                or not any(host.endswith(h[1:]) if h.startswith("*.") else host == h
                           for h in manifest["hosts"])
                or (manifest.get("path_prefixes") and not any(
                    url.path.startswith(p) for p in manifest["path_prefixes"]))):
            return json.dumps(dict(ok=False, error="Choose a provider that supports this link."))
    if verb == "fetch":
        request["out"] = target
    previous = sys.stdin, sys.stdout, sys.path[:], sys.argv
    output = Output()
    try:
        sys.stdin = io.TextIOWrapper(io.BytesIO((json.dumps(request) + "\n").encode()))
        sys.stdout = io.TextIOWrapper(output, encoding="utf-8", write_through=True)
        sys.path[:0] = [str(root), str(root / "vendor")]
        sys.argv = [str(root / "main.py")]
        sys.dont_write_bytecode = True
        try:
            runpy.run_path(sys.argv[0], run_name="__main__")
        except SystemExit as exc:
            if exc.code:
                raise ValueError("Provider stopped") from exc
        result = json.loads(output.getvalue())
        if not isinstance(result.get("ok"), bool):
            raise ValueError("Invalid provider reply")
        return json.dumps(result, ensure_ascii=False)
    finally:
        sys.stdin, sys.stdout, sys.path, sys.argv = previous

