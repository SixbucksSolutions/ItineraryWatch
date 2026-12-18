import { describe, expect, it } from "vitest";

import { clerkAnswer, fakeClient, fakeToken } from "./measure-clerk.ts";
import type { FakeAnswer, FakeRequest } from "./measure-fakes.ts";

const APP = "http://127.0.0.1:41000";
const CLERK = "https://clerk.example.com";
const NOW = 1_800_000_000;
const SESSION = "sess_madeup00000000000000000001";

function request(method: string, pathname: string, origin = APP): FakeRequest {
  return { method, origin: CLERK, pathname, query: {}, headers: { origin } };
}

function given(answer: FakeAnswer | undefined): FakeAnswer {
  if (answer === undefined) {
    throw new Error("The fakes gave no answer.");
  }
  return answer;
}

function jsonOf(text: string): unknown {
  const value: unknown = JSON.parse(text);
  return value;
}

describe("fakeToken", () => {
  it("is three segments, the first two JSON, that expires in a day and is not signed", () => {
    const [header, claims, signature] = fakeToken(NOW, CLERK, APP).split(".");
    expect(jsonOf(Buffer.from(header ?? "", "base64url").toString())).toMatchObject({
      alg: "RS256",
    });
    expect(jsonOf(Buffer.from(claims ?? "", "base64url").toString())).toMatchObject({
      iss: CLERK,
      azp: APP,
      exp: NOW + 86_400,
      admin: true,
      sts: "active",
    });
    expect(Buffer.from(signature ?? "", "base64url").toString()).toBe("not-a-signature");
  });
});

describe("fakeClient", () => {
  // Client.Client's and Client.Session's `required` lists, from the Frontend API reference.
  const CLIENT_KEYS = [
    "object",
    "id",
    "sessions",
    "sign_in",
    "sign_up",
    "last_active_session_id",
    "last_authentication_strategy",
    "cookie_expires_at",
    "captcha_bypass",
    "created_at",
    "updated_at",
  ];
  const SESSION_KEYS = [
    "id",
    "object",
    "status",
    "expire_at",
    "abandon_at",
    "last_active_at",
    "last_active_organization_id",
    "public_user_data",
    "factor_verification_age",
    "created_at",
    "updated_at",
  ];

  it("holds every field the Frontend API's reference requires of a client and a session", () => {
    const wrapper = fakeClient(NOW, CLERK, APP);
    expect(wrapper).toSatisfy((value: { readonly response: Readonly<Record<string, unknown>> }) =>
      CLIENT_KEYS.every((key) => key in value.response),
    );
    expect(wrapper).toMatchObject({
      response: { last_active_session_id: SESSION, sessions: [{ id: SESSION, status: "active" }] },
    });
    expect(wrapper).toSatisfy(
      (value: { readonly response: { readonly sessions: readonly Readonly<object>[] } }) =>
        value.response.sessions.every((one) => SESSION_KEYS.every((key) => key in one)),
    );
  });
});

describe("clerkAnswer", () => {
  it("answers the environment, the client and a token refresh, with credentialed CORS", () => {
    const environment = given(clerkAnswer(request("GET", "/v1/environment"), NOW, APP));
    expect(environment.status).toBe(200);
    expect(environment.headers).toMatchObject({
      "access-control-allow-origin": APP,
      "access-control-allow-credentials": "true",
    });
    expect(given(clerkAnswer(request("GET", "/v1/client"), NOW, APP)).status).toBe(200);
    const token = given(
      clerkAnswer(request("POST", `/v1/client/sessions/${SESSION}/tokens`), NOW, APP),
    );
    expect(jsonOf(token.body)).toMatchObject({ object: "token" });
  });

  it("answers a preflight with what it asks", () => {
    const preflight: FakeRequest = {
      ...request("OPTIONS", "/v1/client"),
      headers: {
        origin: APP,
        "access-control-request-method": "POST",
        "access-control-request-headers": "content-type",
      },
    };
    expect(given(clerkAnswer(preflight, NOW, APP)).headers).toMatchObject({
      "access-control-allow-methods": "POST",
      "access-control-allow-headers": "content-type",
    });
  });

  it("answers no request it does not know", () => {
    expect(clerkAnswer(request("POST", "/v1/client/sign_ins"), NOW, APP)).toBeUndefined();
    expect(clerkAnswer(request("GET", "/v1/me"), NOW, APP)).toBeUndefined();
  });
});
