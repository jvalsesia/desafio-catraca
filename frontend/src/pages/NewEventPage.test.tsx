import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { organizer, renderApp, stubBackend } from "../test/app";

const CREATE = "POST /api/organizer/events";

const created = {
  id: "evt_k3m9q2x7ab",
  name: "Show da Banda X",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  capacity: 2,
  priceCents: 10000,
  status: "draft",
  createdAt: "2026-12-03T15:04:05-03:00",
  cancelledAt: null,
};

async function fill(capacity: string, price: string) {
  const rendered = renderApp("/organizer/events/new");
  await userEvent.type(await screen.findByLabelText("Nome do evento"), "Show da Banda X");
  await userEvent.type(screen.getByLabelText("Data e hora de início"), "2030-12-05T21:00");
  await userEvent.type(screen.getByLabelText("Local"), "Bar do Centro");
  await userEvent.type(screen.getByLabelText("Lotação"), capacity);
  await userEvent.type(screen.getByLabelText("Preço (R$)"), price);
  await userEvent.click(screen.getByRole("button", { name: "Criar evento" }));
  return rendered;
}

describe("NewEventPage", () => {
  it("sends the fields and goes to the new event's page", async () => {
    const fetchMock = stubBackend({
      user: organizer,
      answers: { [CREATE]: { status: 201, body: { event: created } } },
    });

    const { location } = await fill("2", "100,00");

    await waitFor(() => expect(location()).toBe("/organizer/events/evt_k3m9q2x7ab"));
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/organizer/events",
      expect.objectContaining({
        body: JSON.stringify({
          name: "Show da Banda X",
          startsAt: "2030-12-05T21:00:00-03:00",
          venue: "Bar do Centro",
          capacity: 2,
          price: "100,00",
        }),
      }),
    );
  });

  it("shows field messages and keeps the typed values", async () => {
    stubBackend({
      user: organizer,
      answers: {
        [CREATE]: {
          status: 422,
          body: {
            error: "validation_failed",
            fields: {
              name: "event_name_too_long",
              startsAt: "starts_at_not_future",
              capacity: "invalid_capacity",
              price: "price_not_positive",
            },
          },
        },
      },
    });

    const { location } = await fill("2.5", "-10");

    expect(
      await screen.findByText("A data de início precisa estar no futuro"),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Nome do evento")).toHaveAccessibleDescription(
      "O nome pode ter no máximo 120 caracteres",
    );
    expect(screen.getByLabelText("Lotação")).toHaveAccessibleDescription(
      "A lotação precisa ser um número inteiro maior ou igual a 1",
    );
    expect(screen.getByLabelText("Preço (R$)")).toHaveAccessibleDescription(
      "O preço precisa ser maior que zero",
    );
    expect(screen.getByLabelText("Nome do evento")).toHaveValue("Show da Banda X");
    expect(screen.getByLabelText("Lotação")).toHaveValue(2.5);
    expect(screen.getByLabelText("Preço (R$)")).toHaveValue("-10");
    expect(screen.getByRole("button", { name: "Criar evento" })).toBeEnabled();
    expect(location()).toBe("/organizer/events/new");
  });
});
