import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { ApiError } from "../api/client";
import { listMyEvents } from "../api/events";
import type { EventPage } from "../api/events";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { statusLabel } from "../events/status";
import { formatDateTime } from "../format/datetime";

function pageNumber(raw: string | null): number {
  const page = Number(raw);
  return Number.isInteger(page) && page > 1 ? page : 1;
}

/** `/organizer/events`: the organizer's events, soonest first. */
export function OrganizerEventsPage() {
  const { refresh } = useAuth();
  const [params] = useSearchParams();
  const page = pageNumber(params.get("page"));
  const [events, setEvents] = useState<EventPage | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    // A late answer for a page no longer shown is dropped.
    let current = true;
    listMyEvents(page).then(
      (answer) => {
        if (current) {
          setEvents(answer);
          setFailed(false);
        }
      },
      (failure: unknown) => {
        if (!current) {
          return;
        }
        setFailed(true);
        if (failure instanceof ApiError && failure.status === 401) {
          void refresh();
        }
      },
    );
    return () => {
      current = false;
    };
  }, [page, refresh]);

  return (
    <section>
      <h1>Meus eventos</h1>
      {failed && (
        <p className="form-error" role="alert">
          {UNEXPECTED_ERROR}
        </p>
      )}
      {events !== null && <EventList events={events} />}
    </section>
  );
}

function EventList({ events }: { events: EventPage }) {
  const { items, page, pageSize, total } = events;
  const create = (
    <Link to="/organizer/events/new" className="button">
      Criar evento
    </Link>
  );

  if (total === 0) {
    return (
      <>
        <p className="empty-state">Você ainda não criou eventos</p>
        <p>{create}</p>
      </>
    );
  }
  return (
    <>
      <p>{create}</p>
      <div className="table-scroll">
        <table>
          <thead>
            <tr>
              <th scope="col">Nome</th>
              <th scope="col">Data</th>
              <th scope="col">Local</th>
              <th scope="col">Status</th>
              <th scope="col">
                <span className="visually-hidden">Ações</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {items.map((event) => (
              <tr key={event.id}>
                <td>{event.name}</td>
                <td className="nowrap">{formatDateTime(event.startsAt)}</td>
                <td>{event.venue}</td>
                <td>{statusLabel(event.status)}</td>
                <td>
                  <Link to={`/organizer/events/${event.id}`}>Gerenciar</Link>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {total > pageSize && (
        <nav className="pager" aria-label="Páginas">
          {page > 1 && <Link to={`?page=${page - 1}`}>Página anterior</Link>}
          {page * pageSize < total && <Link to={`?page=${page + 1}`}>Próxima página</Link>}
        </nav>
      )}
    </>
  );
}
