import { describe, expect, it } from "vitest";
import { eventMessageFor } from "./messages";

describe("eventMessageFor", () => {
  it.each([
    ["event_name_too_short", "O nome precisa ter pelo menos 3 caracteres"],
    ["event_name_too_long", "O nome pode ter no máximo 120 caracteres"],
    ["invalid_starts_at", "Informe a data e a hora de início"],
    ["starts_at_not_future", "A data de início precisa estar no futuro"],
    ["venue_too_short", "O local precisa ter pelo menos 3 caracteres"],
    ["venue_too_long", "O local pode ter no máximo 200 caracteres"],
    ["invalid_capacity", "A lotação precisa ser um número inteiro maior ou igual a 1"],
    ["capacity_too_large", "A lotação pode ser no máximo 100.000"],
    ["invalid_price", "Informe um preço válido, como 100,00"],
    ["price_not_positive", "O preço precisa ser maior que zero"],
    ["price_too_high", "O preço pode ser no máximo R$ 100.000,00"],
    ["event_cancelled", "Evento cancelado não pode ser alterado"],
    ["event_already_published", "Evento já publicado"],
    ["event_not_published", "Somente eventos publicados podem ser cancelados"],
    ["event_not_found", "Evento não encontrado"],
    ["capacity_below_occupied", "A lotação não pode ser menor que as vagas ocupadas"],
    ["invalid_request", "Não foi possível concluir. Tente novamente."],
    ["internal_error", "Não foi possível concluir. Tente novamente."],
  ])("%s", (code, message) => {
    expect(eventMessageFor(code)).toBe(message);
  });

  it("capacity_below_occupied message includes N", () => {
    expect(eventMessageFor("capacity_below_occupied", { occupiedSeats: 3 })).toBe(
      "A lotação não pode ser menor que as vagas ocupadas (3)",
    );
    expect(eventMessageFor("event_cancelled", { occupiedSeats: 3 })).toBe(
      "Evento cancelado não pode ser alterado",
    );
  });
});
