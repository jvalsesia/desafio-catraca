/** Typed calls to `/api/storefront/*`. */
import { apiGet, apiPost } from "./client";

/** An event on sale, as the storefront shows it. */
export interface StorefrontEvent {
  id: string;
  name: string;
  /** ISO 8601 with offset. */
  startsAt: string;
  venue: string;
  priceCents: number;
  /** 0 when sold out. */
  availableSeats: number;
}

/** The API values of a ticket's status; `tickets/status.ts` maps them to labels. */
export type TicketStatus = "pending" | "confirmed" | "declined" | "cancelled" | "refunded";

export interface MyTicket {
  id: string;
  code: string;
  status: TicketStatus;
  createdAt: string;
  event: { id: string; name: string; startsAt: string; venue: string };
}

/** What a purchase answers: the ticket exists and waits for the gateway. */
export interface PurchasedTicket {
  ticketId: string;
  code: string;
  status: "pending";
}

const STOREFRONT = "/api/storefront";

function eventPath(id: string): string {
  return `${STOREFRONT}/events/${encodeURIComponent(id)}`;
}

/** The events on sale, soonest first. Public. */
export async function listStorefrontEvents(): Promise<StorefrontEvent[]> {
  return (await apiGet<{ items: StorefrontEvent[] }>(`${STOREFRONT}/events`)).items;
}

/** One event on sale; `ApiError` with status `404` when it is not. Public. */
export async function getStorefrontEvent(id: string): Promise<StorefrontEvent> {
  return (await apiGet<{ event: StorefrontEvent }>(eventPath(id))).event;
}

/** `cardNumber` is exactly 16 digits: the API does not strip anything. */
export function purchaseTicket(eventId: string, cardNumber: string): Promise<PurchasedTicket> {
  return apiPost<PurchasedTicket>(`${eventPath(eventId)}/tickets`, {
    cardNumber,
  });
}

/** The logged-in participant's storefront tickets, newest first. */
export async function listMyTickets(): Promise<MyTicket[]> {
  return (await apiGet<{ items: MyTicket[] }>(`${STOREFRONT}/tickets`)).items;
}
