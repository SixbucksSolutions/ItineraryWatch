# Clerk fixtures

RFC 2119 keywords; the capitals are load-bearing.

`public-key.pem` is Clerk's PEM public key for ItineraryWatch's production instance, exactly as
D114 in [docs/decisions.md](../../docs/decisions.md) holds it, with a newline after each line. It is
configuration, not a secret (D106). Two tests read it (E0.7-T04-S02):

- **`infra/tests/test_api.py`** checks that the stack sets it, byte for byte with its newlines, in
  the API function's `ITINERARYWATCH_CLERK_PUBLIC_KEY`, and that it is D114's key.
- **`crates/api-lambda/tests/sign_in/deadline.rs`** checks that the function's configuration and
  its token verifier accept it with the rest of the stack's Clerk settings.

**Its bytes MUST change only with D114's key**, when Clerk's key is rotated (D111), and no
formatter MAY be run over this folder.
