/** Purchase error codes → the messages shown to people. */
import { UNEXPECTED_ERROR } from "../auth/messages";

export const CARD_LENGTH_MESSAGE = "O número do cartão precisa ter 16 dígitos";
export const SOLD_OUT_MESSAGE = "Ingressos esgotados";
export const NOT_ON_SALE_MESSAGE = "Este evento não está mais à venda";
export const PURCHASE_RECEIVED_MESSAGE = "Compra recebida — aguardando confirmação do pagamento";

const MESSAGES: ReadonlyMap<string, string> = new Map([
  ["invalid_request", CARD_LENGTH_MESSAGE],
  ["sold_out", SOLD_OUT_MESSAGE],
  ["event_not_available", NOT_ON_SALE_MESSAGE],
]);

export function purchaseMessageFor(code: string): string {
  return MESSAGES.get(code) ?? UNEXPECTED_ERROR;
}
