/**
 * Shared API client. Every feature calls the backend through these helpers so
 * errors surface uniformly as `ApiError { status, code }`, where `code` is the
 * snake_case value of the backend envelope `{"error":"<code>"}`. A validation
 * failure also carries `fields`, a field → code map. Numeric members next to
 * them (such as `occupiedSeats`) are kept as `params`.
 */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly fields: Readonly<Record<string, string>> | undefined;
  readonly params: Readonly<Record<string, number>> | undefined;

  constructor(
    status: number,
    code: string,
    fields?: Record<string, string>,
    params?: Record<string, number>,
  ) {
    super(`API request failed with ${status} ${code}`);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.fields = fields;
    this.params = params;
  }
}

type Method = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

async function parseJson(response: Response): Promise<unknown> {
  const text = await response.text();
  if (text === "") {
    return undefined;
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

function errorCode(body: unknown, status: number): string {
  if (typeof body === "object" && body !== null && "error" in body) {
    const code = (body as { error: unknown }).error;
    if (typeof code === "string" && code !== "") {
      return code;
    }
  }
  return `http_${status}`;
}

function errorFields(body: unknown): Record<string, string> | undefined {
  if (typeof body !== "object" || body === null || !("fields" in body)) {
    return undefined;
  }
  const { fields } = body as { fields: unknown };
  if (typeof fields !== "object" || fields === null) {
    return undefined;
  }
  const codes = Object.entries(fields).filter(
    (entry): entry is [string, string] => typeof entry[1] === "string",
  );
  return codes.length > 0 ? Object.fromEntries(codes) : undefined;
}

/** The numeric members of the envelope other than `error` and `fields`. */
function errorParams(body: unknown): Record<string, number> | undefined {
  if (typeof body !== "object" || body === null) {
    return undefined;
  }
  const numbers = Object.entries(body).filter(
    (entry): entry is [string, number] =>
      entry[0] !== "error" && entry[0] !== "fields" && typeof entry[1] === "number",
  );
  return numbers.length > 0 ? Object.fromEntries(numbers) : undefined;
}

async function request<T>(method: Method, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { Accept: "application/json" };
  const init: RequestInit = { method, headers, credentials: "same-origin" };
  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }

  let response: Response;
  try {
    response = await fetch(path, init);
  } catch {
    throw new ApiError(0, "network_error");
  }

  const payload = await parseJson(response);
  if (!response.ok) {
    throw new ApiError(
      response.status,
      errorCode(payload, response.status),
      errorFields(payload),
      errorParams(payload),
    );
  }
  return payload as T;
}

export function apiGet<T>(path: string): Promise<T> {
  return request<T>("GET", path);
}

export function apiPost<T>(path: string, body?: unknown): Promise<T> {
  return request<T>("POST", path, body);
}

export function apiPut<T>(path: string, body?: unknown): Promise<T> {
  return request<T>("PUT", path, body);
}

export function apiPatch<T>(path: string, body?: unknown): Promise<T> {
  return request<T>("PATCH", path, body);
}

export function apiDelete<T>(path: string): Promise<T> {
  return request<T>("DELETE", path);
}
