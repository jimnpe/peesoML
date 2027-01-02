# PLAN: multiple users, sign-in, phone sync and the MCP server

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md and DECISIONS.md (AGPL, encryption at rest and in transit, WireGuard, auditable and accountable).

## Rules

- **Shared base, private people.** Everyone shares the read-only base knowledge (ConceptNet, Wikidata, packs). Each person's personal layer (memory, taught facts, slang, audit of their own use) is theirs alone.
- **The admin can't read users' data.** Each personal layer is encrypted with that user's own key, and the server never stores that key unlocked.
- **Honest about the limit:** while someone is signed in and asking, the server holds their key in memory to answer. A compromise of the running server during a session exposes that session. It's locked again on sign-out or timeout. Stated plainly in the docs.
- **No SMS, ever for now.** It costs money and is the weakest kind of second factor.
- **Everything is audited:** sign-ins, failed attempts, key changes, API calls, MCP calls and connection approvals.

## Stage 1: accounts and sign-in

- **Adults only ([TERMS.md](TERMS.md)):** the first-time setup screen shows the full adults-only clause from `data/terms/adults-only.txt` with a tick box that is not ticked in advance, and setup can't continue until it is ticked. Account creation shows the same clause and needs an 18+ confirmation (self-confirmed, or by the admin for a household account). Both go in the audit trail: date and time, account, clause version (SHA-256 of the clause file), who confirmed (self or the admin), nothing else (`peeso-cli setup --accept-adults-only`, `account create <name> --confirm-18 | --confirmed-by <admin>`, `device add <name> --confirm-18 [--shared]`). No age bands, no accounts for minors.
- **Passkeys first:** WebAuthn / FIDO2, covering platform passkeys (phone, laptop) and hardware keys (such as a YubiKey). A user can register several.
- **Authenticator-app codes as the second factor:** TOTP (RFC 6238) for anyone signing in with a password. The TOTP secret is stored encrypted.
- **Backup codes:** 10 single-use codes, shown once at setup, stored only as hashes. Using one is logged, and the user is reminded to make new ones.
- **Username and password:** a normal sign-in option for everyone, hashed with Argon2id. Password alone works on the home network. A second factor (TOTP or a passkey) is required for admin accounts and for any sign-in from outside the home network, including MCP and the public address. Users are encouraged, but not forced, to add one at home too.
- **Protection:** rate limits, slow-downs after failures, a lockout alert, and session timeouts. Sessions are tied to the device and can be revoked from a "your devices" list.
- **Gate:** tests that setup and account creation can't finish without the 18+ tick and that each tick is logged with the clause version; tests for each sign-in path, the backup-code single use, lockout and session revocation. Use an established, maintained WebAuthn library, and log its licence.

## Stage 2: per-user encryption

- **Each user gets a random data key** that encrypts their personal layer. That key is stored only in *wrapped* (encrypted) copies:
  - **Wrapped by a passkey:** using the WebAuthn PRF extension (hmac-secret) where the authenticator supports it, so the unwrapping key is made on the user's device and never stored by the server.
  - **Wrapped by the password:** an Argon2id-derived key, for users with a password.
  - **Wrapped by a recovery key:** printed or saved by the user at setup. Without any of these, the data can't be recovered, and the setup screen says so clearly.
- **TOTP codes don't unlock data.** They change every 30 seconds and the server has to know the secret to check them, so they're only used for proving who you are.
- **In use:** the unwrapped key lives in memory only during a session, is wiped (zeroised) on sign-out or timeout, and is never written to disk or logs.
- **Gate:** tests that one user's key can't open another user's layer, that the admin account can't read user layers, and that keys are wiped after sign-out (checked with a memory-scan test).

## Stage 3: OpenAI-compatible API, so Open WebUI works without a fork

**Built 2026-12-24** as `peeso-cli serve --api`, ahead of Stages 1 and 2 (repo admin), with LibreChat as the front end ([deploy/librechat](deploy/librechat/README.md)). One key per person. Until Stage 2, personal layers are not encrypted by peesoML itself: keep `users` on encrypted storage.

