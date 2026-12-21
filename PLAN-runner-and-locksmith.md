# PLAN: runner and locksmith (automatic unlocking of encrypted storage)

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md and DECISIONS.md (LUKS encryption at rest, encryption in transit, auditable and accountable).

## The idea

Personal data lives on LUKS-encrypted storage. Nobody should have to type a passphrase every time the home server reboots, but the data must stay locked if the home server (or its drives) leaves the house.

- **The runner** is peesoML on the home server (the existing image).
- **The locksmith** is a tiny image on another always-on device at home (a Raspberry Pi). It holds the other half of the lock.
- When the home server boots, it asks the locksmith, "are we home?" If the locksmith answers, the storage unlocks by itself. If it doesn't answer (the home server is stolen, or the drives are moved), it stays locked.

## How it works

- **Clevis and Tang** (open-source network-bound disk encryption). The locksmith runs a **Tang** server, and the runner side uses **Clevis** to bind a LUKS key slot to it.
- **The key never travels.** Tang uses a key exchange where neither side sends the disk key, and Tang never learns it. Someone who records the network traffic can't unlock anything.
- **Locks on the storage** (LUKS2 key slots):
  1. **Owner passphrase:** chosen by the user at setup. Used for admin tasks.
  2. **Locksmith binding** (Clevis plus Tang): used for automatic unlock.
  3. **Recovery codes:** generated at setup, for when the locksmith is gone.
- **Optional later:** if the home server turns out to have a TPM, use Clevis's Shamir secret sharing ("sss") to require both the TPM *and* the locksmith, so the drives alone and the home server away from home both stay locked. Check whether the server has a usable TPM first.
- Check the licences of Clevis and Tang, record them in THIRD_PARTY_NOTICES.md, and run them as separate programs.

## First-time setup (`peeso-cli setup unlock`)

1. **Choose the owner passphrase.** Enter it twice, with a strength check. It's never stored.
2. **Pair with the locksmith.** Enter the locksmith's address on the home network. The setup shows the locksmith's key fingerprint, and the user checks it matches what the Pi shows (`locksmith fingerprint`). That stops a fake locksmith on first use.
3. **Bind.** Clevis binds a key slot to that locksmith.
4. **Recovery codes.** It generates a long, random recovery key (stored in its own key slot), shown once as grouped codes, with options to print it or save it as a file.
5. **Prove the codes were saved.** The user has to type the recovery key (or a chosen group of it) back in before setup finishes. No skipping.
6. **Test.** It locks and unlocks once through the locksmith, then shows "Setup complete. The home server will now unlock by itself when the locksmith is reachable."

Every step is recorded in the audit trail, without secrets.

## On every boot

1. The unlock step runs **before** peesoML starts. It tries the locksmith, retrying for a set time (for example 10 minutes, to give the Pi time to boot after a power cut).
2. **If it unlocks:** it mounts the storage, then peesoML starts. Logged.
3. **If the locksmith can't be reached:** it stays locked, peesoML does *not* start, and it logs why and tries to notify (once notifications exist). The user unlocks by hand with the owner passphrase or a recovery code: `peeso-cli unlock`.
4. **Guard against the empty-folder trap:** peesoML refuses to start unless `/data/users` really is on an unlocked encrypted device, checked by verifying the mount is dm-crypt *and* that a marker file created at setup exists inside it. This replaces the "check `mount` yourself" step in the README.

## Where the unlock step runs on the home server

Some home server operating systems don't allow installing system packages permanently, so Claude Code must check and choose, then log the choice:
- **Preferred:** Clevis installed on the host, with a boot unit or script, if the operating system supports that and keeps it across updates.
- **Fallback:** a small one-shot **unlocker** container at boot. It's the only privileged container, has network access to the locksmith only, and runs `clevis luks unlock` plus the mount, with the mount shared to the host (bind propagation) so the runner sees it. It exits when done.
- Either way, it's documented step by step in the deployment docs, including how to start it at boot on common home server systems (Task Scheduler, a boot script or systemd, whichever actually works).

## The locksmith image (`ghcr.io/jimnpe/peesoml-locksmith`)

- A Tang server plus a tiny CLI (`fingerprint`, `rotate`, `status`, `backup`). Multi-arch (arm64 for the Pi, amd64 too).
- Keys live in a volume on the Pi. **Back them up** (`locksmith backup`, encrypted with a passphrase). If the Pi's keys are lost, the home server falls back to recovery codes.
- Listen only on the home network address (never 0.0.0.0, never forwarded through the router). Optionally firewall it so only the home server's address can reach it.
- Key rotation: `locksmith rotate`, then `peeso-cli unlock rebind` on the home server. Old keys are kept until the rebind is confirmed.
- Runs non-root, read-only, with minimal capabilities, and a health check.
- Built and published by the same release workflow as the runner, with the same version numbers.

## Watching for trouble before it matters

