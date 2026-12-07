import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { renderApp, stubBackend } from "./test/app";

beforeEach(() => {
  stubBackend({ answers: { "GET /api/storefront/events": { status: 200, body: { items: [] } } } });
});

describe("App routes", () => {
  it("renders layout header and the storefront at /", async () => {
    renderApp("/");

    expect(screen.getByRole("link", { name: "Catraca" })).toHaveAttribute("href", "/");
    expect(screen.getByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
    expect(await screen.findByText("Nenhum evento à venda no momento")).toBeInTheDocument();
  });

  it("registers the event page at /events/:eventId", async () => {
    stubBackend({
      answers: {
        "GET /api/storefront/events/evt_zzzzzzzzzz": {
          status: 404,
          body: { error: "event_not_available" },
        },
      },
    });

    renderApp("/events/evt_zzzzzzzzzz");

    expect(
      await screen.findByRole("heading", { name: "Evento não disponível" }),
    ).toBeInTheDocument();
  });

  it("renders not-found page on unknown route", () => {
    renderApp("/rota-inexistente");

    expect(screen.getByText("Página não encontrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a vitrine" })).toHaveAttribute(
      "href",
      "/",
    );
  });

  it("navigates back to the storefront from the not-found page", async () => {
    const { router } = renderApp("/rota-inexistente");

    await userEvent.click(screen.getByRole("link", { name: "Voltar para a vitrine" }));

    expect(router.state.location.pathname).toBe("/");
    expect(await screen.findByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
  });
});
