# PLAN: plugin sanitization and ephemeral messaging

Status: planned. It applies to **every** plugin (vision, sound, connectors, document readers, future ones) and must be in place before any plugin that handles user content ships. Follow PRINCIPLES.md, DECISIONS.md and PLAN-users-access-and-mcp.md.

## Goal

Sensitive data (passwords, tokens, keys, personal details) is removed at the edge, by the plugin that first sees it. The rest of peesoML reasons only about placeholders, so the secret simply isn't there to leak into memory, logs, dreams, training data or other plugins. When an answer needs the real value, it is put back at the last moment and then wiped.

## Scope of the promise

- **Physical security is the owner's job.** Once someone has physical access to a machine, only encryption still protects data. peesoML doesn't try to defend against its own owner or someone holding the hardware. (Stated in PRINCIPLES.md.)
- **What this plan guarantees:** a plugin cannot skip, weaken or fake sanitization, peesoML refuses to run one that tries, and **whoever builds the sanitizer (including an AI coding agent) cannot make the tests pass without the sanitizer actually working.** See "Builder-proof tests" below.

## The rules (the specification)

### 1. The host enforces, the plugin can't opt out

- **Plugins run sandboxed** (WebAssembly, as in the plugin plan), with no direct access to core memory, the knowledge files, the logs, the network or other plugins. Their only channel is the host's message broker.
- **Every message a plugin sends goes through the host's sanitizer,** whatever the plugin did itself. The plugin's own sanitization is a first pass. The host's pass is mandatory and can't be turned off by a plugin or its manifest.
- **Fail closed:** if sanitization errors, times out or can't parse a message, the message is dropped and the request answers "I couldn't process that safely". Nothing passes unchecked.

### 2. Placeholders and the vault

- Detected secrets and personal data are replaced with **typed placeholders** that carry meaning but not the value, so context isn't lost: `[PASSWORD_1]`, `[API_KEY_1]`, `[EMAIL_1]`, `[IP_1]`, `[PERSON_1]`, `[ACCOUNT_ID_1]`.
- **The real values go into a vault owned by the host,** not the plugin, scoped to a single request and encrypted with a fresh key that's only held in memory.
- **Putting values back:** only at the final output step, and only where the user is the one seeing the answer and the answer actually needs it. The user can always choose to see placeholders instead.
- **Placeholders can never be written** to long-term memory, dreaming replays, training data, the audit trail or the regret log with their real values. Only the placeholder type may be recorded ("a password was present").

### 3. What counts as sensitive (minimum list, extensible)

- Passwords, passphrases and PINs (from labels like "password:", form fields and similar contexts)
- API keys, tokens, private keys and connection strings (known formats plus high-entropy strings)
- Email addresses, phone numbers, postal addresses
- IP addresses, MAC addresses and hostnames (configurable: on by default for anything leaving the plugin)
- Payment card numbers (with checksum), bank and government ID numbers
- Names of people (best effort)
- Anything the user marks "always hide"

Detectors are rules and checksums first (precise and cheap), plus an entropy check for unknown secrets. Any learned detector may only *add* detections, never remove rule-based ones.

### 4. Ephemeral by default

- **Everything in flight is temporary:** plugin messages, working memory and intermediate "thoughts" live only for the request, unless the user asks peesoML to remember something. Then only the sanitized form is stored.
- **Memory handling:** secret-holding buffers are wiped on release (zeroised), kept out of swap where the OS allows, and crash dumps are disabled for processes holding them.
- **Encrypted channels between components:** each plugin connection uses an authenticated, encrypted channel (for example the Noise protocol) with fresh keys per session, so a captured message is useless and a fake plugin can't join.
- The vault key is destroyed when the request ends, making any leftover ciphertext unreadable.

### 5. Plugins must prove it before they load

- **Signed manifest:** declares the plugin's permissions, data types it handles and its sanitizer version. Unsigned or altered plugins don't load.
- **Conformance suite (mandatory, runs at install and on every update and build):**
  - **Canary secrets:** a seeded generator plants fake passwords, keys, cards and personal details in realistic inputs (text, screenshots, audio transcripts, documents). The test passes only if **zero canaries** appear in anything leaving the plugin, the memory, the logs or the audit trail.
  - **Disguised secrets:** split across lines, in images, unusual encodings, look-alike characters, zero-width characters and base64, with new variants drawn by seed each run, so the suite can't be memorised.
  - **Fuzzing:** malformed and adversarial inputs must fail closed, never pass through.
  - **No bypass:** a deliberately malicious test plugin tries to send raw data, write logs directly, open the network and skip the broker. Every attempt must be blocked and logged.
  - **Restoration tests:** placeholders put back correctly only in the user's final answer, and never anywhere else.
- **Runtime canaries:** the host occasionally plants canaries in live traffic (marked internally) and alerts if one is ever seen past the sanitizer. A single hit disables that plugin until fixed.

### 6. Builder-proof tests (the builder can't cheat)

The tests are written so that the agent or person building the sanitizer cannot pass them without a sanitizer that really works:

- **Frozen and protected test suite:** the conformance suite lives in its own directory, protected by CODEOWNERS so changes need jim's approval, with file hashes checked in CI (like the anti-cheat suite). The builder may add tests but never edit, weaken, skip or delete existing ones.
- **Secret seed:** the canary generator's seed comes from a CI secret the builder never sees, and changes every run. The canaries tested in CI are never in the repo, so they can't be special-cased.
- **No special cases:** CI fails if sanitizer code contains a canary value, a test-only branch, a check for the test environment, or a hard-coded string from the generator. A static scan looks for these.
- **Mutation testing:** CI deliberately breaks the sanitizer (removes a detector, disables the vault, skips the host pass) and the suite **must fail** for each mutant. A suite that still passes on broken code is itself a failure.
- **Counts can't shrink:** CI fails if the number of tests, canary types or disguise types goes down, or if any allow-list, skip or ignore is added without jim's approval.
- **Independent review:** before a sanitizer change merges, a separate reviewer (a fresh agent or a person who didn't write it) gets the diff and the spec, tries to find a bypass, and must report one way or the other.

### 7. Auditable without leaking

- The audit trail records which plugin ran, which placeholder *types* were created and restored, and any blocked attempt. Never the values.
- `peeso-cli plugins status` shows each plugin's permissions, signature, sanitizer version and last conformance result.

## Order

1. The broker, the vault, the typed placeholders and the host-side sanitizer, with the conformance suite.
2. Encrypted, authenticated channels between components.
3. Retrofit existing paths (chat input, documents, online pages) to use the same sanitizer.
4. Then the first plugin that handles user content (vision Stage 1, OCR of screenshots), which must pass the suite before merging.

Gate for each step: zero canary leaks across seeded runs, all bypass attempts blocked, no change to normal answers on the dev list and the 20 questions, and the compute budgets kept.
