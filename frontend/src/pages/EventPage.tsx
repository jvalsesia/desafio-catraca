import { useEffect, useState } from "react";
import { Link, useParams } from "react-router";
import { ApiError } from "../api/client";
import { getStorefrontEvent } from "../api/storefront";
import type { StorefrontEvent } from "../api/storefront";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { formatDateTime } from "../format/datetime";
import { formatBRL } from "../format/money";
import { PurchaseForm } from "../storefront/PurchaseForm";
import { NOT_ON_SALE_MESSAGE, SOLD_OUT_MESSAGE } from "../tickets/messages";

/** `/events/:eventId`: one event on sale and, by who is looking, its purchase area. */
export function EventPage() {
  const { eventId = "" } = useParams();
  // Keyed, so that nothing of one event survives into another's page.
  return <EventDetail key={eventId} eventId={eventId} />;
}

type Loaded =
  | { state: "loading" }
  | { state: "not-available" }
  | { state: "failed" }
  | { state: "ready"; event: StorefrontEvent };

/** What a purchase attempt found out after the page was loaded. */
type Outcome = "none" | "sold-out" | "not-on-sale";

function EventDetail({ eventId }: { eventId: string }) {
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  const [outcome, setOutcome] = useState<Outcome>("none");

  useEffect(() => {
    // A late answer for a page already left is dropped.
    let current = true;
    getStorefrontEvent(eventId).then(
      (event) => {
        if (current) {
          setLoaded({ state: "ready", event });
        }
      },
      (failure: unknown) => {
        if (current) {
          // Whatever the reason, the same page: draft, cancelled, unknown, malformed.
          const missing = failure instanceof ApiError && failure.status === 404;
          setLoaded({ state: missing ? "not-available" : "failed" });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [eventId]);

  if (loaded.state === "loading") {
    return null;
  }
  if (loaded.state === "not-available") {
    return (
      <section>
        <h1>Evento não disponível</h1>
        <p>
          <Link to="/">Voltar para a vitrine</Link>
        </p>
      </section>
    );
  }
  if (loaded.state === "failed") {
    return (
      <section>
        <p className="form-error" role="alert">
          {UNEXPECTED_ERROR}
        </p>
      </section>
    );
  }

  const { event } = loaded;
  const soldOut = outcome === "sold-out" || event.availableSeats === 0;
  return (
    <section>
      <div className="event-header">
        <h1>{event.name}</h1>
        <p className="nowrap">{formatDateTime(event.startsAt)}</p>
        <p>{event.venue}</p>
        <p>{formatBRL(event.priceCents)}</p>
        {!soldOut && outcome === "none" && <p>{event.availableSeats} vagas disponíveis</p>}
      </div>
      <div className="purchase-area" data-section="purchase">
        {outcome === "not-on-sale" ? (
          <p className="form-error" role="alert">
            {NOT_ON_SALE_MESSAGE}
          </p>
        ) : soldOut ? (
          <p className="sold-out" role="status">
            {SOLD_OUT_MESSAGE}
          </p>
        ) : (
          <PurchaseArea
            eventId={event.id}
            onSoldOut={() => setOutcome("sold-out")}
            onNotOnSale={() => setOutcome("not-on-sale")}
          />
        )}
      </div>
    </section>
  );
}

interface PurchaseAreaProps {
  eventId: string;
  onSoldOut: () => void;
  onNotOnSale: () => void;
}

/** Who is looking decides what they can do. */
function PurchaseArea({ eventId, onSoldOut, onNotOnSale }: PurchaseAreaProps) {
  const { loading, user } = useAuth();
  if (loading) {
    return null;
  }
  if (user === null) {
    return (
      <>
        <p>Entre para comprar</p>
        <p className="actions">
          <Link to={`/login?next=${encodeURIComponent(`/events/${eventId}`)}`}>Entrar</Link>
          <Link to="/signup">Criar conta</Link>
        </p>
      </>
    );
  }
  if (user.role === "organizer") {
    return <p>Compra disponível apenas para participantes</p>;
  }
  return <PurchaseForm eventId={eventId} onSoldOut={onSoldOut} onNotOnSale={onNotOnSale} />;
}
