# Changelog

## [0.8.3](https://github.com/jimnpe/peesoML/compare/v0.8.2...v0.8.3) (2027-01-02)


### Bug Fixes

* catch most hints of abuse, and miss fewer plain disclosures ([#79](https://github.com/jimnpe/peesoML/issues/79)) ([465bc95](https://github.com/jimnpe/peesoML/commit/465bc95e2c7a0cb91bbecb0d29c6f6671be7c103))

## [0.8.2](https://github.com/jimnpe/peesoML/compare/v0.8.1...v0.8.2) (2026-12-31)


### Features

* name the source only when it is needed, and list all sources with their licences ([#62](https://github.com/jimnpe/peesoML/issues/62)) ([fa43a55](https://github.com/jimnpe/peesoML/commit/fa43a55fffecf2aef271ef835da72cac4723b8cc))


### Bug Fixes

* about a third of the abuse test messages are still missed, most of them hints; peeso is no replacement for a person ([#76](https://github.com/jimnpe/peesoML/issues/76)) ([556d63c](https://github.com/jimnpe/peesoML/commit/556d63c609306c3d516cd12edb2c36a15eb5a542))
* abuse, crime, history and health are not adult content ([#75](https://github.com/jimnpe/peesoML/issues/75)) ([9454c53](https://github.com/jimnpe/peesoML/commit/9454c53d096fa1b33cb266b810e4ea4e66e38740))
* answer "what is X?" with a definition, never a link between concepts ([#71](https://github.com/jimnpe/peesoML/issues/71)) ([5708e4e](https://github.com/jimnpe/peesoML/commit/5708e4ecd070d579de3c7922f1380707d9c9d517))
* answer disclosures of abuse and trafficking with help that fits ([#76](https://github.com/jimnpe/peesoML/issues/76)) ([556d63c](https://github.com/jimnpe/peesoML/commit/556d63c609306c3d516cd12edb2c36a15eb5a542))
* give the helpline for mistyped crisis phrases ([#70](https://github.com/jimnpe/peesoML/issues/70)) ([8dbc480](https://github.com/jimnpe/peesoML/commit/8dbc480f1430140e3c7695ec3d7f463e2edd719a))
* keep the subject of a chat, say what isn't known, and send only a name to a look-up ([#67](https://github.com/jimnpe/peesoML/issues/67)) ([a02d5fb](https://github.com/jimnpe/peesoML/commit/a02d5fb6a2d55b9a5fb2f68764429d508c672d4b))
* keep the subject of a follow-up, and look up X in "what cars does X make?" ([#72](https://github.com/jimnpe/peesoML/issues/72)) ([8274b22](https://github.com/jimnpe/peesoML/commit/8274b22e5bad5b960684c6eeed187785d6dd605f))
* read and list abbreviations (DHCP, NTFS, IPv6) ([#68](https://github.com/jimnpe/peesoML/issues/68)) ([b3a20e9](https://github.com/jimnpe/peesoML/commit/b3a20e947125d2e0d79093817b4da5dfe09f9825))
* widen the adult-content list by kind and pass over withheld meanings ([#74](https://github.com/jimnpe/peesoML/issues/74)) ([293d558](https://github.com/jimnpe/peesoML/commit/293d5581eefedde7041611b86502404c134ce691))
* withhold definitions the source files as sexual where adult content is off ([#73](https://github.com/jimnpe/peesoML/issues/73)) ([34d1502](https://github.com/jimnpe/peesoML/commit/34d150253aadc64761a456fadde2ed1b904f927a))

## [0.8.1](https://github.com/jimnpe/peesoML/compare/v0.8.0...v0.8.1) (2026-12-28)


### Bug Fixes

* build world.almanac in the container, and name the file in errors ([#64](https://github.com/jimnpe/peesoML/issues/64)) ([fd0a8ee](https://github.com/jimnpe/peesoML/commit/fd0a8ee3842fe0134d11f9e5a454a839821f9049))

## [0.8.0](https://github.com/jimnpe/peesoML/compare/v0.7.1...v0.8.0) (2026-12-28)


### Features

* read Wikipedia infoboxes with their labels, and stop telling Wikidata authors and former capitals ([#56](https://github.com/jimnpe/peesoML/issues/56)) ([d241410](https://github.com/jimnpe/peesoML/commit/d241410abee660f33638570a3466bab46d2ca941))


### Bug Fixes

* give the helpline for a crisis inside any command ([#60](https://github.com/jimnpe/peesoML/issues/60)) ([5eab404](https://github.com/jimnpe/peesoML/commit/5eab40479a340046eb898d28c1174742c298006a))

## [0.7.1](https://github.com/jimnpe/peesoML/compare/v0.7.0...v0.7.1) (2026-12-28)


### Bug Fixes

* stop telling Wikidata facts that failed the check against Wikipedia ([#54](https://github.com/jimnpe/peesoML/issues/54)) ([ef55403](https://github.com/jimnpe/peesoML/commit/ef55403218a2964c8502d6372ff425ff148367f1))

## [0.7.0](https://github.com/jimnpe/peesoML/compare/v0.6.0...v0.7.0) (2026-12-28)


### ⚠ BREAKING CHANGES

* "When was X founded?" is answered only from a page that peeso reads or from what the person told it.

### Features

* research look-ups that read pages, ask which name is meant, and wait when a site is busy ([#49](https://github.com/jimnpe/peesoML/issues/49)) ([5ed657e](https://github.com/jimnpe/peesoML/commit/5ed657e4e38133e434f8029445852800d9ffe735))


### Bug Fixes

* stop telling founding dates from Wikidata ([#53](https://github.com/jimnpe/peesoML/issues/53)) ([b4f1d03](https://github.com/jimnpe/peesoML/commit/b4f1d036093a2eab3ac415877ac357953984580e))

## [0.6.0](https://github.com/jimnpe/peesoML/compare/v0.5.0...v0.6.0) (2026-12-26)


### Features

* pause and flush for backups, with a tested restore ([#48](https://github.com/jimnpe/peesoML/issues/48)) ([1bd5532](https://github.com/jimnpe/peesoML/commit/1bd553278a5298ef0c82b0afae8253897791fc45))

## [0.5.0](https://github.com/jimnpe/peesoML/compare/v0.4.0...v0.5.0) (2026-12-24)


### Features

* follow-ups in taken-up chats, and "report this" for bad replies ([c535a9b](https://github.com/jimnpe/peesoML/commit/c535a9bc630c29e2fcba0e5514bf6b27f5dfa997))
* follow-ups in taken-up chats, and "report this" for bad replies ([b1bbc73](https://github.com/jimnpe/peesoML/commit/b1bbc73c37d2e26af9156db6c799123ce715306c))

## [0.4.0](https://github.com/jimnpe/peesoML/compare/v0.3.0...v0.4.0) (2026-12-24)


### Features

* everyday talk, holidays, capital wording, PEESO_SEARCH and PEESO_THINK ([#41](https://github.com/jimnpe/peesoML/issues/41)) ([6d54aec](https://github.com/jimnpe/peesoML/commit/6d54aec84dc4a6e67eb62cb155de48a98adb8441))
* honest replies to requests, questions back when something is missing, no garbled yes/no ([#42](https://github.com/jimnpe/peesoML/issues/42)) ([c8c5b05](https://github.com/jimnpe/peesoML/commit/c8c5b05f31e366ce9c22428bd3f792549b896cf4))

## [0.3.0](https://github.com/jimnpe/peesoML/compare/v0.2.1...v0.3.0) (2026-12-24)


### ⚠ BREAKING CHANGES

* the planned chat flag and environment variable are now --converse and PEESO_CONVERSE.

### Features

* a dictionary for what words mean, and a coverage report ([#35](https://github.com/jimnpe/peesoML/issues/35)) ([a8ca9d8](https://github.com/jimnpe/peesoML/commit/a8ca9d80c209ba7c246608ce8e9dbdb3afcd0297))
* check every reply against a hashed slur list before it is shown ([#22](https://github.com/jimnpe/peesoML/issues/22)) ([a94be74](https://github.com/jimnpe/peesoML/commit/a94be748240dc775d133facb5897b8e937f0c185))
* conversational engine (off by default) ([#29](https://github.com/jimnpe/peesoML/issues/29)) ([ce075c1](https://github.com/jimnpe/peesoML/commit/ce075c18c661cd06f250c6624c6457081e1f5263))
* dates, places, counts and makers from Wikidata ([#36](https://github.com/jimnpe/peesoML/issues/36)) ([8b4df8c](https://github.com/jimnpe/peesoML/commit/8b4df8cbc9bbb3d76bd34e7304a1dbfb849085ca))
* doubt fewer right answers when sources conflict ([#34](https://github.com/jimnpe/peesoML/issues/34)) ([f423feb](https://github.com/jimnpe/peesoML/commit/f423feb3f5d2aba87562af2c1e5875bbffa7b6ee))
* fairness check on knowledge (Part 1 of the brain-like learning plan) ([47148f7](https://github.com/jimnpe/peesoML/commit/47148f7c83061635a0493a7bed3d4751014b95e7))
* fairness check on knowledge (usage labels, group stereotypes, flags, paired tests) ([b0e2caa](https://github.com/jimnpe/peesoML/commit/b0e2caa407d93f8a86585d672bce2c0b0b48843d))
* give the local crisis line to someone in danger ([#27](https://github.com/jimnpe/peesoML/issues/27)) ([2e94819](https://github.com/jimnpe/peesoML/commit/2e94819a570afafcdf84b9dd771f25cb2a870b6e))
* LibreChat setup with one key per person and a visible source line ([#38](https://github.com/jimnpe/peesoML/issues/38)) ([c779432](https://github.com/jimnpe/peesoML/commit/c779432adc1924d33384eb677bd48bdd77e49fb8))
* OpenAI-compatible API for the home network (`peeso-cli serve --api`) ([#37](https://github.com/jimnpe/peesoML/issues/37)) ([0ac34a2](https://github.com/jimnpe/peesoML/commit/0ac34a29e99201e03becec0260dea9e3f53cb285))
* reply candidates and question tests from open conversation data ([#31](https://github.com/jimnpe/peesoML/issues/31)) ([969021a](https://github.com/jimnpe/peesoML/commit/969021a758e30560eb0381acb15ce5884e9a74f7))
* understand more wordings, and ask "did you mean …?" when unsure ([#28](https://github.com/jimnpe/peesoML/issues/28)) ([9ddb5a6](https://github.com/jimnpe/peesoML/commit/9ddb5a631a2c266e032c31ced9eed46585356a5e))
* understand other wordings, small talk and follow-ups ([#26](https://github.com/jimnpe/peesoML/issues/26)) ([f177515](https://github.com/jimnpe/peesoML/commit/f177515d7fc5c7f7324f6657a94e6de0277f8a91))
* weigh facts that contradict each other, and add 52 chosen short replies ([#32](https://github.com/jimnpe/peesoML/issues/32)) ([cb353db](https://github.com/jimnpe/peesoML/commit/cb353db97be972888713e63a9565220bd2b08295))

## [0.2.1](https://github.com/jimnpe/peesoML/compare/v0.2.0...v0.2.1) (2026-12-20)


### Bug Fixes

* **docker:** lock the shared cargo registry cache so parallel arch builds do not race ([#8](https://github.com/jimnpe/peesoML/issues/8)) ([0e6252d](https://github.com/jimnpe/peesoML/commit/0e6252d3d7e8d651eba70e4a05ecd944fcff9b2c))

## [0.2.0](https://github.com/jimnpe/peesoML/compare/v0.1.0...v0.2.0) (2026-12-20)


### Features

* **cli:** peeso-cli audit for updates and rollbacks; chat answers without ConceptNet when other sources are named ([9f6941d](https://github.com/jimnpe/peesoML/commit/9f6941d481500f8adc15e614876f7138f0143e06))
* **deploy:** NAS compose, updater with automatic rollback, manual rollback, tests ([992bf58](https://github.com/jimnpe/peesoML/commit/992bf5851572761df986ee926eab79d7be38d041))
* **docker:** multi-arch image with first-run base, health check and smartctl ([ab2adfc](https://github.com/jimnpe/peesoML/commit/ab2adfc7b1f2539c58bfc33832e489aa47fe7a47))
* releases with release-please, multi-arch GHCR image, NAS auto-update with rollback ([73ddf09](https://github.com/jimnpe/peesoML/commit/73ddf097703fc050ce9b107d2d88f9112ee5db72))
* releases with release-please, multi-arch GHCR image, NAS auto-update with rollback ([#6](https://github.com/jimnpe/peesoML/issues/6)) ([73ddf09](https://github.com/jimnpe/peesoML/commit/73ddf097703fc050ce9b107d2d88f9112ee5db72))
