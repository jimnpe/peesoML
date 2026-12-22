# Conversation stories

Whole conversations with the reply each line must get, checked by `tests/golden_stories.rs`. The idea, a test that is a readable conversation, comes from Rasa Open Source's test stories (Apache 2.0); the format is our own, without intent names.

- `## name` starts a story: a fresh personal store and a new session.
- `> line` is what the user says. The next line is the whole reply.
- `--- new session` ends the session and starts another with the same personal store.
- `# text` is a comment. `{today}` is today's date, `{+7}` the day a week from now, `{dir}` the test's folder.
