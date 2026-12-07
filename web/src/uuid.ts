// A UUIDv4, as the service makes a sailing's id (E0.8-T06-S01, D140, D143).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **A sailing's id MUST be checked by this one pattern** everywhere the web app reads one: the
//   router's `/sailings/{id}`, and the readers of `GET /sailings/{id}` and `GET /sailings?watch=`.
// - **It is strict**: lowercase hexadecimal with hyphens, version 4, and RFC 9562's variant, whose
//   first nibble is `8`, `9`, `a` or `b`. An uppercase id, another version or another variant is
//   not one, as the API's one parser (D108) refuses it.

/** The pattern's source, with no anchors, for a pattern that holds it, such as the router's. */
export const UUID_V4_SOURCE = "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}";

const UUID_V4 = new RegExp(`^${UUID_V4_SOURCE}$`, "u");

/** Whether `value` is a UUIDv4, in lowercase with hyphens. */
export function isUuidV4(value: unknown): value is string {
  return typeof value === "string" && UUID_V4.test(value);
}
