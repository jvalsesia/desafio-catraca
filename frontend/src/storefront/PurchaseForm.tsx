import { useRef, useState } from "react";
import type { FormEvent } from "react";
import { useNavigate } from "react-router";
import { ApiError } from "../api/client";
import { purchaseTicket } from "../api/storefront";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { FormField } from "../layout/FormField";
import { isCardNumber, normalizeCardNumber } from "../tickets/card";
import { CARD_LENGTH_MESSAGE } from "../tickets/messages";

interface PurchaseFormProps {
  eventId: string;
  /** The answer was `409 sold_out`: the page replaces the form. */
  onSoldOut: () => void;
  /** The answer was `404 event_not_available`: the page replaces the form. */
  onNotOnSale: () => void;
}

/** The participant's purchase of one ticket. */
export function PurchaseForm({ eventId, onSoldOut, onNotOnSale }: PurchaseFormProps) {
  const { refresh } = useAuth();
  const navigate = useNavigate();
  const form = useRef<HTMLFormElement>(null);
  // Set at the first submit. State alone would not stop two clicks that land
  // before the next render; it is cleared only for an answer that leaves the
  // form usable.
  const inFlight = useRef(false);
  const [card, setCard] = useState("");
  const [cardError, setCardError] = useState<string | undefined>(undefined);
  const [problem, setProblem] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  function refuseCard() {
    setCardError(CARD_LENGTH_MESSAGE);
    const input = form.current?.elements.namedItem("cardNumber");
    if (input instanceof HTMLInputElement) {
      input.focus();
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (inFlight.current) {
      return;
    }
    const cardNumber = normalizeCardNumber(card);
    setProblem(null);
    if (!isCardNumber(cardNumber)) {
      refuseCard();
      return;
    }
    setCardError(undefined);
    inFlight.current = true;
    setSubmitting(true);
    try {
      await purchaseTicket(eventId, cardNumber);
      await navigate("/my-tickets", { state: { banner: "purchased" } });
    } catch (failure) {
      await answer(failure);
    }
  }

  /** Settles the form after a failed purchase. */
  async function answer(failure: unknown) {
    const status = failure instanceof ApiError ? failure.status : 0;
    const code = failure instanceof ApiError ? failure.code : "";
    if (status === 409 && code === "sold_out") {
      onSoldOut();
      return;
    }
    if (status === 404 && code === "event_not_available") {
      onNotOnSale();
      return;
    }
    if (status === 401) {
      await refresh();
      await navigate(`/login?next=${encodeURIComponent(`/events/${eventId}`)}`);
      return;
    }
    inFlight.current = false;
    setSubmitting(false);
    if (status === 422 && code === "invalid_request") {
      refuseCard();
      return;
    }
    setProblem(UNEXPECTED_ERROR);
    if (status === 403) {
      await refresh();
    }
  }

  return (
    <form ref={form} className="purchase-form" noValidate onSubmit={(event) => void submit(event)}>
      {problem !== null && (
        <p className="form-error" role="alert">
          {problem}
        </p>
      )}
      <FormField
        name="cardNumber"
        label="Número do cartão"
        inputMode="numeric"
        autoComplete="cc-number"
        value={card}
        onValue={setCard}
        error={cardError}
      />
      <button type="submit" disabled={submitting}>
        Comprar
      </button>
    </form>
  );
}
