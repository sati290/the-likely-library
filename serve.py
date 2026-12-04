"""Static server with cross-origin isolation headers (needed for WASM threads).

    python serve.py [port]      (default 8765, binds 127.0.0.1)

SharedArrayBuffer, and therefore multithreaded ONNX Runtime WASM, is only
available when the page is cross-origin isolated (COOP + COEP headers).
"""
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class IsolatedHandler(SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-cache")
        super().end_headers()


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
    handler = partial(IsolatedHandler, directory=str(Path(__file__).parent))
    print(f"Serving on http://127.0.0.1:{port}/ (cross-origin isolated)")
    ThreadingHTTPServer(("127.0.0.1", port), handler).serve_forever()