- **Provide** `/v1/models` and `/v1/chat/completions` (including streaming), following the OpenAI-style format closely enough that Open WebUI and similar tools work unchanged. peesoML shows up as a model, for example "peeso".
- **Users:** each peesoML user can make their own API keys, so a key maps to exactly one user and their personal layer. Check whether Open WebUI can pass along which of its users is signed in. If it can, map that safely to peesoML users. If not, use one key per person.
- **Honesty survives the format:** credit and "I don't know" stay in the answer text. An optional extra field carries sources for tools that can show them.
- **Licence:** we don't fork or rebrand Open WebUI. Check its current licence and record it in THIRD_PARTY_NOTICES.md as a separate tool that people run themselves.
- **Gate:** a scripted Open WebUI session (or a recorded one) works end to end, and two users chatting at once never see each other's personal facts. Add a test for that.

## Stage 4: phone and desktop app with sync

- **The device holds the main copy** of the user's personal layer, encrypted. The server keeps an encrypted backup that it can't read, like a password manager's sync.
- **Per question:** the app sends only the personal records that question needs, unlocked, over WireGuard or TLS. The server answers, then forgets them. Personal questions also work fully offline on the device.
- **Sync:** records are append-only with IDs and timestamps. Edits and deletes sync as records, and conflicts are resolved per record (latest edit wins, both versions kept in history). Deletes really delete, everywhere.
- **Lost phone:** restore from the server backup using a passkey on a new device or the recovery key.

## Stage 5: offline base knowledge on the device

- **A storage slider in settings:** "How much storage can peesoML use?", up to 25% of the device's free space, with a plain estimate ("about 1.1 GB").
- **The base is split into shards** by domain and pack (everyday words, IT, science and so on). With a small slice, the device keeps a core set plus the shards this user actually uses, and asks the server for the rest when online.
- **What stays is decided by use,** which is the salience job the SNN was given:
  - Shards this user never touches are dropped after 120 prompts, a starting value that becomes adaptive later.
  - Once a shard is needed, it's fetched and stays.
  - All usage tracking stays on the device.
- **Updates** are small diffs, downloaded only on Wi-Fi while charging (both settings can be changed).
- **Gate:** answers with the full base and with a 10% slice agree on everything the slice covers, and missing shards produce "I'd need to check the server for that" offline, never a wrong answer.

## Stage 6: the MCP server, so peesoML can be watched while it trains on the home server

- **Read-only tools only:**
  - status and uptime
  - training progress
  - eval scores and their history
  - recent logs (with secrets and personal data removed)
  - DECISIONS.md and recent decisions
  - resource use
  - an audit summary

  No tool can change anything, and no tool can see any user's personal layer.
- **Approving a connection:** each MCP client has to be approved inside peesoML first. Approval creates:
  - its own GUID path, for example `https://peeso.example.com/mcp/<guid>`. The GUID only hides the endpoint from scanners. It is *not* the lock.
  - real authentication behind it. Use the MCP specification's authorization flow (OAuth-based) so it works as a custom connector in Claude and other clients, with sign-in through the Stage 1 accounts (passkey, or password plus TOTP).
  - a scope of read-only, and a name and expiry the user chooses.
- **Revoking:** each connection can be revoked on its own, without touching the others.
- **Reaching it:** through a reverse tunnel or proxy the owner already runs (for example Cloudflare Tunnel or Tailscale Funnel), with HTTPS only. Optionally, an access policy at the tunnel as an extra lock. Nothing is opened directly on the router.
- **Limits:** rate limits per connection. Every MCP call is logged with the connection, the tool, the time and the result size, so the user can see exactly when it was checked and what was looked at.
- **Gate:** an unapproved GUID gets nothing, a revoked connection stops working immediately, no tool returns personal data (with a test), and the whole flow works from a real MCP client.

## Deploying to the home server ("baking")

- Run in containers with CPU and memory limits, using the budgets already set.
- Storage sits on the encrypted container file planned in DECISIONS.md.
- Training jobs run as low-priority services with checkpoints, and resume after a reboot.
- Back up the base images, the encrypted user layers and the logs.
- Do this once the Watching phase is merged, and before Stage 6 goes live, so there's something worth watching.
