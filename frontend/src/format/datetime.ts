export const APP_TIME_ZONE = "America/Sao_Paulo";
/** The offset of `APP_TIME_ZONE`, without daylight saving time since 2019. */
const APP_UTC_OFFSET = "-03:00";

const dateTimeFormat = new Intl.DateTimeFormat("pt-BR", {
  timeZone: APP_TIME_ZONE,
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

/** The São Paulo calendar and clock fields of an ISO 8601 instant. */
function localParts(iso: string) {
  const parts = dateTimeFormat.formatToParts(new Date(iso));
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((p) => p.type === type)?.value ?? "";
  return {
    day: part("day"),
    month: part("month"),
    year: part("year"),
    hour: part("hour"),
    minute: part("minute"),
  };
}

/**
 * Formats an ISO 8601 instant as São Paulo local time:
 * "2026-12-06T00:00:00Z" → "05/12/2026 21:00".
 */
export function formatDateTime(iso: string): string {
  const { day, month, year, hour, minute } = localParts(iso);
  return `${day}/${month}/${year} ${hour}:${minute}`;
}

/**
 * The value of a `datetime-local` input, in São Paulo local time:
 * "2030-12-06T00:00:00Z" → "2030-12-05T21:00".
 */
export function toDateTimeLocalValue(iso: string): string {
  const { day, month, year, hour, minute } = localParts(iso);
  return `${year}-${month}-${day}T${hour}:${minute}`;
}

/**
 * What the API takes for the value of a `datetime-local` input, which is read
 * as São Paulo local time: "2030-12-05T21:00" → "2030-12-05T21:00:00-03:00".
 * An empty input stays empty.
 */
export function fromDateTimeLocalValue(value: string): string {
  if (value === "") {
    return "";
  }
  const withSeconds = value.length === "YYYY-MM-DDTHH:mm".length ? `${value}:00` : value;
  return `${withSeconds}${APP_UTC_OFFSET}`;
}
