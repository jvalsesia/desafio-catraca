import { describe, expect, it } from "vitest";
import { formatDateTime, fromDateTimeLocalValue, toDateTimeLocalValue } from "./datetime";

describe("formatDateTime", () => {
  it("formatDateTime renders Sao Paulo local time", () => {
    expect(formatDateTime("2026-12-05T21:00:00-03:00")).toBe("05/12/2026 21:00");
    expect(formatDateTime("2026-12-06T00:00:00Z")).toBe("05/12/2026 21:00");
  });

  it("pads single-digit fields", () => {
    expect(formatDateTime("2027-01-02T03:04:00-03:00")).toBe("02/01/2027 03:04");
  });
});

describe("datetime-local conversion", () => {
  it("fromDateTimeLocalValue appends the product offset", () => {
    expect(fromDateTimeLocalValue("2030-12-05T21:00")).toBe("2030-12-05T21:00:00-03:00");
    expect(fromDateTimeLocalValue("2030-12-05T21:00:30")).toBe("2030-12-05T21:00:30-03:00");
    expect(fromDateTimeLocalValue("")).toBe("");
  });

  it("toDateTimeLocalValue renders Sao Paulo time", () => {
    expect(toDateTimeLocalValue("2030-12-06T00:00:00Z")).toBe("2030-12-05T21:00");
    expect(toDateTimeLocalValue("2031-01-02T03:04:00-03:00")).toBe("2031-01-02T03:04");
  });
});
