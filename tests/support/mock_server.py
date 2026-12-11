"""Local Ollama-shaped stand-in for live harness-lab demonstrations.

Python standard library only. Not part of the Rust build; used by hand to
show real HTTP round trips when no local model server is running.
"""

import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        request = json.loads(self.rfile.read(length).decode("utf-8"))
        model = request.get("model", "alpha")
        prompt = request.get("prompt", "")
        if "You are reviewing" in prompt:
            text = (
                "VERDICT|revise|answer is thin\n"
                "SCORE|6|correct but no explanation\n"
                "CONFIDENCE|80\n"
                "NEED|comparison helper|the task needs a comparison\n"
                "DROP|unused helper|never used by any answer\n"
                "EDIT|NEED parser|accept empty body|reduces malformed declarations\n"
                "DEFECT|no explanation|show steps|minor\n"
                "STRENGTH|correct sum|answer says 5\n"
                "RISK|no compile check|add a build gate\n"
                "EVIDENCE|blind_response.raw"
            )
        elif "working on this task until it is completely finished" in prompt:
            # Two-turn stand-in: declare the need first, then report DONE.
            # The transcript marker distinguishes the continuation turn.
            text = (
                "DONE|all parts finished = 5"
                if "Turn 1" in prompt or "Turn 2" in prompt
                else "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum\nStill working on the parts."
            )

        elif "Phase: probe" in prompt:
            if model == "alpha":
                text = (
                    "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum"
                    if "add two integers" in prompt
                    else "NEED|format_result|fn() -> String|String::new()|format"
                )
            else:
                text = (
                    "NEED|add|fn() -> i64|5|sum"
                    if "add two integers" in prompt
                    else "NEED|reverse|fn() -> String|String::new()|reverse"
                )
        else:
            text = "answer from %s: done" % model
        body = json.dumps({"model": model, "response": text, "done": True}).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        # Request logging is noise for these single-purpose test servers.
        return


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
    HTTPServer(("127.0.0.1", port), Handler).serve_forever()
