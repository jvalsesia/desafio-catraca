import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { organizer, participant, renderApp, stubBackend } from "../test/app";

/** The header's account area, once it shows `awaited`. */
async function header(awaited: string) {
  const nav = within(screen.getByRole("navigation", { name: "Conta" }));
  await nav.findByRole("link", { name: awaited });
  const linkNames = () => nav.getAllByRole<HTMLAnchorElement>("link").map((a) => a.textContent);
  return { nav, linkNames };
}

describe("AuthNav", () => {
  it("offers a visitor to log in or sign up", async () => {
    stubBackend();
    renderApp("/");

    const { nav, linkNames } = await header("Entrar");

    expect(linkNames()).toEqual(["Entrar", "Criar conta"]);
    expect(nav.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/login");
    expect(nav.getByRole("link", { name: "Criar conta" })).toHaveAttribute("href", "/signup");
  });

  it("shows a participant their name and tickets", async () => {
    stubBackend({ user: participant });
    renderApp("/");

    const { nav, linkNames } = await header("Sair");

    expect(nav.getByText("Participante")).toBeInTheDocument();
    expect(linkNames()).toEqual(["Meus ingressos", "Sair"]);
    expect(nav.getByRole("link", { name: "Meus ingressos" })).toHaveAttribute("href", "/my-tickets");
  });

  it("shows an organizer their name and events", async () => {
    stubBackend({ user: organizer });
    renderApp("/");

    const { nav, linkNames } = await header("Sair");

    expect(nav.getByText("Organizador A")).toBeInTheDocument();
    expect(linkNames()).toEqual(["Meus eventos", "Sair"]);
  });

  it.each([
    [participant, "/"],
    [participant, "/my-tickets"],
    [organizer, "/organizer/events"],
  ])("Sair returns to the storefront as a visitor (%#)", async (user, path) => {
    const fetchMock = stubBackend({ user });
    const { location } = renderApp(path);
    const { nav } = await header("Sair");

    await userEvent.click(nav.getByRole("link", { name: "Sair" }));

    expect(await nav.findByRole("link", { name: "Entrar" })).toBeInTheDocument();
    expect(nav.queryByText(user.name)).not.toBeInTheDocument();
    expect(location()).toBe("/");
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/auth/logout",
      expect.objectContaining({ method: "POST" }),
    );
  });
});
