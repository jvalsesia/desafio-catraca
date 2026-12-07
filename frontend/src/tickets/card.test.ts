import { describe, expect, it } from "vitest";
import { isCardNumber, normalizeCardNumber } from "./card";

describe("normalizeCardNumber", () => {
  it("strips whitespace", () => {
    expect(normalizeCardNumber("4000 0000 0000 0001")).toBe("4000000000000001");
    expect(normalizeCardNumber("  4000\t0000\n00000001 ")).toBe("4000000000000001");
  });

  it("leaves everything else alone", () => {
    expect(normalizeCardNumber("4000-0000")).toBe("4000-0000");
    expect(normalizeCardNumber("")).toBe("");
  });
});

describe("isCardNumber", () => {
  it("needs exactly 16 digits", () => {
    expect(isCardNumber("4000000000000001")).toBe(true);
    expect(isCardNumber("400000000000001")).toBe(false);
    expect(isCardNumber("40000000000000010")).toBe(false);
    expect(isCardNumber("400000000000000a")).toBe(false);
    expect(isCardNumber("4000 0000 0000 0001")).toBe(false);
    expect(isCardNumber("")).toBe(false);
  });
});
