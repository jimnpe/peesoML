# Terms of use

## Adults only

Adults only. peesoML is for people aged 18 and over. By setting it up or creating an account, you confirm you are 18 or older. Adults who install or use peesoML are responsible for making sure children can't use it, hear its responses or see its output. That includes placing speakers and screens where children won't hear or see them, and keeping accounts and devices protected with passwords or passkeys. peesoML does not verify ages and is not designed or tested for children.

## Where this clause is shown

The text above is kept word for word in [`data/terms/adults-only.txt`](data/terms/adults-only.txt), and every place below shows it from that file, so it can't drift.

- **This file and the [README](README.md).**
- **The first-time setup screen.** The clause is shown in full with a tick box ("I am 18 or older and I accept this") that is not ticked in advance. Setup can't continue until it is ticked. The tick goes in the audit trail with the date and time, the account that ticked it, the clause version (the SHA-256 of the clause file) and who confirmed it ("self", or the admin for a household account), and nothing else. Command: `peeso-cli setup --accept-adults-only`.
- **Account creation.** Every new account shows the clause and needs the 18+ confirmation before it is created: self-confirmed by the person, or confirmed by the admin for a household account. It is logged the same way. Command: `peeso-cli account create <name> --confirm-18` (self) or `--confirmed-by <admin>`. There are no age bands and no accounts for minors.
- **Voice-device setup.** A short version is spoken and shown when a voice device is set up (`peeso-cli device add <name> --confirm-18 [--shared]`, logged the same way), from [`data/terms/adults-only-short.txt`](data/terms/adults-only-short.txt):

  > Adults only. peesoML is for people aged 18 and over. By setting up this device, you confirm you are 18 or older, and that you'll keep it where children can't use it or hear it.

## Shared voice devices

Speakers and other voice devices in common rooms stay at the `general` content level by default, whatever the signed-in account allows. Only the admin can change that, per device, and the change is logged. This clause does not replace that default: both apply.
