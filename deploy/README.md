# Running peesoML on a home NAS

This folder is everything a NAS needs: a compose file, an updater that checks for new
versions every 5 minutes and rolls back by itself if one is unhealthy, and a script to roll
back by hand. Images come from `ghcr.io/jimnpe/peesoml` (linux/amd64 and linux/arm64).

| File | What it is |
|---|---|
| `docker-compose.yml` | the `peeso` service, the one-shot `peeso-base` builder, and the on-demand `peeso-watch` |
| `peeso.env.example` | settings; copy to `.env` |
| `peeso-update.sh`, `peeso-lib.sh` | the updater (bash, docker, curl; no third-party updater) |
| `peeso-update.service`, `peeso-update.timer` | runs the updater every 5 minutes with systemd |
| `peeso-rollback.sh` | roll back by hand to a version you choose |
| `test/test-updater.sh` | the end-to-end test CI runs (healthy and unhealthy versions) |

peesoML has no network server yet. You talk to it with `docker exec` (below), so the compose
file publishes no port. When a server exists, publish it only on the home network or the
WireGuard address, never on `0.0.0.0`; the compose file shows how.

## 1. Before you start

- A NAS (or any Linux box) with Docker and Docker Compose v2. On UGREEN NAS systems (UGOS
  Pro): App Center → install **Docker**; then Control Panel → Terminal → enable **SSH**, and
  log in as your admin user. Other NAS systems (Synology Container Manager, QNAP Container
  Station, TrueNAS, Unraid) work the same way once you have a shell with `docker compose`.
- About 150 MB for the image, a few MB for the first-run base, and about 1.5 GB more if you add
  ConceptNet. The service is limited to 2 CPU cores and 1 GB of memory; answering needs
  around 100–210 MB.

## 2. Where the data lives

| Inside the container | On the NAS (`.env`) | What | Encrypted? |
|---|---|---|---|
| `/data/base` | `$PEESO_DATA_DIR/base` | knowledge images, one read-only folder per source and format version (`v1/core`, `v1/conceptnet`, …) | not needed: public data |
| `/data/users` | `$PEESO_USERS_DIR` | personal layers (`<user>/personal.hdc`, its records and audit log) | **yes, required** |
| `/data/config` | `$PEESO_DATA_DIR/config` | settings | no |
| `/data/logs` | `$PEESO_DATA_DIR/logs` | `updates.log` (updates and rollbacks; mounted read-only in the container) | no |
| — | `$PEESO_DATA_DIR/updater` | the updater's state: `previous`, `bad-versions`, `hold` | no |

Nothing is baked into the image except the program and the small text sources the base is
built from. Deleting a folder under `/data/base` removes that knowledge source and nothing else.

### Encrypted personal data

Personal data is always encrypted at rest (PRINCIPLES.md; DECISIONS.md: LUKS, no per-file
encryption, because that would break memory-mapping). On a NAS, put `PEESO_USERS_DIR` on an
encrypted LUKS container file (works on any Linux NAS, as root):

```bash
fallocate -l 2G /volume1/peeso-users.luks                 # size as you like
cryptsetup luksFormat /volume1/peeso-users.luks           # choose a strong passphrase
cryptsetup open /volume1/peeso-users.luks peeso-users
mkfs.ext4 /dev/mapper/peeso-users
mkdir -p /mnt/peeso-users && mount /dev/mapper/peeso-users /mnt/peeso-users
chown 10001:10001 /mnt/peeso-users
```

After a reboot: `cryptsetup open … && mount …` again before starting peesoML. (A NAS's own
encrypted shared folder also works if you prefer its UI; keep its key off the NAS.) If the
folder is not mounted, `docker compose up` would create an empty, unencrypted folder in its
place, so check `mount | grep peeso-users` first.

## 3. First run

```bash
sudo mkdir -p /opt/peeso && sudo cp -r deploy /opt/peeso/       # or git clone and use deploy/
cd /opt/peeso/deploy
cp peeso.env.example .env && nano .env                          # PEESO_VERSION, PEESO_DATA_DIR, PEESO_USERS_DIR
set -a; . ./.env; set +a                                        # load the paths from .env
sudo mkdir -p "$PEESO_DATA_DIR"/{base,config,logs}
sudo chown -R 10001:10001 "$PEESO_DATA_DIR"/base "$PEESO_DATA_DIR"/config
docker compose up -d
docker compose ps                                               # peeso should become "healthy"
```

`peeso-base` runs first, builds the core base (seed pack, LOD schemas, IT pack) in seconds,
and exits; `peeso` then starts with the base mounted read-only. If the GHCR package is
private, log in once: `echo <token> | docker login ghcr.io -u <github user> --password-stdin`
(a token with only `read:packages`), and put the same values in `GHCR_USER` / `GHCR_TOKEN`.

