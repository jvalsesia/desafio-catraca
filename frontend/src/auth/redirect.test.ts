import { describe, expect, it } from "vitest";
import { homeFor, safeNext } from "./redirect";

describe("redirect rules", () => {
  it("homeFor sends each role to its landing page", () => {
    expect(homeFor("participant")).toBe("/");
    expect(homeFor("organizer")).toBe("/organizer/events");
  });

  it("safeNext rejects external and role-forbidden targets", () => {
    const rejected = [
      null,
      "",
      "//evil.com",
      "https://x",
      "evil.com",
      "/\\evil.com",
      "/\t/evil.com",
      "/\n/evil.com",
      "/organizer/events",
      "/organizer",
      "/ORGANIZER/events",
      "/%6Frganizer/events",
      "/x/../organizer/events",
      "/login",
      "/signup",
      "/login/?next=/login",
      "/./login",
      "/%E0%A4%A",
    ];
    for (const next of rejected) {
      expect(safeNext(next, "participant"), String(next)).toBe("/");
    }
    expect(safeNext("/my-tickets", "organizer")).toBe("/organizer/events");
    expect(safeNext("//evil.com", "organizer")).toBe("/organizer/events");
  });

  it("safeNext keeps allowed paths", () => {
    expect(safeNext("/organizer/events/evt_1", "organizer")).toBe("/organizer/events/evt_1");
    expect(safeNext("/my-tickets", "participant")).toBe("/my-tickets");
    expect(safeNext("/events/evt_1?x=1", "participant")).toBe("/events/evt_1?x=1");
    expect(safeNext("/", "organizer")).toBe("/");
    expect(safeNext("/organizers-guide", "participant")).toBe("/organizers-guide");
  });
});
