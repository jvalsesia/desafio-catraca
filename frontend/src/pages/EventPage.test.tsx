import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { StorefrontEvent } from "../api/storefront";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { organizer, participant, renderApp, stubBackend } from "../test/app";

const ID = "evt_aaaaaaaaaa";
const DETAIL = `GET /api/storefront/events/${ID}`;
const BUY = `POST /api/storefront/events/${ID}/tickets`;
const TICKETS = "GET /api/storefront/tickets";

const show: StorefrontEvent = {
  id: ID,
  name: "Show da Banda X",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  priceCents: 10000,
  availableSeats: 2,
};

function detail(event: StorefrontEvent = show) {
  return { status: 200, body: { event } };
}

const created = {
  status: 201,
  body: { ticketId: "tkt_aaaaaaaaaa", code: "K7Q2M9XA", status: "pending" },
};

const NO_TICKETS = { status: 200, body: { items: [] } };

function purchases(fetchMock: ReturnType<typeof stubBackend>) {
  return fetchMock.mock.calls.filter(([path, init]) => {
    return `${init?.method ?? "GET"} ${path}` === BUY;
  });
}

async function fillCard(value: string) {
  await userEvent.type(await screen.findByLabelText("Número do cartão"), value);
}

describe("EventPage", () => {
  it("shows Evento não disponível on 404", async () => {
    stubBackend({
      answers: {
        [DETAIL]: { status: 404, body: { error: "event_not_available" } },
      },
    });

    renderApp(`/events/${ID}`);

    expect(
      await screen.findByRole("heading", { name: "Evento não disponível" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a vitrine" })).toHaveAttribute(
      "href",
      "/",
    );
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
  });

  it("shows the generic message when the event cannot be loaded", async () => {
    stubBackend({
      answers: { [DETAIL]: { status: 500, body: { error: "internal_error" } } },
    });

    renderApp(`/events/${ID}`);

    expect(await screen.findByRole("alert")).toHaveTextContent(UNEXPECTED_ERROR);
  });

  it("shows the event with its seats", async () => {
    stubBackend({ answers: { [DETAIL]: detail() } });

    renderApp(`/events/${ID}`);

    expect(await screen.findByRole("heading", { name: "Show da Banda X" })).toBeInTheDocument();
    expect(screen.getByText("05/12/2030 21:00")).toBeInTheDocument();
    expect(screen.getByText("Bar do Centro")).toBeInTheDocument();
    expect(screen.getByText("R$ 100,00")).toBeInTheDocument();
    expect(screen.getByText("2 vagas disponíveis")).toBeInTheDocument();
  });

  it("asks visitors to log in", async () => {
    stubBackend({ answers: { [DETAIL]: detail() } });

    renderApp(`/events/${ID}`);

    const area = (await screen.findByText("Entre para comprar")).closest(
      "[data-section='purchase']",
    ) as HTMLElement;
    expect(within(area).getByRole("link", { name: "Entrar" })).toHaveAttribute(
      "href",
      `/login?next=%2Fevents%2F${ID}`,
    );
    expect(within(area).getByRole("link", { name: "Criar conta" })).toHaveAttribute(
      "href",
      "/signup",
    );
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Comprar" })).not.toBeInTheDocument();
  });

  it("tells organizers they cannot buy", async () => {
    stubBackend({ user: organizer, answers: { [DETAIL]: detail() } });

    renderApp(`/events/${ID}`);

    expect(
      await screen.findByText("Compra disponível apenas para participantes"),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Comprar" })).not.toBeInTheDocument();
  });

  it("shows the form to a participant", async () => {
    stubBackend({ user: participant, answers: { [DETAIL]: detail() } });

    renderApp(`/events/${ID}`);

    expect(await screen.findByLabelText("Número do cartão")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Comprar" })).toBeEnabled();
    expect(screen.queryByText("Entre para comprar")).not.toBeInTheDocument();
  });

  it.each([
    ["a participant", participant],
    ["an organizer", organizer],
    ["a visitor", null],
  ])("replaces the form with Ingressos esgotados for %s", async (_who, user) => {
    stubBackend({
      user,
      answers: { [DETAIL]: detail({ ...show, availableSeats: 0 }) },
    });

    renderApp(`/events/${ID}`);

    expect(await screen.findByText("Ingressos esgotados")).toBeInTheDocument();
    expect(screen.getAllByText("Ingressos esgotados")).toHaveLength(1);
    expect(screen.queryByText(/vagas disponíveis/)).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Comprar" })).not.toBeInTheDocument();
    expect(screen.queryByText("Entre para comprar")).not.toBeInTheDocument();
  });

  it("buys a ticket and goes to Meus ingressos", async () => {
    const fetchMock = stubBackend({
      user: participant,
      answers: { [DETAIL]: detail(), [BUY]: created, [TICKETS]: NO_TICKETS },
    });
    const { location } = renderApp(`/events/${ID}`);

    await fillCard("4000 0000 0000 0001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    await waitFor(() => expect(location()).toBe("/my-tickets"));
    expect(fetchMock).toHaveBeenCalledWith(
      `/api/storefront/events/${ID}/tickets`,
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({ cardNumber: "4000000000000001" }),
      }),
    );
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Compra recebida — aguardando confirmação do pagamento",
    );
  });

  it.each(["123", "40000000000000010", ""])(
    "rejects the card number %j without a request",
    async (value) => {
      const fetchMock = stubBackend({
        user: participant,
        answers: { [DETAIL]: detail(), [BUY]: created },
      });
      const { location } = renderApp(`/events/${ID}`);

      const input = await screen.findByLabelText("Número do cartão");
      if (value !== "") {
        await userEvent.type(input, value);
      }
      await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

      expect(
        await screen.findByText("O número do cartão precisa ter 16 dígitos"),
      ).toBeInTheDocument();
      expect(input).toHaveFocus();
      expect(location()).toBe(`/events/${ID}`);
      expect(purchases(fetchMock)).toHaveLength(0);
    },
  );

  it("ignores a second click while the purchase is under way", async () => {
    const fetchMock = stubBackend({
      user: participant,
      answers: { [DETAIL]: detail(), [BUY]: created, [TICKETS]: NO_TICKETS },
    });
    const base = fetchMock.getMockImplementation();
    let release: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    fetchMock.mockImplementation(async (path: string, init?: RequestInit) => {
      if (`${init?.method ?? "GET"} ${path}` === BUY) {
        await held;
      }
      return base?.(path, init) ?? Promise.reject(new TypeError("no stub"));
    });
    const { location } = renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.dblClick(screen.getByRole("button", { name: "Comprar" }));
    expect(screen.getByRole("button", { name: "Comprar" })).toBeDisabled();
    await act(async () => {
      release();
      await held;
    });

    await waitFor(() => expect(location()).toBe("/my-tickets"));
    expect(purchases(fetchMock)).toHaveLength(1);
  });

  it("answers sold_out by replacing the form", async () => {
    stubBackend({
      user: participant,
      answers: {
        [DETAIL]: detail(),
        [BUY]: { status: 409, body: { error: "sold_out" } },
      },
    });
    const { location } = renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    expect(await screen.findByText("Ingressos esgotados")).toBeInTheDocument();
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
    expect(screen.queryByText(/vagas disponíveis/)).not.toBeInTheDocument();
    expect(location()).toBe(`/events/${ID}`);
  });

  it("answers event_not_available by replacing the form", async () => {
    stubBackend({
      user: participant,
      answers: {
        [DETAIL]: detail(),
        [BUY]: { status: 404, body: { error: "event_not_available" } },
      },
    });
    renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    expect(await screen.findByText("Este evento não está mais à venda")).toBeInTheDocument();
    expect(screen.queryByLabelText("Número do cartão")).not.toBeInTheDocument();
  });

  it("sends an expired session to the login page and back", async () => {
    const fetchMock = stubBackend({
      user: participant,
      answers: {
        [DETAIL]: detail(),
        [BUY]: { status: 401, body: { error: "unauthorized" } },
      },
    });
    const base = fetchMock.getMockImplementation();
    let expired = false;
    fetchMock.mockImplementation((path: string, init?: RequestInit) => {
      const key = `${init?.method ?? "GET"} ${path}`;
      if (key === BUY) {
        expired = true;
      }
      if (expired && key === "GET /api/auth/me") {
        return Promise.resolve(
          new Response(JSON.stringify({ error: "unauthorized" }), {
            status: 401,
          }),
        );
      }
      return base?.(path, init) ?? Promise.reject(new TypeError("no stub"));
    });
    const { location } = renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    await waitFor(() => expect(location()).toBe(`/login?next=%2Fevents%2F${ID}`));
    expect(await screen.findByRole("heading", { name: "Entrar" })).toBeInTheDocument();
  });

  it("shows the generic message for another failure and keeps the form", async () => {
    const fetchMock = stubBackend({
      user: participant,
      answers: {
        [DETAIL]: detail(),
        [BUY]: { status: 500, body: { error: "internal_error" } },
      },
    });
    renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(UNEXPECTED_ERROR);
    expect(screen.getByRole("button", { name: "Comprar" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));
    await waitFor(() => expect(purchases(fetchMock)).toHaveLength(2));
  });

  it("shows the card message when the API refuses the card shape", async () => {
    stubBackend({
      user: participant,
      answers: {
        [DETAIL]: detail(),
        [BUY]: { status: 422, body: { error: "invalid_request" } },
      },
    });
    renderApp(`/events/${ID}`);

    await fillCard("4000000000000001");
    await userEvent.click(screen.getByRole("button", { name: "Comprar" }));

    expect(
      await screen.findByText("O número do cartão precisa ter 16 dígitos"),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Número do cartão")).toBeInTheDocument();
  });
});
