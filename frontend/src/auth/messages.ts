/** API error codes → the messages shown to people. */
const MESSAGES: ReadonlyMap<string, string> = new Map([
  ["name_required", "Informe seu nome"],
  ["name_too_long", "O nome pode ter no máximo 100 caracteres"],
  ["invalid_email", "E-mail inválido"],
  ["password_too_short", "A senha precisa ter pelo menos 8 caracteres"],
  ["password_too_long", "A senha pode ter no máximo 72 caracteres"],
  ["email_taken", "E-mail já cadastrado"],
  ["invalid_credentials", "E-mail ou senha inválidos"],
]);

export const UNEXPECTED_ERROR = "Não foi possível concluir. Tente novamente.";

export function messageFor(code: string): string {
  return MESSAGES.get(code) ?? UNEXPECTED_ERROR;
}
