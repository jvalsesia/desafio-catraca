import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./client";
import {
  getStorefrontEvent,
  listMyTickets,
  listStorefrontEvents,
  purchaseTicket,
} from "./storefront";

function stub(status: number, body?: unknown) {
  const fetchMock = vi.fn(() =>
    Promise.resolve(
      new Response(body === undefined ? null : JSON.stringify(body), {
        status,
      }),
    ),
  );
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

const show = {
  id: "evt_aaaaaaaaaa",
  name: "Show",
  startsAt: "2030-12-05T21:00:00-03:00",
  venue: "Bar do Centro",
  priceCents: 10000,
  availableSeats: 2,
};

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("storefront api calls", () => {
  it("lists the events on sale", async () => {
    const fetchMock = stub(200, { items: [show] });

    await expect(listStorefrontEvents()).resolves.toEqual([show]);

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/storefront/events",
      expect.objectContaining({ method: "GET" }),
    );
  });

  it("reads one event", async () => {
    const fetchMock = stub(200, { event: show });

    await expect(getStorefrontEvent("evt_aaaaaaaaaa")).resolves.toEqual(show);

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/storefront/events/evt_aaaaaaaaaa",
      expect.objectContaining({ method: "GET" }),
    );
  });

  it("throws an ApiError for an event that is not available", async () => {
    stub(404, { error: "event_not_available" });

    await expect(getStorefrontEvent("evt_aaaaaaaaaa")).rejects.toMatchObject({
      status: 404,
      code: "event_not_available",
    });
    await expect(getStorefrontEvent("evt_aaaaaaaaaa")).rejects.toBeInstanceOf(ApiError);
  });

  it("posts the card number to buy", async () => {
    const answer = {
      ticketId: "tkt_aaaaaaaaaa",
      code: "K7Q2M9XA",
      status: "pending",
    };
    const fetchMock = stub(201, answer);

    await expect(purchaseTicket("evt_aaaaaaaaaa", "4000000000000001")).resolves.toEqual(answer);

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/storefront/events/evt_aaaaaaaaaa/tickets",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({ cardNumber: "4000000000000001" }),
      }),
    );
  });

  it("lists my tickets", async () => {
    const ticket = {
      id: "tkt_aaaaaaaaaa",
      code: "K7Q2M9XA",
      status: "pending",
      createdAt: "2026-12-07T15:04:05-03:00",
      event: {
        id: "evt_aaaaaaaaaa",
        name: "Show",
        startsAt: show.startsAt,
        venue: show.venue,
      },
    };
    const fetchMock = stub(200, { items: [ticket] });

    await expect(listMyTickets()).resolves.toEqual([ticket]);

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/storefront/tickets",
      expect.objectContaining({ method: "GET" }),
    );
  });
});
