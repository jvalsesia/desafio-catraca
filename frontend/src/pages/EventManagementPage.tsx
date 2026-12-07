import { useCallback, useEffect, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { ApiError } from "../api/client";
import { cancelEvent, editEvent, getMyEvent, publishEvent } from "../api/events";
import type { EventInput, OrganizerEvent } from "../api/events";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { CancelEventDialog } from "../events/CancelEventDialog";
import { EventForm } from "../events/EventForm";
import { eventMessageFor } from "../events/messages";
import { statusLabel } from "../events/status";
import { formatDateTime } from "../format/datetime";
import { formatBRL } from "../format/money";

/** `/organizer/events/:eventId`: everything the organizer does with one event. */
export function EventManagementPage() {
  const { eventId = "" } = useParams();
  // Keyed, so that nothing of one event survives into another's page.
  return <EventManagement key={eventId} eventId={eventId} />;
}

type Loaded =
  | { state: "loading" }
  | { state: "not-found" }
  | { state: "failed" }
  | { state: "ready"; event: OrganizerEvent };

function EventManagement({ eventId }: { eventId: string }) {
  const { refresh } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  const [banner, setBanner] = useState(() =>
    (location.state as { banner?: string } | null)?.banner === "created"
      ? "Evento criado como rascunho"
      : null,
  );
  /** Why the last publish or cancel failed. */
  const [problem, setProblem] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  /** Counts saves, so that the form is filled again with what was stored. */
  const [saves, setSaves] = useState(0);

  // The browser keeps the navigation state across reloads; the banner must not.
  useEffect(() => {
    if (location.state !== null) {
      void navigate(location.pathname, { replace: true, state: null });
    }
  }, [location.pathname, location.state, navigate]);

  const read = useCallback(async (): Promise<Loaded> => {
    try {
      return { state: "ready", event: await getMyEvent(eventId) };
    } catch (failure) {
      const status = failure instanceof ApiError ? failure.status : 0;
      if (status === 401) {
        await refresh();
      }
      return { state: status === 404 ? "not-found" : "failed" };
    }
  }, [eventId, refresh]);

  useEffect(() => {
    // A late answer for a page already left is dropped.
    let current = true;
    void read().then((answer) => {
      if (current) {
        setLoaded(answer);
      }
    });
    return () => {
      current = false;
    };
  }, [read]);

  const closeDialog = useCallback(() => setConfirming(false), []);

  if (loaded.state === "loading") {
    return null;
  }
  if (loaded.state === "not-found") {
    return (
      <section>
        <h1>Evento não encontrado</h1>
        <p>
          <Link to="/organizer/events">Voltar para Meus eventos</Link>
        </p>
      </section>
    );
  }
  if (loaded.state === "failed") {
    return (
      <p className="form-error" role="alert">
        {UNEXPECTED_ERROR}
      </p>
    );
  }
  const { event } = loaded;

  function show(saved: OrganizerEvent, message: string) {
    setLoaded({ state: "ready", event: saved });
    setBanner(message);
  }

  async function transition(change: (id: string) => Promise<OrganizerEvent>, done: string) {
    setBanner(null);
    setProblem(null);
    setBusy(true);
    try {
      show(await change(event.id), done);
    } catch (failure) {
      setProblem(failure instanceof ApiError ? eventMessageFor(failure.code) : UNEXPECTED_ERROR);
      // The event may have changed elsewhere: show what it is now. A failed
      // reload keeps what is already on the screen.
      const answer = await read();
      if (answer.state !== "failed") {
        setLoaded(answer);
      }
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  }

  async function save(input: EventInput) {
    setBanner(null);
    setProblem(null);
    show(await editEvent(event.id, input), "Alterações salvas");
    setSaves((count) => count + 1);
  }

  return (
    <article>
      <p>
        <Link to="/organizer/events">Voltar para Meus eventos</Link>
      </p>
      {banner !== null && (
        <p className="banner" role="status">
          {banner}
        </p>
      )}
      {problem !== null && (
        <p className="form-error" role="alert">
          {problem}
        </p>
      )}
      <header className="event-header">
        <h1>{event.name}</h1>
        <p className={`status status-${event.status}`}>{statusLabel(event.status)}</p>
        <p>{formatDateTime(event.startsAt)}</p>
        <p>{event.venue}</p>
        <p>Lotação: {event.capacity}</p>
        <p>Preço: {formatBRL(event.priceCents)}</p>
      </header>

      {event.status === "cancelled" ? (
        <p className="empty-state">Evento cancelado — não pode mais ser editado</p>
      ) : (
        <>
          <div className="actions">
            {event.status === "draft" && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void transition(publishEvent, "Evento publicado")}
              >
                Publicar
              </button>
            )}
            {event.status === "published" && (
              <button
                type="button"
                className="danger"
                disabled={busy}
                onClick={() => setConfirming(true)}
              >
                Cancelar evento
              </button>
            )}
          </div>
          <section aria-labelledby="edit-event">
            <h2 id="edit-event">Editar evento</h2>
            <EventForm key={saves} event={event} submitLabel="Salvar alterações" onSubmit={save} />
          </section>
        </>
      )}
      {confirming && event.status === "published" && (
        <CancelEventDialog
          busy={busy}
          onConfirm={() => void transition(cancelEvent, "Evento cancelado")}
          onClose={closeDialog}
        />
      )}

      {/* Check-in and the dashboard fill these in, keeping heading and attribute. */}
      <section className="event-area" data-section="checkin">
        <h2>Check-in</h2>
        <p className="empty-state">Em breve.</p>
      </section>
      <section className="event-area" data-section="dashboard">
        <h2>Painel do evento</h2>
        <p className="empty-state">Em breve.</p>
      </section>
    </article>
  );
}
