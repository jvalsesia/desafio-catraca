import { useNavigate } from "react-router";
import { createEvent } from "../api/events";
import type { EventInput } from "../api/events";
import { EventForm } from "../events/EventForm";

/** `/organizer/events/new`: a new event, born a draft. */
export function NewEventPage() {
  const navigate = useNavigate();

  async function create(input: EventInput) {
    const event = await createEvent(input);
    await navigate(`/organizer/events/${event.id}`, { state: { banner: "created" } });
  }

  return (
    <section>
      <h1>Criar evento</h1>
      <EventForm submitLabel="Criar evento" onSubmit={create} />
    </section>
  );
}
