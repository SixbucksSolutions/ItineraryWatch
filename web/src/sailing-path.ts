// A sailing's history page's path, and the API's route for it (E0.8-T03, D124, D128).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **The ship's name MUST be encoded the same way everywhere a sailing's page is named** (D124):
//   every UTF-8 byte of it but RFC 3986's unreserved characters (`A`-`Z`, `a`-`z`, `0`-`9`, `-`,
//   `.`, `_`, `~`) as `%` and two uppercase hexadecimal digits. The summary's links are encoded so
//   (`summary::WebOrigin::sailing_url`), and so are the web app's own links and its calls to the
//   API. `encodeURIComponent` MUST NOT be used for it: it leaves `!`, `'`, `(`, `)` and `*` as they
//   are.
// - **The page decodes its path once**, in `router.ts`, and the API is sent the name encoded once
//   again, which API Gateway decodes once (D128).

/** RFC 3986's unreserved characters, which D124 leaves as they are. */
const UNRESERVED = /^[A-Za-z0-9\-._~]$/u;

/** `text` as one path segment, by D124's rule. */
export function encodeSegment(text: string): string {
  const parts: string[] = [];
  for (const byte of new TextEncoder().encode(text)) {
    const char = String.fromCodePoint(byte);
    parts.push(
      UNRESERVED.test(char) ? char : `%${byte.toString(16).toUpperCase().padStart(2, "0")}`,
    );
  }
  return parts.join("");
}

/** The path of the sailing of `line`'s `ship` on `date` (`YYYY-MM-DD`), on the web app or the API. */
export function sailingPath(line: string, ship: string, date: string): string {
  return `/sailings/${encodeSegment(line)}/${encodeSegment(ship)}/${encodeSegment(date)}`;
}
