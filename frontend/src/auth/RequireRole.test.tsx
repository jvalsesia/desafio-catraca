import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { organizer, participant, renderApp, stubBackend } from "../test/app";

describe("RequireRole", () => {
  it("redirects visitor to login with next", async () => {
    stubBackend();

    const { location } = renderApp("/my-tickets");

    expect(await screen.findByRole("heading", { name: "Entrar" })).toBeInTheDocument();
    expect(location()).toBe("/login?next=%2Fmy-tickets");
  });

  it.each([
    [participant, "/organizer/events", "Acesso restrito a organizadores", "Meus eventos"],
    [participant, "/organizer/events/evt_qualquer", "Acesso restrito a organizadores", "Meus eventos"],
    [participant, "/organizer", "Acesso restrito a organizadores", "Meus eventos"],
    [organizer, "/my-tickets", "Acesso restrito a participantes", "Meus ingressos"],
  ])("shows forbidden page for the wrong role (%#)", async (user, path, title, hidden) => {
    stubBackend({ user });

    const { location } = renderApp(path);

    expect(await screen.findByRole("heading", { name: title })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: hidden })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a vitrine" })).toHaveAttribute("href", "/");
    expect(location()).toBe(path);
  });

  it.each([
    [organizer, "/organizer/events", "Meus eventos", "Você ainda não criou eventos"],
    [participant, "/my-tickets", "Meus ingressos", "Você ainda não tem ingressos"],
  ])("renders the page for the right role (%#)", async (user, path, title, empty) => {
    stubBackend({
      user,
      answers: {
        "GET /api/organizer/events?page=1&pageSize=100": {
          status: 200,
          body: { items: [], page: 1, pageSize: 100, total: 0 },
        },
        "GET /api/storefront/tickets": { status: 200, body: { items: [] } },
      },
    });

    renderApp(path);

    expect(await screen.findByRole("heading", { name: title })).toBeInTheDocument();
    expect(await screen.findByText(empty)).toBeInTheDocument();
  });

  it("sends an expired session to login", async () => {
    // Loaded as logged in; the backend has forgotten the session since.
    let asked = 0;
    const fetchMock = stubBackend({ user: participant });
    const answerAsLoggedIn = fetchMock.getMockImplementation();
    fetchMock.mockImplementation((path, init) => {
      asked += 1;
      return asked === 1 && answerAsLoggedIn
        ? answerAsLoggedIn(path, init)
        : Promise.resolve(new Response('{"error":"unauthorized"}', { status: 401 }));
    });

    const { location } = renderApp("/my-tickets");

    expect(await screen.findByRole("heading", { name: "Entrar" })).toBeInTheDocument();
    expect(location()).toBe("/login?next=%2Fmy-tickets");
  });
});
