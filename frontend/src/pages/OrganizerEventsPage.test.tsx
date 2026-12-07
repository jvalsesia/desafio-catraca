import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { organizer, renderApp, stubBackend } from "../test/app";

const LIST = "GET /api/organizer/events?page=1&pageSize=100";

const show = {
  id: "evt_aaaaaaaaaa",
  name: "Show da Banda X",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  status: "draft",
};

const meetup = {
  id: "evt_bbbbbbbbbb",
  name: "Meetup",
  startsAt: "2031-01-10T20:00:00-03:00",
  venue: "Teatro Municipal",
  status: "published",
};

function answer(items: unknown[], total = items.length, page = 1) {
  return { status: 200, body: { items, page, pageSize: 100, total } };
}

describe("OrganizerEventsPage", () => {
  it("lists events with labels", async () => {
    stubBackend({ user: organizer, answers: { [LIST]: answer([show, meetup]) } });

    renderApp("/organizer/events");

    const first = (await screen.findByText("Show da Banda X")).closest("tr") as HTMLElement;
    expect(within(first).getByText("05/12/2030 21:00")).toBeInTheDocument();
    expect(within(first).getByText("Bar do Centro")).toBeInTheDocument();
    expect(within(first).getByText("Rascunho")).toBeInTheDocument();
    expect(within(first).getByRole("link", { name: "Gerenciar" })).toHaveAttribute(
      "href",
      "/organizer/events/evt_aaaaaaaaaa",
    );
    const second = screen.getByText("Meetup").closest("tr") as HTMLElement;
    expect(within(second).getByText("Publicado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar evento" })).toHaveAttribute(
      "href",
      "/organizer/events/new",
    );
    expect(screen.queryByRole("link", { name: "Próxima página" })).not.toBeInTheDocument();
  });

  it("shows empty state", async () => {
    stubBackend({ user: organizer, answers: { [LIST]: answer([]) } });

    renderApp("/organizer/events");

    expect(await screen.findByText("Você ainda não criou eventos")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar evento" })).toHaveAttribute(
      "href",
      "/organizer/events/new",
    );
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("pages through more than 100 events", async () => {
    stubBackend({
      user: organizer,
      answers: {
        "GET /api/organizer/events?page=2&pageSize=100": answer([meetup], 101, 2),
      },
    });

    renderApp("/organizer/events?page=2");

    expect(await screen.findByRole("link", { name: "Página anterior" })).toHaveAttribute(
      "href",
      "/organizer/events?page=1",
    );
    expect(screen.queryByRole("link", { name: "Próxima página" })).not.toBeInTheDocument();
  });

  it("reports a failure to load", async () => {
    stubBackend({ user: organizer, answers: { [LIST]: { status: 500 } } });

    renderApp("/organizer/events");

    expect(
      await screen.findByText("Não foi possível concluir. Tente novamente."),
    ).toBeInTheDocument();
  });
});
