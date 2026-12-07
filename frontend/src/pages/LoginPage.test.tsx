import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { organizer, participant, renderApp, stubBackend } from "../test/app";

async function logInOn(path: string) {
  const rendered = renderApp(path);
  await userEvent.type(await screen.findByLabelText("E-mail"), "alguem@catraca.dev");
  await userEvent.type(screen.getByLabelText("Senha"), "catraca123");
  await userEvent.click(screen.getByRole("button", { name: "Entrar" }));
  return rendered;
}

describe("LoginPage", () => {
  it("shows the generic error and stays", async () => {
    stubBackend({
      answers: { "POST /api/auth/login": { status: 401, body: { error: "invalid_credentials" } } },
    });

    const { location } = await logInOn("/login");

    expect(await screen.findByText("E-mail ou senha inválidos")).toBeInTheDocument();
    expect(location()).toBe("/login");
    expect(screen.getByLabelText("E-mail")).toHaveValue("alguem@catraca.dev");
    expect(screen.getByLabelText("Senha")).toHaveValue("");
  });

  it.each([
    [organizer, "/login", "/organizer/events"],
    [organizer, "/login?next=/organizer/events/evt_1", "/organizer/events/evt_1"],
    [participant, "/login", "/"],
    [participant, "/login?next=/my-tickets", "/my-tickets"],
    [participant, "/login?next=/organizer/events", "/"],
    [participant, "/login?next=//evil.com", "/"],
  ])("sends the user to next or home (%#)", async (user, path, target) => {
    stubBackend({ answers: { "POST /api/auth/login": { status: 200, body: { user } } } });

    const { location } = await logInOn(path);

    expect(await screen.findByRole("link", { name: "Sair" })).toBeInTheDocument();
    // The redirect runs in an effect, after the header already shows the user.
    await waitFor(() => expect(location()).toBe(target));
  });

  it.each([
    [participant, "/"],
    [organizer, "/organizer/events"],
  ])("sends a user who is already logged in home (%#)", async (user, home) => {
    stubBackend({ user });

    const { location } = renderApp("/login?next=/somewhere");

    expect(await screen.findByRole("link", { name: "Sair" })).toBeInTheDocument();
    // The redirect runs in an effect, after the header already shows the user.
    await waitFor(() => expect(location()).toBe(home));
  });
});
