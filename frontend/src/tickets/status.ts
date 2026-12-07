import type { TicketStatus } from "../api/storefront";

const LABELS: Record<TicketStatus, string> = {
  pending: "pendente",
  confirmed: "confirmado",
  declined: "recusado",
  cancelled: "cancelado",
  refunded: "estornado",
};

export function ticketStatusLabel(status: TicketStatus): string {
  return LABELS[status];
}
