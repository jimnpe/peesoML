# PLAN: package tracking

Status: coming soon. It isn't built until the tools and connectors plan reaches Stage 4 (connectors with manifests), because this uses that system.

## Why it's separate

No free, open package tracker covers every carrier. It needs either an account with each carrier or a commercial aggregator, which usually has a limited free tier. So it needs setup the user has to do, and may cost money.

## Options

- **Aggregator (simplest for users):** one API key covers hundreds of carriers. Examples are AfterShip and 17TRACK. Check each one's current pricing, free tier and terms before supporting it.
- **Carrier APIs:** UPS, FedEx and USPS each offer their own API, which needs a developer account with each carrier. This is cheaper, but more setup.

## How it works

- **Setup card in the app and CLI:** which service, a link to sign up, where to paste the key, and what it costs. The key is stored encrypted. It's off until a key is added.
- **Adding a package:** "track 1Z999…" or paste a tracking number. It recognises the carrier from the number's format where possible, and asks if unsure.
- **Updates:** it checks for updates on a polite schedule (for example every few hours, and more often on delivery day), within the service's rate limits. It answers "where's my package?" and can notify on delivery or problems.
- **Privacy:** tracking numbers and delivery addresses are personal data. They stay local, are sent only to the chosen service, are visible and deletable in `peeso memory`, and are removed automatically a set time after delivery.
- **Audit:** every lookup is in the audit trail.

## Before building

- Check the terms, pricing and free tiers of the aggregators and carrier APIs at the time, and log the choice in DECISIONS.md.
- Tests use recorded responses only.
