import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { OrganizerEvent } from "../api/events";
import { organizer, renderApp, stubBackend } from "../test/app";

const ID = "evt_k3m9q2x7ab";
const PAGE = `/organizer/events/${ID}`;
const API = `/api/organizer/events/${ID}`;
const WARNING =
  "Cancelar é irreversível: o evento sai da venda e os ingressos serão estornados ou cancelados. Confirmar?";

const draft: OrganizerEvent = {
  id: ID,
  name: "Show da Banda X",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  capacity: 2,
  priceCents: 10000,
  status: "draft",
  createdAt: "2026-12-03T15:04:05-03:00",
  cancelledAt: null,
  occupiedSeats: 0,
  availableSeats: 2,
};
const published: OrganizerEvent = { ...draft, status: "published" };
const cancelled: OrganizerEvent = {
  ...draft,
  status: "cancelled",
  cancelledAt: "2026-12-04T10:00:00-03:00",
};

function ok(event: OrganizerEvent) {
  return { status: 200, body: { event } };
}

function open(event: OrganizerEvent, answers: Parameters<typeof stubBackend>[0] = {}) {
  const fetchMock = stubBackend({
    user: organizer,
    answers: { [`GET ${API}`]: ok(event), ...answers.answers },
  });
  return { fetchMock, ...renderApp(PAGE) };
}

function button(name: string) {
  return screen.queryByRole("button", { name });
}

