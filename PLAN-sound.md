# PLAN: sound

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md, DECISIONS.md and PLAN-tools-and-connectors.md (plugins, audit trail, licence gate).

## Rules

- **Senses and voice only.** Small CPU-friendly models, transformers included (as PRINCIPLES.md allows), each in its own removable plugin crate that talks to the core only through hypervectors. A model turns sound into words or labels, or finished words into sound. It never answers, adds facts or changes the wording. Check every model's architecture and licence before adopting it, and log it in THIRD_PARTY_NOTICES.md and DECISIONS.md.
- **Everything runs on the device.** Audio never leaves the machine.
- **No audio is kept by default.** It's processed and thrown away. Only text and labelled events (what, when, how sure) are stored, and they're visible and deletable in `peeso memory`.
- **Listening is obvious and in the user's control.** There's a clear indicator when the microphone is on, a mute command, and a wake word for speech. Everyone in the house is told it's listening. Every listening session is in the audit trail.
- **Honest labels.** Every sound label comes with a confidence. Below the threshold it says "not sure", or "sounds like glass or ceramic", never a guess stated as fact.
- **Budgets:** it must run on a Raspberry Pi-class machine. Report CPU, memory and latency for every stage.

## Stage 1: talking to it

- **Voice-device setup:** setting up a voice device speaks and shows the short adults-only clause from `data/terms/adults-only-short.txt` (full text in [TERMS.md](TERMS.md)).
- **Shared voice devices** (speakers in common rooms) stay at the `general` content level by default, whatever the signed-in account allows. Only the admin can change it, per device, and the change is logged. The adults-only clause doesn't replace this default.
- **Speech to text:** compare Vosk (Kaldi-based, offline, CPU) with a small Whisper model on the same recordings: word errors with accents and background noise, delay, CPU and memory. Check each model's own licence. Whisper can write words nobody said when it hears silence or noise, so also measure that, only pass it audio where speech was detected, and ask again when it's unsure.
- **Wake word:** keyword spotting with Vosk's grammar mode first. A small dedicated wake-word model can come later if needed.
- **Text to speech:** compare Piper with Kokoro on how natural they sound to listeners, delay, CPU and memory on the target machines. Use only voices whose licence and recording consent are documented, and check the licences of the text-to-phoneme parts too. The spoken words must match the written reply exactly. The tone follows confidence: slower and more careful when it's unsure.
- **Wiring:** speech goes in, through the existing answering path, and the answer is spoken back. Same honesty and credit rules. "Where did you learn that?" works by voice too.
- **Gate:** word error rate on a public, licence-checked test set (for example LibriSpeech test-clean), plus the 20 questions asked by voice. Report wake-word false triggers per hour of background noise.

## Stage 2: knowing what a sound is

- **Sound events:** YAMNet (a small MobileNet-style CNN trained on AudioSet's 521 sound classes). Check its licence and the AudioSet ontology's licence. It recognises everyday sounds like glass, a smoke alarm, a dog barking, running water or a doorbell.
- **Into the brain:** each detected event becomes a timestamped "observed" fact ("heard: glass breaking, 0.82, kitchen mic, 14:03"), linked to existing concepts so questions work: "did anything happen while I was out?"
- **Alerts:** smoke alarms, glass breaking and similar sounds can notify the phone. Alerts are configurable and always logged.
- **Gate:** accuracy on a held-out, licence-checked labelled set, reported per class, with a false-alarm rate on hours of ordinary household audio.

## Stage 3: materials and new sounds, learned the peesoML way

- **Embeddings into hypervectors:** YAMNet also outputs a compact embedding for every sound. Turn it into a sparse hypervector. This is the setting FlyHash was built for (a small, dense input expanded into a sparse code), so test FlyHash here against a plain random projection.
- **Prototypes:** each label (glass, metal, plastic, ceramic, wood, "the dishwasher", "my server fan") is a bundle of the hypervectors of its examples. A new sound is matched to the nearest prototypes, with a margin check.
- **Learning by being told:** the user can label a sound ("that was the dryer finishing"), and it becomes a new prototype from just a few examples. Taught labels are credited "told by user".
- **Labelled sound sources:** Freesound, FSD50K and similar, through the licence gate one clip at a time. Each clip's licence is recorded. Non-commercial (NC) and no-derivatives (ND) clips are blocked by the licence policy (CONTRIBUTING.md).
- **Gate:** few-shot accuracy (5 and 20 examples per label) on held-out clips of materials, against a nearest-neighbour baseline on raw embeddings.

## Stage 4: machine health by ear (the IT box)

- **The same approach as the Backblaze drives:** learn which sound patterns come before a fault, stored as "observed" facts with their counts and credit.
- **Public data first,** licence-checked before use: bearing fault datasets (for example Case Western Reserve University's bearing data) and machine sound datasets (for example MIMII and the DCASE anomaly-detection sets).
- **Test honestly:** hold out whole machines or recordings, then compare against simple baselines (overall loudness and a single frequency-band threshold). Report precision and recall per machine and per fault type.
- **Real machines:** learn what *normal* sounds like for the user's own fans, drives and pumps, then flag changes: "your server fan sounds different from its usual. Check it." It never says a part *will* fail.

## Stage 5: getting better by itself (with wonder)

- **Track confusion:** count which labels it mixes up (for example glass and ceramic) and how fast each one improves.
- **Practise where it's improving fastest:** find more licence-cleared labelled clips for those pairs, train on them, and keep the change only if held-out accuracy goes up.
- **Everything is logged and measured:** each round's sources, clips, before-and-after accuracy and what was kept. Nothing joins the trusted model without passing the held-out check.
- This uses the curiosity rules from part 2 of the reading plan (reward learning progress, not raw surprise) and waits for that layer to exist.

## Hardware notes

A USB microphone, or a small mic array for direction, on the home server or a Pi. Several mics in different rooms can each send events, not audio, to the home server over WireGuard, like the sensor swarm idea in IDEAS.md.
