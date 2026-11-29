import os
import unittest

from transformers import AutoTokenizer

from model_budget import MAX_NEW_TOKENS

EXAMPLE = "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum"


class ModelBudget(unittest.TestCase):
    def test_canonical_declaration_fits_the_generation_budget(self):
        tokenizer = AutoTokenizer.from_pretrained(
            os.path.join("lab", "models", "SmolLM2-135M-Instruct")
        )
        tokens = len(tokenizer.encode(EXAMPLE))
        self.assertLessEqual(
            tokens, MAX_NEW_TOKENS, "%d tokens exceed budget %d" % (tokens, MAX_NEW_TOKENS)
        )


if __name__ == "__main__":
    unittest.main()