describe("EventManagementPage", () => {
  it("shows the header and the draft controls", async () => {
    open(draft);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Show da Banda X" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Rascunho")).toBeInTheDocument();
    expect(screen.getByText("05/12/2030 21:00")).toBeInTheDocument();
    expect(screen.getByText("Bar do Centro")).toBeInTheDocument();
    expect(screen.getByText("Lotação: 2")).toBeInTheDocument();
    expect(screen.getByText("Preço: R$ 100,00")).toBeInTheDocument();
    expect(screen.getByLabelText("Nome do evento")).toHaveValue("Show da Banda X");
    expect(screen.getByLabelText("Data e hora de início")).toHaveValue("2030-12-05T21:00");
    expect(screen.getByLabelText("Local")).toHaveValue("Bar do Centro");
    expect(screen.getByLabelText("Lotação")).toHaveValue(2);
    expect(screen.getByLabelText("Preço (R$)")).toHaveValue("100,00");
    expect(button("Salvar alterações")).toBeInTheDocument();
    expect(button("Publicar")).toBeInTheDocument();
    expect(button("Cancelar evento")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Check-in" }).parentElement).toHaveAttribute(
      "data-section",
      "checkin",
    );
    expect(screen.getByRole("heading", { name: "Painel do evento" }).parentElement).toHaveAttribute(
      "data-section",
      "dashboard",
    );
  });

  it("publishes a draft", async () => {
    open(draft, { answers: { [`POST ${API}/publish`]: ok(published) } });

    await userEvent.click(await screen.findByRole("button", { name: "Publicar" }));

    expect(await screen.findByRole("status")).toHaveTextContent("Evento publicado");
    expect(screen.getByText("Publicado")).toBeInTheDocument();
    expect(button("Publicar")).not.toBeInTheDocument();
    expect(button("Cancelar evento")).toBeInTheDocument();
  });

  it("asks for confirmation before cancelling", async () => {
    open(published, { answers: { [`POST ${API}/cancel`]: ok(cancelled) } });

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar evento" }));

    expect(screen.getByRole("dialog")).toHaveTextContent(WARNING);
    expect(button("Voltar")).toHaveFocus();
    expect(screen.getByText("Publicado")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Confirmar" }));

    expect(await screen.findByRole("status")).toHaveTextContent("Evento cancelado");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByText("Cancelado")).toBeInTheDocument();
    expect(screen.getByText("Evento cancelado — não pode mais ser editado")).toBeInTheDocument();
    expect(screen.queryByLabelText("Nome do evento")).not.toBeInTheDocument();
    expect(button("Publicar")).not.toBeInTheDocument();
    expect(button("Cancelar evento")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Check-in" })).toBeInTheDocument();
  });

  it.each(["Voltar", "Esc"])("keeps the event when the dialog is left with %s", async (way) => {
    const { fetchMock } = open(published);

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar evento" }));
    if (way === "Esc") {
      await userEvent.keyboard("{Escape}");
    } else {
      await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    }

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByText("Publicado")).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalledWith(`${API}/cancel`, expect.anything());
  });

  it("saves the edit and shows what was stored", async () => {
    const saved = { ...published, capacity: 10, priceCents: 15000 };
    const { fetchMock } = open(published, { answers: { [`PUT ${API}`]: ok(saved) } });

    const capacity = await screen.findByLabelText("Lotação");
    await userEvent.clear(capacity);
    await userEvent.type(capacity, "10");
    await userEvent.clear(screen.getByLabelText("Preço (R$)"));
    await userEvent.type(screen.getByLabelText("Preço (R$)"), "150");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));

    expect(await screen.findByRole("status")).toHaveTextContent("Alterações salvas");
    expect(screen.getByText("Preço: R$ 150,00")).toBeInTheDocument();
    expect(screen.getByText("Lotação: 10")).toBeInTheDocument();
    expect(screen.getByLabelText("Preço (R$)")).toHaveValue("150,00");
    expect(fetchMock).toHaveBeenCalledWith(
      API,
      expect.objectContaining({
        method: "PUT",
        body: JSON.stringify({
          name: "Show da Banda X",
          startsAt: "2030-12-05T21:00:00-03:00",
          venue: "Bar do Centro",
          capacity: 10,
          price: "150",
        }),
      }),
    );
  });

  it("shows the capacity message with the occupied seats next to Lotação", async () => {
    const stored = { ...published, capacity: 5, occupiedSeats: 3, availableSeats: 2 };
    const { fetchMock } = open(stored, {
      answers: {
        [`PUT ${API}`]: {
          status: 422,
          body: {
            error: "validation_failed",
            fields: { capacity: "capacity_below_occupied" },
            occupiedSeats: 3,
          },
        },
      },
    });

    const capacity = await screen.findByLabelText("Lotação");
    await userEvent.clear(capacity);
    await userEvent.type(capacity, "2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));

    const message = await screen.findByText(
      "A lotação não pode ser menor que as vagas ocupadas (3)",
    );
    expect(message).toBeInTheDocument();
    expect(capacity).toHaveAccessibleDescription(
      "A lotação não pode ser menor que as vagas ocupadas (3)",
    );
    expect(screen.getByText("Lotação: 5")).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledWith(API, expect.objectContaining({ method: "PUT" }));
  });

  it("shows the conflict message of an edit that came too late", async () => {
    open(published, {
      answers: { [`PUT ${API}`]: { status: 409, body: { error: "event_cancelled" } } },
    });

    await userEvent.click(await screen.findByRole("button", { name: "Salvar alterações" }));

    expect(
      await screen.findByText("Evento cancelado não pode ser alterado"),
    ).toBeInTheDocument();
  });

  it("explains a refused publish", async () => {
    open(draft, {
      answers: {
        [`POST ${API}/publish`]: { status: 409, body: { error: "event_already_published" } },
      },
    });

    await userEvent.click(await screen.findByRole("button", { name: "Publicar" }));

    expect(await screen.findByText("Evento já publicado")).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("shows not found", async () => {
    stubBackend({
      user: organizer,
      answers: { [`GET ${API}`]: { status: 404, body: { error: "event_not_found" } } },
    });

    renderApp(PAGE);

    expect(
      await screen.findByRole("heading", { name: "Evento não encontrado" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Meus eventos" })).toHaveAttribute(
      "href",
      "/organizer/events",
    );
    expect(screen.queryByLabelText("Nome do evento")).not.toBeInTheDocument();
    expect(button("Publicar")).not.toBeInTheDocument();
  });

  it("shows the created banner once, without keeping it in the history", async () => {
    const { router } = open(draft);
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    await router.navigate("/organizer/events/new");
    await screen.findByRole("heading", { name: "Criar evento" });
    await router.navigate(PAGE, { state: { banner: "created" } });

    expect(await screen.findByRole("status")).toHaveTextContent("Evento criado como rascunho");
    await waitFor(() => expect(router.state.location.state).toBeNull());
    expect(screen.getByRole("status")).toBeInTheDocument();
  });
});
