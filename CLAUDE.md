# Working on peesoML

At the start of every session, read these before anything else:

1. [PRINCIPLES.md](PRINCIPLES.md): the rules the project never breaks.
2. [DECISIONS.md](DECISIONS.md): what has already been decided, and why.
3. [ARCHITECTURE.md](ARCHITECTURE.md): crate boundaries and coding standards.

Rules:

- If a task conflicts with a principle, stop and ask the repo admin before doing it.
- When we make a new decision, add a line to DECISIONS.md (`date — decision — why`).
- Don't reopen a logged decision unless new evidence comes up, and say what the evidence is.
- Commit messages and PR titles use **Conventional Commits** (`feat:`, `fix:`, `docs:`, `chore:`, also `test:`, `refactor:`, `ci:`, `perf:`; `feat!:` or a `BREAKING CHANGE:` footer for breaking changes). release-please builds the version bump and the changelog from them.
- Never commit personal or home-setup details (hardware models, OS, domains, IPs, paths, family) or any secret to this public repo. Those live in the repo admin's private repo.
- Call the project owner "the repo admin" everywhere public: files, code comments, commits, pull requests, issues and release notes. Never use a first name, a real name or an email address. The GitHub username appears only in links.
- Releases: release-please keeps an open release PR. Merge it only after the repo admin approves. Never push tags yourself; release-please creates the tag, the GitHub release and (in the same run) the Docker image.
