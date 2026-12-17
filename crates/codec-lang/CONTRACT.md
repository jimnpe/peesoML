# `codec-lang` Crate Contract

## Inputs
- Declarative `.lang` rule pack definitions (`bind`, `concept`, and `realize` directives).
- External natural-language text or AST tokens.
- Active promoted concepts in `snn-kernel`'s Hot ring buffer.

## Outputs
- Encoded `HyperVector10k` query vectors built via `.lang` cross-lingual lexical bindings.
- Deterministic phrase vectors (`encode_phrase_with_ngrams`) bundling whole words with overlapping 3-character n-grams, for compilers that emit Cold `.hdc` concept nodes.
- Random-indexing concept vectors (`semantic::random_index`): each concept's own ID bundled with its graph neighbours' vectors weighted by edge strength, for configurable rounds and weights.
- Realized target-language snippets (e.g., Python code) matched from active Hot concepts via declarative `.lang` rules.

## Forbidden Operations
- **NEVER bypass `snn-kernel`** to mutate Cold `.hdc` storage directly.
- **NEVER hardcode language translations or output snippets** outside declarative `.lang` rule packs.
- Must NEVER duplicate HDC bit-level math or mmap layout logic owned by `hdc-math` and `storage-mmap`.
