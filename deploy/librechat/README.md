# LibreChat in front of peeso

[LibreChat](https://www.librechat.ai) is a chat page for the browser, on phones too, with an
account for each person. This folder runs it with one model, peeso, on your home network. It is a
separate program (MIT licence) that you run yourself: peesoML doesn't change or rebrand it.

It needs Docker with Compose, about 2 GB of memory, and a peesoML image newer than 0.2.1 (the first
with the API). Run every command in this folder.

## Set it up

**1. Settings.** This copies the example and fills in the secrets:

```bash
cp .env.example .env && chmod 600 .env
for k in CREDS_KEY JWT_SECRET JWT_REFRESH_SECRET MONGO_PASSWORD; do
  sed -i "s/^$k=$/$k=$(openssl rand -hex 32)/" .env
done
sed -i "s/^CREDS_IV=$/CREDS_IV=$(openssl rand -hex 16)/" .env
```

To use it from a phone, also set `LIBRECHAT_URL` and `LIBRECHAT_BIND` (see
[From a phone](#from-a-phone)). If you already run peeso from another compose file, stop that one
first and point `PEESO_DATA` at the folder that holds its `base`, `users`, `config` and `logs`.

**2. Start.** peeso runs as user 10001 and must be able to write to its folders. The first start
builds its knowledge, which takes a few minutes.

```bash
mkdir -p peeso/base peeso/users peeso/config peeso/logs
sudo chown 10001:10001 peeso/*
docker compose up -d
docker compose logs -f peeso      # until "peesoML API on http://…"; then Ctrl+C
```

**3. Accept the adults-only terms,** once:

```bash
docker compose exec peeso peeso-entrypoint.sh setup --accept-adults-only
```

**4. For each person: a peeso account, its key, and a LibreChat account.**

```bash
docker compose exec peeso peeso-entrypoint.sh account create alex --confirm-18
docker compose exec peeso peeso-entrypoint.sh account apikey create alex      # shown once
docker compose exec -e PEESO_USER=alex peeso peeso-entrypoint.sh setup --country US
docker compose exec librechat npm run create-user -- alex@example.com Alex alex
```

The last command asks for a password. The email address is only the name to log in with; nothing is
sent to it. The country is for the helpline that peeso names when someone is in danger, and for the dates of
holidays.

**5. Each person enters their own key.** Log in, tap **peeso** at the top, then the gear beside
peeso. Set **New key expiration** to **never** (it starts at 12 hours, after which the key has to
be entered again), paste the key and tap **Submit**.

A key opens one person's memory. Two people with the same key would share it, so there is no key
for the whole house.

**Check it:** ask "what is a firewall used for?", then "source?". The second reply names the source of the first.

## Sign-ups are closed

Nobody can make an account on the page; you make them with the command above. If you would rather
let people sign up themselves, set `ALLOW_REGISTRATION=true` in `.env`, run `docker compose up -d`,
and once the accounts are made set it back to `false` and run it again. The first account made is
LibreChat's administrator.

`docker compose exec librechat npm run list-users` lists the accounts; `npm run reset-password`
and `npm run delete-user` work the same way. To shut someone out of peeso as well, revoke their
key: `account apikey list`, then `account apikey revoke <id>`.

## From a phone

1. In `.env`, set `LIBRECHAT_BIND` to this machine's address on the home network and
   `LIBRECHAT_URL` to `http://<that address>:3080`, then run `docker compose up -d`.
2. With the phone on the same Wi-Fi, open that address in its browser. "Add to Home Screen" gives
   it an icon.

This is plain HTTP: someone else on your network could read it. With an HTTPS reverse proxy of your
own, set `LIBRECHAT_URL` to its `https://` address and `LIBRECHAT_HTTPS=true`. Never forward the
port in your router. Away from home, use a VPN into your network.

## What is turned off, and why

- **Other models, web search, plugins, tools, agents, code, file uploads, speech and shared
  links** are off. LibreChat and its database are on Docker networks with no way to the internet.
  peeso itself can still reach it, for downloads and the lookups you turn on.
- **Requests nobody typed:** chat titles, summaries, LibreChat's own memory and activity labels.
  One message sent is one request to peeso. So every chat is called "New Chat" until you rename
  it. If a request for a title arrives all the same, peeso answers with a fixed title and touches
  nothing. Count the requests in `peeso/config/accounts.json.api.log`; it never holds what was said.
- LibreChat logs an error about its scheduler at each start. Scheduled chats are off, so it means
  nothing here.

`PEESO_API_SOURCE_LINE` in `compose.yaml` says when a reply ends with "Source: …". `when-needed` shows it when
the fact was read online, when the answer is unsure, and when sources disagree; `always` shows it under every
fact (this was `on`); `never` leaves it out (this was `off`). Small talk, what you told peeso yourself, crisis
replies and "I don't know" never get one. Asking "source?" always works, and "what sources do you use?" lists
every dataset with its licence.

## Move your `chat` memory into your new account

What plain `chat` remembers is not in your new account yet. This copies it; the original stays, and
a backup is made first. It assumes the account is called `alex`.

```bash
docker compose stop peeso
sudo cp -a peeso/users "peeso/users-backup-$(date +%F)"

# Only if alex has already used peeso: set that memory aside. The two can't be merged.
[ -e peeso/users/alex ] && sudo mv peeso/users/alex peeso/users/alex-before-move

sudo cp -a peeso/users/default peeso/users/alex
docker compose start peeso
docker compose exec -e PEESO_USER=alex peeso peeso-entrypoint.sh memory list
```

- `peeso/users/default` is where `chat` in the container keeps its memory. If you ran `chat`
  without Docker, make the folder `peeso/users/alex` and copy `personal.hdc` and **every file whose
  name starts with `personal.hdc.`** into it, then `sudo chown -R 10001:10001 peeso/users/alex`.
- To go on using `chat` with the same memory, add `-e PEESO_USER=alex` as in the last line.
  Without it, `chat` still uses the old copy, and the two drift apart.
- When you're sure all is well, the old copy and the backup are yours to delete. Until then, what
  you make peeso forget is still in them.

## When a reply is bad

Type "report this" as the next message, with a note if you like: "report this: it got the date wrong".
peeso saves the last 10 messages and how it came to that reply in `peeso/users/<account>/reports/`, on this
machine only, for 30 days (`PEESO_REPORT_DAYS`). "Report this whole chat" saves all that LibreChat sends.
"Show my reports" and "delete report 7f3a" work in any chat. To read one:

```bash
docker compose exec -e PEESO_USER=alex peeso peeso-entrypoint.sh report show 7f3a   # asks for alex's API key
```

Passwords and keys are taken out by fixed rules that can miss some, so read a report before you pass it on.

## "Forget" and LibreChat's history

"Forget that …" removes a fact from peeso's memory. **It doesn't remove your messages from
LibreChat:** the chat in which you said it, and the one in which you asked to forget it, still show
it. To remove it there too:

- **One chat:** open the list of chats, tap **…** beside it, then **Delete**.
- **All chats:** your picture, **Settings**, then the data controls, **Delete all chats**.
- **Archived chats** are listed under your picture, and have to be deleted there.
- **Not kept in the first place:** start a **Temporary Chat**. LibreChat deletes it by itself
  a day after (`TEMP_CHAT_RETENTION_HOURS` in `compose.yaml`), not at once.

Backups made before that still hold it.

## LibreChat's history is outside peesoML's privacy rules

LibreChat keeps every message and answer in its own database (MongoDB, the Docker volume
`peeso-librechat_chats`). **The chats are not encrypted.** Whoever can run Docker on this machine or
read its disk can read everyone's chats, messages about a crisis included. peesoML's rules, such as
no chats on disk and none in the logs, don't reach that far. Keep Docker's data on an encrypted
disk. The peeso keys people enter are stored encrypted with `CREDS_KEY` from `.env`.

## Back up LibreChat's chats

peeso's own memory is backed up separately, with a pause: see [Backups](../../README.md#backups), and run its script
in the folder `PEESO_DATA` names. That pause doesn't cover LibreChat. Never copy the files of its database while it runs.

**Back it up** while it runs (the file is readable by anyone who has it, so keep it somewhere encrypted):

```bash
docker compose exec -T mongodb sh -c 'mongodump --quiet -u "$MONGO_INITDB_ROOT_USERNAME" \
  -p "$MONGO_INITDB_ROOT_PASSWORD" --authenticationDatabase admin --db LibreChat --archive --gzip' \
  > librechat-chats.gz
```

A chat that is written to at that moment may miss its last messages. For an exact copy, first run
`docker compose stop librechat` and afterwards `docker compose start librechat`; `mongodb` has to go on running for
`mongodump`. Check that the command succeeded (`echo $?` says 0) and that the file isn't empty.

Keep `.env` with it: without `CREDS_KEY` and `CREDS_IV` everyone has to enter their key again.

**Put it back** (this replaces what is there now):

```bash
docker compose exec -T mongodb sh -c 'mongorestore --quiet --drop -u "$MONGO_INITDB_ROOT_USERNAME" \
  -p "$MONGO_INITDB_ROOT_PASSWORD" --authenticationDatabase admin --archive --gzip' \
  < librechat-chats.gz
```

**Clear it all,** accounts and chats of everybody, for good. peeso's own memory stays:

```bash
docker compose down
docker volume rm peeso-librechat_chats peeso-librechat_chats-config
```

## Updates

LibreChat and MongoDB are pinned to an exact version and checksum in `compose.yaml`, so they change
only when you change them. Before you do: make a backup, read LibreChat's release notes, and check
that nothing new calls the model or the internet by itself. `librechat.yaml` is written for
LibreChat 0.8.9. Don't skip a major version of MongoDB.
