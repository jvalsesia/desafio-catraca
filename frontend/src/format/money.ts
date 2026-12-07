const brl = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" });

/** Intl uses (narrow) non-breaking spaces; the PRD texts use a regular space. */
function normalizeSpaces(text: string): string {
  return text.replace(/[\u00a0\u202f]/g, " ");
}

/** Formats an amount in cents as Brazilian reais: 123456 → "R$ 1.234,56". */
export function formatBRL(cents: number): string {
  return normalizeSpaces(brl.format(cents / 100));
}

/** Cents as a price input holds them: 10000 → "100,00". */
export function formatPriceInput(cents: number): string {
  const reais = Math.floor(cents / 100);
  return `${reais},${String(cents % 100).padStart(2, "0")}`;
}

const THOUSANDS_COMMA_DECIMAL = /^(\d{1,3}(?:\.\d{3})+)(?:,(\d{1,2}))?$/;
const COMMA_DECIMAL = /^(\d+)(?:,(\d{1,2}))?$/;
const DOT_DECIMAL = /^(\d+)(?:\.(\d{1,2}))?$/;

/**
 * Parses a price typed by a person into cents.
 * Accepts "100", "100,00", "100.00", "1.234,56" (optionally with "R$").
 * Returns `null` for anything else.
 */
export function parseBRLInput(input: string): number | null {
  const text = input.trim().replace(/^R\$\s*/, "");
  const match =
    THOUSANDS_COMMA_DECIMAL.exec(text) ?? COMMA_DECIMAL.exec(text) ?? DOT_DECIMAL.exec(text);
  if (!match) {
    return null;
  }
  const integerPart = (match[1] ?? "").replace(/\./g, "");
  const decimalPart = (match[2] ?? "").padEnd(2, "0");
  const cents = Number(integerPart) * 100 + Number(decimalPart);
  return Number.isSafeInteger(cents) ? cents : null;
}
