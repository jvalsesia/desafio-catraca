/** The card number as the API takes it: whitespace removed. */
export function normalizeCardNumber(raw: string): string {
  return raw.replace(/\s+/g, "");
}

/** Exactly 16 digits. */
export function isCardNumber(text: string): boolean {
  return /^\d{16}$/.test(text);
}
