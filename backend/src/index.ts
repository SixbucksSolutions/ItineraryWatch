/**
 * The ItineraryWatch backend Worker.
 *
 * It answers one route for now: `GET /health`, which says the Worker is up.
 */

const JSON_HEADERS = { "content-type": "application/json" } as const;

/** The methods `/health` answers; HEAD is GET without a body. */
const HEALTH_METHODS = ["GET", "HEAD"] as const;

function json(body: unknown, status: number, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { ...JSON_HEADERS, ...headers },
  });
}

function isHealthMethod(method: string): method is (typeof HEALTH_METHODS)[number] {
  return (HEALTH_METHODS as readonly string[]).includes(method);
}

function handle(request: Request): Response {
  const { pathname } = new URL(request.url);

  if (pathname !== "/health") {
    return json({ error: "not_found" }, 404);
  }

  if (!isHealthMethod(request.method)) {
    return json({ error: "method_not_allowed" }, 405, { allow: HEALTH_METHODS.join(", ") });
  }

  return json({ status: "ok" }, 200);
}

export default {
  fetch(request) {
    return handle(request);
  },
} satisfies ExportedHandler<Env>;
