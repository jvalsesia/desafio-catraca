import { describe, expect, it } from "vitest";
import { formatDateTime } from "./datetime";

describe("formatDateTime", () => {
  it("formatDateTime renders Sao Paulo local time", () => {
    expect(formatDateTime("2026-12-05T21:00:00-03:00")).toBe("05/12/2026 21:00");
    expect(formatDateTime("2026-12-06T00:00:00Z")).toBe("05/12/2026 21:00");
  });

  it("pads single-digit fields", () => {
    expect(formatDateTime("2027-01-02T03:04:00-03:00")).toBe("02/01/2027 03:04");
  });
});
