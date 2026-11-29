// The Worker's secrets. They are set in the Cloudflare dashboard, never in wrangler.jsonc (D3), so
// `wrangler types` does not see them and they are declared here.

interface Env {
  /** The key every probe request MUST carry (backend/src/probe/key.ts). Unset refuses them all. */
  readonly PROBE_KEY?: string;
}
