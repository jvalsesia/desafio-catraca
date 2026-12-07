import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { renderApp, stubBackend } from "../test/app";

const LIST = "GET /api/storefront/events";

const later = {
  id: "evt_aaaaaaaaaa",
  name: "Show A",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  priceCents: 10000,
  availableSeats: 2,
};

const sooner = {
  id: "evt_bbbbbbbbbb",
  name: "Show B",
  startsAt: "2030-12-01T20:00:00-03:00",
  venue: "Teatro Municipal",
  priceCents: 15050,
  availableSeats: 0,
};

describe("StorefrontPage", () => {
  it("lists the cards", async () => {
    stubBackend({
      answers: { [LIST]: { status: 200, body: { items: [sooner, later] } } },
    });

    renderApp("/");

    const link = await screen.findByRole("link", { name: "Show A" });
    expect(link).toHaveAttribute("href", "/events/evt_aaaaaaaaaa");
    const card = link.closest("article") as HTMLElement;
    expect(within(card).getByText("05/12/2030 21:00")).toBeInTheDocument();
    expect(within(card).getByText("Bar do Centro")).toBeInTheDocument();
    expect(within(card).getByText("R$ 100,00")).toBeInTheDocument();
    expect(within(card).getByText("2 vagas disponíveis")).toBeInTheDocument();
    // The order of the answer is the order of the page.
    const names = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(names).toEqual(["Show B", "Show A"]);
  });

  it("shows Ingressos esgotados when no seat is left", async () => {
    stubBackend({
      answers: { [LIST]: { status: 200, body: { items: [sooner, later] } } },
    });

    renderApp("/");

    const card = (await screen.findByRole("link", { name: "Show B" })).closest(
      "article",
    ) as HTMLElement;
    expect(within(card).getByText("Ingressos esgotados")).toBeInTheDocument();
    expect(within(card).queryByText(/vagas disponíveis/)).not.toBeInTheDocument();
  });

  it("shows the empty state", async () => {
    stubBackend({ answers: { [LIST]: { status: 200, body: { items: [] } } } });

    renderApp("/");

    expect(await screen.findByText("Nenhum evento à venda no momento")).toBeInTheDocument();
  });

  it("does not claim an empty storefront before the answer", () => {
    stubBackend({ answers: { [LIST]: { status: 200, body: { items: [] } } } });

    renderApp("/");

    expect(screen.queryByText("Nenhum evento à venda no momento")).not.toBeInTheDocument();
  });

  it("shows the generic message when the list cannot be loaded", async () => {
    stubBackend({
      answers: { [LIST]: { status: 500, body: { error: "internal_error" } } },
    });

    renderApp("/");

    expect(await screen.findByRole("alert")).toHaveTextContent(UNEXPECTED_ERROR);
    expect(screen.queryByText("Nenhum evento à venda no momento")).not.toBeInTheDocument();
  });
});
