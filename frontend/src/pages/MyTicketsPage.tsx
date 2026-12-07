import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { ApiError } from "../api/client";
import { listMyTickets } from "../api/storefront";
import type { MyTicket } from "../api/storefront";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { formatDateTime } from "../format/datetime";
import { PURCHASE_RECEIVED_MESSAGE } from "../tickets/messages";
import { ticketStatusLabel } from "../tickets/status";

/** `/my-tickets`: the participant's storefront tickets, newest first. */
export function MyTicketsPage() {
  const { refresh } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [tickets, setTickets] = useState<MyTicket[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [banner] = useState(
    () => (location.state as { banner?: string } | null)?.banner === "purchased",
  );

  // The browser keeps the navigation state across reloads; the banner must not.
  useEffect(() => {
    if (location.state !== null) {
      void navigate(location.pathname, { replace: true, state: null });
    }
  }, [location.pathname, location.state, navigate]);

  useEffect(() => {
    // A late answer for a page already left is dropped.
    let current = true;
    listMyTickets().then(
      (answer) => {
        if (current) {
          setTickets(answer);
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
  }, [refresh]);

  return (
    <section>
      <h1>Meus ingressos</h1>
      {banner && (
        <p className="banner" role="status">
          {PURCHASE_RECEIVED_MESSAGE}
        </p>
      )}
      {failed && (
        <p className="form-error" role="alert">
          {UNEXPECTED_ERROR}
        </p>
      )}
      {tickets !== null &&
        (tickets.length === 0 ? (
          <p className="empty-state">Você ainda não tem ingressos</p>
        ) : (
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th scope="col">Evento</th>
                  <th scope="col">Data</th>
                  <th scope="col">Status</th>
                  <th scope="col">Código</th>
                </tr>
              </thead>
              <tbody>
                {tickets.map((ticket) => (
                  <tr key={ticket.id}>
                    <td>{ticket.event.name}</td>
                    <td className="nowrap">{formatDateTime(ticket.event.startsAt)}</td>
                    <td>{ticketStatusLabel(ticket.status)}</td>
                    <td className="ticket-code">{ticket.code}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ))}
    </section>
  );
}
