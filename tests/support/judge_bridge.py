"""File-backed bridge for --judge-command.

The harness writes one review prompt to stdin for each review_request. This
adapter records the request and waits for the external AI judge (the agent
driving the loop) to append a matching review line, then prints that review
on stdout. All judgement lives in the agent, not in this relay.
"""

import json
import os
import sys
import time

REQUESTS = os.path.join("lab", "judge_requests.jsonl")
REVIEWS = os.path.join("lab", "judge_reviews.jsonl")


def read_lines(path):
    if not os.path.exists(path):
        return []
    try:
        with open(path, encoding="utf-8") as handle:
            return [line for line in handle if line.strip()]
    except OSError:
        # Windows can briefly deny a read while the agent appends a review;
        # that is contention, not a reason to abandon the request.
        return []


def main():
    prompt = sys.stdin.read()
    requests = read_lines(REQUESTS)
    index = len(requests) + 1
    with open(REQUESTS, "a", encoding="utf-8") as handle:
        handle.write(json.dumps({"index": index, "prompt": prompt}) + "\n")

    deadline = time.time() + 600  # a live agent may take a minute to review
    while time.time() < deadline:
        for line in read_lines(REVIEWS):
            try:
                reply = json.loads(line)
            except ValueError:
                continue
            if reply.get("index") == index:
                sys.stdout.write(reply.get("text", ""))
                return 0
        time.sleep(0.2)
    sys.stderr.write("judge bridge timed out waiting for review %d\n" % index)
    return 1


if __name__ == "__main__":
    sys.exit(main())
