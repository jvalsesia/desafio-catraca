/** Typed calls to `/api/organizer/events*`. */
import { apiGet, apiPost, apiPut } from "./client";

export type EventStatus = "draft" | "published" | "cancelled";

export interface OrganizerEvent {
  id: string;
  name: string;
  /** ISO 8601 with offset. */
  startsAt: string;
  venue: string;
  capacity: number;
  priceCents: number;
  status: EventStatus;
  createdAt: string;
  cancelledAt: string | null;
  /** `pending` + `confirmed` tickets. */
  occupiedSeats: number;
  /** Capacity minus the occupied seats; 0 for a cancelled event. */
  availableSeats: number;
}

export type EventSummary = Pick<OrganizerEvent, "id" | "name" | "startsAt" | "venue" | "status">;

export interface EventPage {
  items: EventSummary[];
  page: number;
  pageSize: number;
  total: number;
}

/** What the organizer fills in. The backend validates every member. */
export interface EventInput {
  name: string;
  startsAt: string;
  venue: string;
  capacity: number | null;
  /** In reais, as typed: "100,00". */
  price: string;
}

export const EVENTS_PAGE_SIZE = 100;

interface EventBody {
  event: OrganizerEvent;
}

const EVENTS = "/api/organizer/events";

function eventPath(id: string): string {
  return `${EVENTS}/${encodeURIComponent(id)}`;
}

/** The logged-in organizer's events, soonest first. */
export function listMyEvents(page: number): Promise<EventPage> {
  return apiGet<EventPage>(`${EVENTS}?page=${page}&pageSize=${EVENTS_PAGE_SIZE}`);
}

export async function getMyEvent(id: string): Promise<OrganizerEvent> {
  return (await apiGet<EventBody>(eventPath(id))).event;
}

/** Creates a draft. */
export async function createEvent(input: EventInput): Promise<OrganizerEvent> {
  return (await apiPost<EventBody>(EVENTS, input)).event;
}

export async function editEvent(id: string, input: EventInput): Promise<OrganizerEvent> {
  return (await apiPut<EventBody>(eventPath(id), input)).event;
}

export async function publishEvent(id: string): Promise<OrganizerEvent> {
  return (await apiPost<EventBody>(`${eventPath(id)}/publish`)).event;
}

export async function cancelEvent(id: string): Promise<OrganizerEvent> {
  return (await apiPost<EventBody>(`${eventPath(id)}/cancel`)).event;
}
