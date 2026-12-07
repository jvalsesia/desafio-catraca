import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, apiGet, apiPost } from "./client";

function stubFetch(status: number, body: string) {
  const fetchMock = vi.fn().mockResolvedValue(new Response(body, { status }));
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("api client", () => {
  it("apiGet returns the parsed JSON body on success", async () => {
    const fetchMock = stubFetch(200, '{"status":"ok"}');

    await expect(apiGet<{ status: string }>("/health")).resolves.toEqual({ status: "ok" });
    expect(fetchMock).toHaveBeenCalledWith(
      "/health",
      expect.objectContaining({ method: "GET", credentials: "same-origin" }),
    );
  });

  it("apiGet throws ApiError with status and code", async () => {
    stubFetch(404, '{"error":"not_found"}');

    const error = await apiGet("/api/nope").catch((e: unknown) => e);

    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(404);
    expect((error as ApiError).code).toBe("not_found");
  });

  it("apiPost exposes the field codes of a validation failure", async () => {
    stubFetch(422, '{"error":"validation_failed","fields":{"email":"invalid_email"}}');

    const error = await apiPost("/api/auth/signup", {}).catch((e: unknown) => e);

    expect((error as ApiError).code).toBe("validation_failed");
    expect((error as ApiError).fields).toEqual({ email: "invalid_email" });
  });

  it("ApiError carries numeric params", async () => {
    stubFetch(
      422,
      '{"error":"validation_failed","fields":{"capacity":"capacity_below_occupied"},"occupiedSeats":3}',
    );

    const error = await apiPost("/api/organizer/events/evt_x", {}).catch((e: unknown) => e);

    expect((error as ApiError).fields).toEqual({ capacity: "capacity_below_occupied" });
    expect((error as ApiError).params).toEqual({ occupiedSeats: 3 });
  });

  it("leaves params undefined when the body has no numeric member", async () => {
    stubFetch(422, '{"error":"validation_failed","fields":{"email":"invalid_email"},"note":"x"}');

    const error = await apiPost("/api/auth/signup", {}).catch((e: unknown) => e);

    expect((error as ApiError).params).toBeUndefined();
  });

  it("leaves fields undefined for other errors", async () => {
    stubFetch(409, '{"error":"email_taken"}');

    const error = await apiPost("/api/auth/signup", {}).catch((e: unknown) => e);

    expect((error as ApiError).fields).toBeUndefined();
  });

  it("falls back to http_<status> when the body has no error code", async () => {
    stubFetch(502, "<html>Bad Gateway</html>");

    const error = await apiGet("/api/x").catch((e: unknown) => e);

    expect((error as ApiError).status).toBe(502);
    expect((error as ApiError).code).toBe("http_502");
  });

  it("apiPost sends a JSON body", async () => {
    const fetchMock = stubFetch(201, '{"id":"1"}');

    await apiPost("/api/things", { name: "x" });

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/things",
      expect.objectContaining({
        method: "POST",
        body: '{"name":"x"}',
        headers: expect.objectContaining({ "Content-Type": "application/json" }),
      }),
    );
  });

  it("reports a network failure as ApiError network_error", async () => {
    vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new TypeError("offline")));

    const error = await apiGet("/health").catch((e: unknown) => e);

    expect((error as ApiError).status).toBe(0);
    expect((error as ApiError).code).toBe("network_error");
  });
});
