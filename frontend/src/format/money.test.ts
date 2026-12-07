import { describe, expect, it } from "vitest";
import { formatBRL, formatPriceInput, parseBRLInput } from "./money";

describe("money formatters", () => {
  it("formatBRL formats cents in pt-BR", () => {
    expect(formatBRL(35000)).toBe("R$ 350,00");
    expect(formatBRL(123456)).toBe("R$ 1.234,56");
    expect(formatBRL(0)).toBe("R$ 0,00");
    expect(formatBRL(10000)).toBe("R$ 100,00");
  });

  it("parseBRLInput accepts comma, dot and integer", () => {
    expect(parseBRLInput("100")).toBe(10000);
    expect(parseBRLInput("100,00")).toBe(10000);
    expect(parseBRLInput("100.00")).toBe(10000);
    expect(parseBRLInput("1.234,56")).toBe(123456);
    expect(parseBRLInput("150,5")).toBe(15050);
    expect(parseBRLInput(" R$ 99,90 ")).toBe(9990);
  });

  it("parseBRLInput rejects invalid input", () => {
    for (const invalid of ["", "abc", "-10", "10,999", "1,2,3", "12.34.56,7"]) {
      expect(parseBRLInput(invalid)).toBeNull();
    }
  });
});

describe("formatPriceInput", () => {
  it("formatPriceInput renders comma decimals", () => {
    expect(formatPriceInput(10000)).toBe("100,00");
    expect(formatPriceInput(15050)).toBe("150,50");
    expect(formatPriceInput(5)).toBe("0,05");
    expect(formatPriceInput(123456)).toBe("1234,56");
  });
});
