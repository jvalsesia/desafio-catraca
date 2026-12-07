import type { EventStatus } from "../api/events";

const LABELS: Record<EventStatus, string> = {
  draft: "Rascunho",
  published: "Publicado",
  cancelled: "Cancelado",
};

export function statusLabel(status: EventStatus): string {
  return LABELS[status];
}