- Once a day, the runner checks it can reach the locksmith and that the binding still works, and warns *before* the next reboot if it doesn't ("The locksmith hasn't answered since Tuesday. If the home server restarts now, you'll need your recovery code.").
- `peeso-cli unlock status` shows: locked or unlocked, the locksmith's reachability, the fingerprint, the last successful unlock, and how many recovery key slots are in use.

## Encryption toggle: `PEESO_DISK_ENCRYPTION`

A switch in the compose `.env`: `PEESO_DISK_ENCRYPTION=1` (the default) or `0`.

- **What it switches:** only the disk-level lock on the home server (LUKS, the locksmith and the boot unlock). Nothing else.
- **What it never switches:** each person's own personal layer stays encrypted with their own key, on their devices and on the home server, always (PLAN-users-access-and-mcp.md, Stage 2). Setting it to `0` must never expose anyone's personal data in readable form.
- **The shared knowledge** (ConceptNet, Wikidata, packs, `/data/base`) is public data and is never encrypted in either mode, so it stays fast and memory-mapped.
- **With `0`:** the unlock step and the encrypted-mount guard are skipped, and peesoML starts on a plain folder.
- **Honest warnings:**
  - At every start, and in `peeso-cli unlock status`: "Disk encryption is OFF (PEESO_DISK_ENCRYPTION=0). Shared knowledge is unencrypted (it's public data). Personal layers are protected by each user's own key."
  - **Until per-user encryption exists:** setting `0` would leave personal data unencrypted on the home server. So, until that stage ships, peesoML refuses to start with `0` unless `PEESO_ALLOW_UNENCRYPTED_PERSONAL=1` is also set. It then shows a stronger warning naming exactly what is exposed. Once per-user encryption ships, that second switch is no longer needed and is removed.
- **Audit:** every start records which mode it ran in, and any change of mode is logged.
- **Principles:** this changes "personal data always encrypted at rest" into "personal data always encrypted at rest, by the disk lock, the per-user keys, or both, and never by neither without an explicit, warned override". Update PRINCIPLES.md and log it in DECISIONS.md with the reason: shared knowledge is public, so encrypting it costs speed and protects nothing.
- **Tests:** `0` starts without the locksmith. `0` without the override refuses to start while per-user encryption is missing. The warnings appear. With `1`, the guard still blocks an unencrypted folder.

## Personal locksmiths: the same idea for each person's own data

The house locksmith (the Pi) unlocks the *disk*. Each person also has their own **personal locksmith** that unlocks *their* personal layer: one of their own known devices or passkeys.

- **Each person's personal layer** (memory, taught facts, slang, their audit trail) is encrypted with their own random data key. This is the per-user encryption in PLAN-users-access-and-mcp.md, Stage 2. The two plans describe the same mechanism and are built together.
- **That key is only stored locked ("wrapped")** by things the person owns:
  - **a passkey or hardware key** (FIDO2), using the WebAuthn PRF extension, so the unlocking secret is made on the person's own device and never stored on the home server.
  - **a known device:** each of their devices (phone app, desktop app) holds its own device key in that device's secure storage (Secure Enclave, Android Keystore, TPM where available). A new device is added by approving it from an already-trusted device or passkey.
  - **their password**, as an Argon2id-derived key, if they chose to have one.
  - **personal recovery codes**, given at account setup, with the same "type one back before finishing" rule.
- **To use their data,** a person signs in from a known device or with a passkey. That unlocks their data key for the session only. The home server never holds it at rest, the admin can't read it, and it's wiped on sign-out or timeout.
- **Lost all devices and passkeys:** the recovery codes bring them back. Without any of these, their data is gone for good, and setup says so plainly.
- **Same pattern, two levels:** the house locksmith protects the whole folder against theft of the home server, and personal locksmiths protect each person from everyone else, including the admin. Either can be used alone, and both together is the strongest.

## Build order

Personal locksmiths (per-user encryption) come first, since they protect people from each other. The house locksmith comes after. Until per-user encryption ships, a deployment that runs with the disk lock off stores personal data unencrypted, and every start says so.

## How this fits with the other plans

This protects the whole personal-data folder at the disk level. PLAN-users-access-and-mcp.md adds a second layer: each user's personal layer is encrypted with that user's own key, so even an unlocked folder doesn't let one user (or the admin) read another's data. Both layers stay.

## Stages and gates

1. **Locksmith image and pairing:** the Tang container, fingerprint check, `setup unlock` against a test LUKS file.
2. **Boot unlock on the home server:** host or unlocker container (whichever works on that system), the start-up order, and the encrypted-mount guard.
3. **Recovery and monitoring:** manual unlock, recovery codes, the daily reachability check, rotation and rebinding.
4. **Optional TPM plus locksmith (sss),** if the home server has a TPM.

**Tests (CI, using a LUKS file on a loop device in a GitHub runner):**
- It unlocks with the locksmith up.
- It stays locked with the locksmith down, and peesoML refuses to start.
- The recovery code and the owner passphrase both work.
- The wrong locksmith (different keys) fails pairing and the fingerprint check catches it.
- peesoML refuses to start on an unencrypted `/data/users`.
- No secret ever appears in logs or the audit trail.
