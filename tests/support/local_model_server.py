"""Minimal OpenAI-compatible server for a locally downloaded transformers model.

Standard library + transformers/torch, no extra runtime dependency. Serves the
exact wire shape harness-lab's HttpAdapter expects.
"""

import json
import os
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from model_budget import MAX_NEW_TOKENS

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer
torch.set_num_threads(1)

MODEL_DIR = os.environ.get(
    "HARNESS_MODEL_DIR",
    os.path.join("lab", "models", "SmolLM2-135M-Instruct"),
)
tokenizer = AutoTokenizer.from_pretrained(MODEL_DIR)
model = AutoModelForCausalLM.from_pretrained(MODEL_DIR)
model.eval()


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        request = json.loads(self.rfile.read(length).decode("utf-8"))
        messages = request.get("messages", [])
        try:
            prompt = tokenizer.apply_chat_template(messages, tokenize=False, add_generation_prompt=True)
        except Exception:
            prompt = "\n".join(str(m.get("content", "")) for m in messages)
        inputs = tokenizer(prompt, return_tensors="pt")
        with __import__("torch").no_grad():
            output = model.generate(
                **inputs,
                max_new_tokens=MAX_NEW_TOKENS,
                do_sample=False,
                pad_token_id=tokenizer.eos_token_id,
            )
        text = tokenizer.decode(output[0][inputs["input_ids"].shape[1]:], skip_special_tokens=True)
        body = json.dumps({
            "id": "local-model",
            "object": "chat.completion",
            "model": request.get("model", "llama"),
            "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
        }).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        body = json.dumps({"data": [{"id": "llama"}]}).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        # Request logging is noise for these single-purpose test servers.
        return


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8250
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