Ask it something:

```bash
docker exec -it peeso peeso-entrypoint.sh chat
docker exec -it peeso peeso-entrypoint.sh memory list       # what it knows about you
docker exec peeso peeso-entrypoint.sh audit                 # updates, rollbacks, memory changes
```

### More knowledge (optional, once)

Each part is built once into its own read-only folder and picked up on the next start:

```bash
docker compose run --rm peeso-base build-base conceptnet   # ~475 MB download, ~1 GB image
docker compose run --rm peeso-base build-base wikidata     # slow on purpose: one query every 5 s
docker compose run --rm peeso-base build-base watch        # Backblaze Drive Stats 2023, ~3.7 GB download, deleted after
docker compose run --rm peeso-base build-base status
docker compose restart peeso
```

The health check asks "what is a firewall used for?", which the core base answers. Override
it with `PEESO_HEALTH_QUESTION` / `PEESO_HEALTH_EXPECT` (for example "is fire hot?" / "hot"
once ConceptNet is built).

### Watching drives

`peeso-watch` runs `peeso-cli watch drives`, which reads SMART data with `smartctl` (read-only)
and says "check this drive" or "looks normal", never "will fail". It needs, and is the only
service that gets:

- **the disk, read-only**: `devices: /dev/sda:/dev/sda:r` (`r` = read; no write, no mknod).
  Add one line per disk (`PEESO_DISK_1` in `.env`).
- **the host's `disk` group** (`PEESO_DISK_GID`, from `getent group disk`), so uid 10001 may
  open the device.
- **one capability, `SYS_RAWIO`**, which Linux requires for the ATA SMART read commands.
  smartctl carries it as a file capability, so it runs as uid 10001, not root, with no network.

```bash
docker compose run --rm peeso-watch
```

This setup has not been tried on real disks yet (the build machine has none). If smartctl says
"Permission denied", check the gid; if your disk sits behind a USB bridge, add `-d sat` with
`--device` as smartctl's documentation describes.

## 4. Automatic updates

```bash
sudo cp peeso-update.service peeso-update.timer /etc/systemd/system/
sudo nano /etc/systemd/system/peeso-update.service     # fix the two paths if not /opt/peeso/deploy
sudo systemctl daemon-reload && sudo systemctl enable --now peeso-update.timer
systemctl list-timers peeso-update.timer
```

No systemd (or UGOS's Task Scheduler instead): add this cron line as root (`crontab -e`):

```
*/5 * * * * /opt/peeso/deploy/peeso-update.sh --dir /opt/peeso/deploy >> /var/log/peeso-update.log 2>&1
```

Every run: read the X.Y.Z tags from GHCR → if one is newer than `PEESO_VERSION` in `.env` and
has not failed here before, pull it, save the running version as `previous`, switch `.env`,
recreate the container → wait up to `PEESO_HEALTH_TIMEOUT` (240 s) for "healthy" → if it is
not healthy, switch back to `previous`, add the version to `bad-versions` (never tried again),
and log why. `peeso-update.sh --check` only reports what it would do.

## 5. Rolling back by hand

```bash
./peeso-rollback.sh 0.3.1        # switch to 0.3.1 and hold automatic updates there
./peeso-rollback.sh --previous   # the version that ran before the last update
./peeso-rollback.sh --release    # resume automatic updates (goes to the newest good version)
```

## 6. Logs

- `$PEESO_DATA_DIR/logs/updates.log`: one line per update, rollback, failed pull or hold
  (time, event, from, to, reason). `docker exec peeso peeso-entrypoint.sh audit` shows it, with
  the personal memory's own audit log (date, action, record id, never the content).
- `docker compose logs peeso`, `docker inspect peeso --format '{{json .State.Health}}'`
- `journalctl -u peeso-update` (systemd) or `/var/log/peeso-update.log` (cron).

## 7. Backups

- **Back up** `$PEESO_USERS_DIR` (your personal layers): stop peeso, copy the folder, start it.
  Keep the backup encrypted too (for example, back up the LUKS container file itself while it
  is closed, or use an encrypted backup tool).
- `$PEESO_DATA_DIR/config` and `.env`: small; back them up.
- `$PEESO_DATA_DIR/base` needs no backup: it is rebuilt from public sources.

## Watchtower (optional, only if you already use it)

The original `containrrr/watchtower` was archived on 2025-12-17 and gets no more fixes. The
maintained fork is `nickfedor/watchtower` (github.com/nicholas-fedor/watchtower, Apache-2.0,
active as of 2026-12). It can update peesoML if you set `PEESO_VERSION=latest`, but it does
not roll back on a failed health check and it does not write `updates.log`, so `peeso-cli
audit` will not see its updates. Use either it or `peeso-update.sh`, not both.
