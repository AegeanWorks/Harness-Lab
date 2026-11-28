"""Tiny external-agent stand-in: read a review prompt, emit protocol lines."""

import sys

sys.stdin.read()
print("VERDICT|accept|external agent judged the answer")
print("SCORE|8|harness context was available")
print("NEED|formatter|report should be formatted")
