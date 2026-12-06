# Clerk fixtures

RFC 2119 keywords; the capitals are load-bearing.

`public-key.pem` is Clerk's PEM public key for ItineraryWatch's production instance, exactly as
D114 in [docs/decisions.md](../../docs/decisions.md) holds it, with a newline after each line. It is
configuration, not a secret (D106). `settings.json` holds the rest of the stack's default Clerk
settings, its issuer, authorized parties and publishable key, as D114 and D106 give them; the one
party is the web app's origin alone since E0.8-T04-S01 (D139), when the API's page was removed. Two
tests read both (E0.7-T04-S02):

- **`infra/tests/test_api.py`** checks that the stack sets the key, byte for byte with its newlines,
  in the API function's `ITINERARYWATCH_CLERK_PUBLIC_KEY`, that it is D114's key, and that the
  stack's defaults set exactly `settings.json`'s values in the function's other Clerk variables.
- **`crates/api-lambda/tests/sign_in/deadline.rs`** checks that the function's configuration and
  its token verifier accept the key with `settings.json`'s settings, so it checks what the stack
  really sets, not a copy.

**The key's bytes MUST change only with D114's key**, when Clerk's key is rotated (D111), and
`settings.json` only with the stack's defaults. No formatter MAY be run over this folder.
