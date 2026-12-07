import { Link } from "react-router";
import type { StorefrontEvent } from "../api/storefront";
import { formatDateTime } from "../format/datetime";
import { formatBRL } from "../format/money";
import { SOLD_OUT_MESSAGE } from "../tickets/messages";

/** One event of the storefront list. */
export function EventCard({ event }: { event: StorefrontEvent }) {
  return (
    <article className="event-card">
      <h2>
        <Link to={`/events/${event.id}`}>{event.name}</Link>
      </h2>
      <p className="nowrap">{formatDateTime(event.startsAt)}</p>
      <p>{event.venue}</p>
      <p>{formatBRL(event.priceCents)}</p>
      {event.availableSeats > 0 ? (
        <p>{event.availableSeats} vagas disponíveis</p>
      ) : (
        <p className="sold-out">{SOLD_OUT_MESSAGE}</p>
      )}
    </article>
  );
}
