import { useEffect, useState } from "react";
import { listStorefrontEvents } from "../api/storefront";
import type { StorefrontEvent } from "../api/storefront";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { EventCard } from "../storefront/EventCard";

/** `/`: the events on sale, soonest first, as the API orders them. Public. */
export function StorefrontPage() {
  const [events, setEvents] = useState<StorefrontEvent[] | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    // A late answer for a page already left is dropped.
    let current = true;
    listStorefrontEvents().then(
      (answer) => {
        if (current) {
          setEvents(answer);
        }
      },
      () => {
        if (current) {
          setFailed(true);
        }
      },
    );
    return () => {
      current = false;
    };
  }, []);

  return (
    <section>
      <h1>Eventos à venda</h1>
      {failed && (
        <p className="form-error" role="alert">
          {UNEXPECTED_ERROR}
        </p>
      )}
      {events !== null &&
        (events.length === 0 ? (
          <p className="empty-state">Nenhum evento à venda no momento</p>
        ) : (
          <ul className="event-cards">
            {events.map((event) => (
              <li key={event.id}>
                <EventCard event={event} />
              </li>
            ))}
          </ul>
        ))}
    </section>
  );
}
