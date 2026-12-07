import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { TicketStatus } from "../api/storefront";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { participant, renderApp, stubBackend } from "../test/app";

const LIST = "GET /api/storefront/tickets";

function ticket(code: string, status: TicketStatus, name = "Show da Banda X") {
  return {
    id: `tkt_${code.toLowerCase()}`,
    code,
    status,
    createdAt: "2026-12-07T15:04:05-03:00",
    event: {
      id: "evt_aaaaaaaaaa",
      name,
      startsAt: "2030-12-05T21:00:00-03:00",
      venue: "Bar do Centro",
    },
  };
}

function answer(items: unknown[]) {
  return { status: 200, body: { items } };
}

function row(code: string): HTMLElement {
  return screen.getByText(code).closest("tr") as HTMLElement;
}

describe("MyTicketsPage", () => {
  it("lists tickets with event, date, label and code, in the order of the answer", async () => {
    stubBackend({
      user: participant,
      answers: {
        [LIST]: answer([ticket("K7Q2M9XA", "confirmed"), ticket("PVXGZDHD", "pending", "Meetup")]),
      },
    });

    renderApp("/my-tickets");

    await screen.findByText("K7Q2M9XA");
    const first = row("K7Q2M9XA");
    expect(within(first).getByText("Show da Banda X")).toBeInTheDocument();
    expect(within(first).getByText("05/12/2030 21:00")).toBeInTheDocument();
    expect(within(first).getByText("confirmado")).toBeInTheDocument();
    const second = row("PVXGZDHD");
    expect(within(second).getByText("Meetup")).toBeInTheDocument();
    expect(within(second).getByText("pendente")).toBeInTheDocument();
    const codes = screen
      .getAllByRole("row")
      .slice(1)
      .map((r) => within(r).getAllByRole("cell")[3]);
    expect(codes.map((cell) => cell?.textContent)).toEqual(["K7Q2M9XA", "PVXGZDHD"]);
  });

  it("shows the five labels and no API value", async () => {
    stubBackend({
      user: participant,
      answers: {
        [LIST]: answer([
          ticket("AAAAAAA2", "pending"),
          ticket("AAAAAAA3", "confirmed"),
          ticket("AAAAAAA4", "declined"),
          ticket("AAAAAAA5", "cancelled"),
          ticket("AAAAAAA6", "refunded"),
        ]),
      },
    });

    renderApp("/my-tickets");

    await screen.findByText("AAAAAAA2");
    expect(within(row("AAAAAAA2")).getByText("pendente")).toBeInTheDocument();
    expect(within(row("AAAAAAA3")).getByText("confirmado")).toBeInTheDocument();
    expect(within(row("AAAAAAA4")).getByText("recusado")).toBeInTheDocument();
    expect(within(row("AAAAAAA5")).getByText("cancelado")).toBeInTheDocument();
    expect(within(row("AAAAAAA6")).getByText("estornado")).toBeInTheDocument();
    for (const value of ["pending", "confirmed", "declined", "cancelled", "refunded"]) {
      expect(screen.queryByText(value)).not.toBeInTheDocument();
    }
  });

  it("shows the banner once and clears the navigation state", async () => {
    stubBackend({
      user: participant,
      answers: { [LIST]: answer([ticket("K7Q2M9XA", "pending")]) },
    });

    const { router } = renderApp("/my-tickets", { banner: "purchased" });

    expect(await screen.findByRole("status")).toHaveTextContent(
      "Compra recebida — aguardando confirmação do pagamento",
    );
    await waitFor(() => expect(router.state.location.state).toBeNull());
    expect(screen.getByRole("status")).toBeInTheDocument();
    expect(await screen.findByText("K7Q2M9XA")).toBeInTheDocument();
  });

  it("shows no banner on a plain visit", async () => {
    stubBackend({
      user: participant,
      answers: { [LIST]: answer([ticket("K7Q2M9XA", "pending")]) },
    });

    renderApp("/my-tickets");

    await screen.findByText("K7Q2M9XA");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("shows the empty state", async () => {
    stubBackend({ user: participant, answers: { [LIST]: answer([]) } });

    renderApp("/my-tickets");

    expect(await screen.findByText("Você ainda não tem ingressos")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("asks who is logged in again when the session expired", async () => {
    const fetchMock = stubBackend({
      user: participant,
      answers: { [LIST]: { status: 401, body: { error: "unauthorized" } } },
    });

    renderApp("/my-tickets");

    expect(await screen.findByRole("alert")).toHaveTextContent(UNEXPECTED_ERROR);
    // Once at startup, again because the answer was 401.
    await waitFor(() =>
      expect(
        fetchMock.mock.calls.filter(([path]) => path === "/api/auth/me").length,
      ).toBeGreaterThanOrEqual(2),
    );
  });
});
