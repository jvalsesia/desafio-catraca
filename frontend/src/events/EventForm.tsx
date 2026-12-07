import { useState } from "react";
import type { FormEvent } from "react";
import { ApiError } from "../api/client";
import type { EventInput, OrganizerEvent } from "../api/events";
import { useAuth } from "../auth/AuthContext";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { fromDateTimeLocalValue, toDateTimeLocalValue } from "../format/datetime";
import { formatPriceInput } from "../format/money";
import { FormField } from "../layout/FormField";
import { eventMessageFor } from "./messages";

/** What the inputs hold, as typed. */
interface Values {
  name: string;
  startsAt: string;
  venue: string;
  capacity: string;
  price: string;
}

const BLANK: Values = { name: "", startsAt: "", venue: "", capacity: "", price: "" };

function valuesOf(event: OrganizerEvent): Values {
  return {
    name: event.name,
    startsAt: toDateTimeLocalValue(event.startsAt),
    venue: event.venue,
    capacity: String(event.capacity),
    price: formatPriceInput(event.priceCents),
  };
}

function inputOf(values: Values): EventInput {
  return {
    name: values.name,
    startsAt: fromDateTimeLocalValue(values.startsAt),
    venue: values.venue,
    capacity: values.capacity.trim() === "" ? null : Number(values.capacity),
    price: values.price,
  };
}

interface Problems {
  /** Field → message. */
  fields: Record<string, string>;
  /** A failure that belongs to no field. */
  form?: string;
}

const NO_PROBLEMS: Problems = { fields: {} };

function problemsOf(failure: unknown): Problems {
  if (!(failure instanceof ApiError)) {
    return { fields: {}, form: UNEXPECTED_ERROR };
  }
  if (failure.fields) {
    const fields = Object.entries(failure.fields).map(([field, code]) => [
      field,
      eventMessageFor(code, failure.params),
    ]);
    return { fields: Object.fromEntries(fields) };
  }
  return { fields: {}, form: eventMessageFor(failure.code) };
}

interface EventFormProps {
  /** Prefills the form; omit it for a new event. */
  event?: OrganizerEvent;
  submitLabel: string;
  /** Saves; a rejection is shown here, keeping what was typed. */
  onSubmit: (input: EventInput) => Promise<void>;
}

/** The five fields of an event. The backend validates; this shows its answers. */
export function EventForm({ event, submitLabel, onSubmit }: EventFormProps) {
  const { refresh } = useAuth();
  const [values, setValues] = useState(() => (event ? valuesOf(event) : BLANK));
  const [problems, setProblems] = useState(NO_PROBLEMS);
  const [submitting, setSubmitting] = useState(false);

  const change = (field: keyof Values) => (value: string) =>
    setValues((current) => ({ ...current, [field]: value }));

  async function submit(submitted: FormEvent) {
    submitted.preventDefault();
    setProblems(NO_PROBLEMS);
    setSubmitting(true);
    try {
      await onSubmit(inputOf(values));
    } catch (failure) {
      setProblems(problemsOf(failure));
      if (failure instanceof ApiError && failure.status === 401) {
        // The session expired: the route guard takes it from here.
        await refresh();
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <form className="event-form" noValidate onSubmit={(submitted) => void submit(submitted)}>
      {problems.form !== undefined && (
        <p className="form-error" role="alert">
          {problems.form}
        </p>
      )}
      <FormField
        name="name"
        label="Nome do evento"
        value={values.name}
        onValue={change("name")}
        error={problems.fields.name}
      />
      <FormField
        name="startsAt"
        label="Data e hora de início"
        type="datetime-local"
        value={values.startsAt}
        onValue={change("startsAt")}
        error={problems.fields.startsAt}
      />
      <FormField
        name="venue"
        label="Local"
        value={values.venue}
        onValue={change("venue")}
        error={problems.fields.venue}
      />
      <FormField
        name="capacity"
        label="Lotação"
        type="number"
        min={1}
        step={1}
        value={values.capacity}
        onValue={change("capacity")}
        error={problems.fields.capacity}
      />
      <FormField
        name="price"
        label="Preço (R$)"
        inputMode="decimal"
        value={values.price}
        onValue={change("price")}
        error={problems.fields.price}
      />
      <button type="submit" disabled={submitting}>
        {submitLabel}
      </button>
    </form>
  );
}
