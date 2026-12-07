import { describe, expect, it } from "vitest";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { purchaseMessageFor } from "./messages";

describe("purchaseMessageFor", () => {
  it("maps the purchase codes", () => {
    expect(purchaseMessageFor("invalid_request")).toBe("O número do cartão precisa ter 16 dígitos");
    expect(purchaseMessageFor("sold_out")).toBe("Ingressos esgotados");
    expect(purchaseMessageFor("event_not_available")).toBe("Este evento não está mais à venda");
  });

  it("answers the generic message for any other code", () => {
    expect(purchaseMessageFor("forbidden")).toBe(UNEXPECTED_ERROR);
    expect(purchaseMessageFor("http_500")).toBe(UNEXPECTED_ERROR);
  });
});
