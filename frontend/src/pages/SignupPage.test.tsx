import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { participant, renderApp, stubBackend } from "../test/app";

async function signUp(name: string, email: string, password: string) {
  const rendered = renderApp("/signup");
  const nameInput = await screen.findByLabelText("Nome");
  if (name !== "") {
    await userEvent.type(nameInput, name);
  }
  await userEvent.type(screen.getByLabelText("E-mail"), email);
  await userEvent.type(screen.getByLabelText("Senha"), password);
  await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));
  return rendered;
}

function rejectWith(status: number, body: unknown) {
  return stubBackend({ answers: { "POST /api/auth/signup": { status, body } } });
}

describe("SignupPage", () => {
  it("offers exactly name, e-mail and password", async () => {
    stubBackend();
    renderApp("/signup");

    await screen.findByRole("heading", { name: "Criar conta" });

    const form = screen.getByRole("button", { name: "Criar conta" }).closest("form");
    expect(form?.querySelectorAll("input, select, textarea")).toHaveLength(3);
    expect(screen.queryByText(/organizador/i)).not.toBeInTheDocument();
  });

  it("logs the new participant in and goes to the storefront", async () => {
    const user = { ...participant, name: "Bruna Lima" };
    const fetchMock = rejectWith(201, { user });

    const { location } = await signUp("Bruna Lima", "bruna@x.com", "segredo123");

    expect(await screen.findByRole("link", { name: "Sair" })).toBeInTheDocument();
    expect(screen.getByText("Bruna Lima")).toBeInTheDocument();
    // The redirect runs in an effect, after the header already shows the user.
    await waitFor(() => expect(location()).toBe("/"));
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/auth/signup",
      expect.objectContaining({
        body: '{"name":"Bruna Lima","email":"bruna@x.com","password":"segredo123"}',
      }),
    );
  });

  it("shows field messages and keeps values", async () => {
    rejectWith(422, {
      error: "validation_failed",
      fields: { name: "name_required", email: "invalid_email", password: "password_too_short" },
    });

    await signUp("", "ana", "1234567");

    expect(await screen.findByText("Informe seu nome")).toBeInTheDocument();
    expect(screen.getByLabelText("Nome")).toHaveAccessibleDescription("Informe seu nome");
    expect(screen.getByLabelText("E-mail")).toHaveAccessibleDescription("E-mail inválido");
    expect(screen.getByLabelText("Senha")).toHaveAccessibleDescription(
      "A senha precisa ter pelo menos 8 caracteres",
    );
    expect(screen.getByLabelText("E-mail")).toHaveValue("ana");
    expect(screen.getByLabelText("Senha")).toHaveValue("");
  });

  it("shows email taken", async () => {
    rejectWith(409, { error: "email_taken" });

    const { location } = await signUp("Outra Pessoa", "Participante@Catraca.dev", "segredo123");

    expect(await screen.findByText("E-mail já cadastrado")).toBeInTheDocument();
    expect(location()).toBe("/signup");
    expect(screen.getByLabelText("Nome")).toHaveValue("Outra Pessoa");
    expect(screen.getByLabelText("Senha")).toHaveValue("");
  });

  it("reports an unexpected failure", async () => {
    rejectWith(500, { error: "internal_error" });

    await signUp("Ana Souza", "ana@x.com", "segredo123");

    expect(
      await screen.findByText("Não foi possível concluir. Tente novamente."),
    ).toBeInTheDocument();
  });
});
