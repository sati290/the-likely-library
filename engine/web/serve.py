"""The bench page, cross-origin isolated (COOP/COEP), on http://127.0.0.1:8766/.

    python engine/web/serve.py [port]

Serves engine/web/ at /, the GGUFs from .cache/weights/ at /weights/, and the two WASM builds at
/wasm/likely-simd.wasm and /wasm/likely-scalar.wasm (build them first: engine/web/README.md).
"""
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB = Path(__file__).resolve().parent
ROOT = WEB.parent.parent
TARGET = WEB.parent / "target"
ROUTES = {
    "/wasm/likely-simd.wasm": TARGET / "simd/wasm32-unknown-unknown/release/likely_wasm.wasm",
    "/wasm/likely-scalar.wasm": TARGET / "wasm32-unknown-unknown/release/likely_wasm.wasm",
}


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".js": "text/javascript",
                      ".wasm": "application/wasm"}

    def translate_path(self, path):
        path = path.split("?")[0]
        if path in ROUTES:
            return str(ROUTES[path])
        if path.startswith("/weights/"):
            return str(ROOT / ".cache" / "weights" / Path(path).name)
        return super().translate_path(path)

    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8766
    print(f"Serving on http://127.0.0.1:{port}/ (cross-origin isolated)")
    ThreadingHTTPServer(("127.0.0.1", port), partial(Handler, directory=str(WEB))).serve_forever()
