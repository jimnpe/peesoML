# anti_cheat

Tests only. Nothing in this folder changes the model, and the model's code must never be tuned
against it.

- `pool.txt`: 48 English, public-domain-in-the-USA, nonfiction Gutenberg books that peesoML
  has never trained on (drawn with seed 20261218 from books outside both training manifests).
  The list is compiled into `wonder`: `wonder fetch` skips these ids and `wonder learn`
  refuses any data directory that holds one. `run.py` also checks the training directory.
- `run.py`: one run. It draws a fresh seed (or takes `--seed` to repeat a run), fetches a
  random handful of pool books (`--books`, default 5) from the official mirror into a scratch
  directory, encodes them, and scores the trained model. It then builds a made-up language
  from random rules (24 topics of 6 random concepts, and a random successor rule between
  topics that holds 80% of the time), trains a fresh model on 80 books of it in memory, and
  scores 10 test books. Each part compares the model with random concepts, the most frequent
  concepts and repeat-previous-paragraph on the same items.

Reported: similarity and recall@10 (mean ± standard error), the paired difference of the model
against each baseline, CPU time and peak memory of each scoring step, and SHA-256 of every
file here. Repeat-previous similarity uses the whole previous paragraph; its recall@10 uses
the previous paragraph's 10 highest-IDF concepts so that it predicts 10 like the others.

The last line is PASS only if the model beats repeat-previous on similarity by more than two
standard errors on the pool books AND on the made-up language; otherwise FAIL.

```bash
cargo build --release -p wonder
python3 anti_cheat/run.py --concepts conceptnet.hdc --train-data wonder_data
```
