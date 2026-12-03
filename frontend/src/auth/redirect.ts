/** Where a user lands after authenticating. */
import type { Role } from "../api/auth";

/** Path prefixes that only one role may open. */
const AREAS: ReadonlyArray<{ prefix: string; role: Role }> = [
  { prefix: "/organizer", role: "organizer" },
  { prefix: "/my-tickets", role: "participant" },
];

/** Pages that make no sense as a destination once logged in. */
const AUTH_PAGES = ["/login", "/signup"];

/** Only used to resolve a path; nothing is requested from it. */
const SELF = "http://catraca.invalid";

export function homeFor(role: Role): string {
  return role === "organizer" ? "/organizer/events" : "/";
}

/**
 * The `?next=` target when it is a path of this site that `role` may open;
 * otherwise the role's home. This is what prevents an open redirect.
 */
export function safeNext(next: string | null, role: Role): string {
  const home = homeFor(role);
  // Browsers read `\` as `/` and drop tabs and line breaks, so both could turn
  // a path into another host.
  if (next === null || !next.startsWith("/") || next.startsWith("//") || /[\\\t\n\r]/.test(next)) {
    return home;
  }
  const url = new URL(next, SELF);
  const path = comparablePath(url.pathname);
  if (url.origin !== SELF || path === null || AUTH_PAGES.includes(path)) {
    return home;
  }
  const area = AREAS.find(({ prefix }) => path === prefix || path.startsWith(`${prefix}/`));
  if (area && area.role !== role) {
    return home;
  }
  return `${url.pathname}${url.search}${url.hash}`;
}

/** The path as the router matches it: decoded, case-insensitive, no trailing `/`. */
function comparablePath(pathname: string): string | null {
  try {
    return decodeURIComponent(pathname).toLowerCase().replace(/\/+$/, "");
  } catch {
    return null;
  }
}
