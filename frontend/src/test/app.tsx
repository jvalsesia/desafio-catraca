/** Renders the real route table behind a stubbed `/api/auth/*`. */
import { render } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { vi } from "vitest";
import { routes } from "../App";
import type { User } from "../api/auth";
import { AuthProvider } from "../auth/AuthContext";

export const participant: User = {
  id: "p-1",
  name: "Participante",
  email: "participante@catraca.dev",
  role: "participant",
};

export const organizer: User = {
  id: "o-1",
  name: "Organizador A",
  email: "organizador.a@catraca.dev",
  role: "organizer",
};

interface Answer {
  status: number;
  body?: unknown;
}

interface Backend {
  /** Who `GET /api/auth/me` answers; `null` is a visitor. */
  user?: User | null;
  /** Answers by `"METHOD /path"`. */
  answers?: Record<string, Answer>;
}

export function stubBackend({ user = null, answers = {} }: Backend = {}) {
  let current = user;
  const fetchMock = vi.fn((path: string, init?: RequestInit) => {
    const key = `${init?.method ?? "GET"} ${path}`;
    let answer = answers[key];
    if (key === "GET /api/auth/me") {
      answer ??= current
        ? { status: 200, body: { user: current } }
        : { status: 401, body: { error: "unauthorized" } };
    }
    if (key === "POST /api/auth/logout") {
      answer ??= { status: 204 };
    }
    if (!answer) {
      return Promise.reject(new TypeError(`unexpected request: ${key}`));
    }
    const body = answer.body as { user?: User } | undefined;
    if (answer.status < 300) {
      if (body?.user) {
        current = body.user;
      } else if (key === "POST /api/auth/logout") {
        current = null;
      }
    }
    const text = answer.body === undefined ? null : JSON.stringify(answer.body);
    return Promise.resolve(new Response(text, { status: answer.status }));
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

/** `state` is the navigation state of the first entry, as `navigate(..., { state })` sets it. */
export function renderApp(path: string, state?: unknown) {
  const router = createMemoryRouter(routes, {
    initialEntries: [state === undefined ? path : { pathname: path, state }],
  });
  render(
    <AuthProvider>
      <RouterProvider router={router} />
    </AuthProvider>,
  );
  const location = () => `${router.state.location.pathname}${router.state.location.search}`;
  return { router, location };
}
