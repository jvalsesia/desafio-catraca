import { describe, expect, it } from "vitest";
import { ticketStatusLabel } from "./status";

describe("ticketStatusLabel", () => {
  it("maps the five statuses", () => {
    expect(ticketStatusLabel("pending")).toBe("pendente");
    expect(ticketStatusLabel("confirmed")).toBe("confirmado");
    expect(ticketStatusLabel("declined")).toBe("recusado");
    expect(ticketStatusLabel("cancelled")).toBe("cancelado");
    expect(ticketStatusLabel("refunded")).toBe("estornado");
  });
});
