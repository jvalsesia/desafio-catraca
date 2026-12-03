import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { renderApp, stubBackend } from "./test/app";

beforeEach(() => {
  stubBackend();
});

describe("App routes", () => {
  it("renders layout header and storefront placeholder at /", () => {
    renderApp("/");

    expect(screen.getByRole("link", { name: "Catraca" })).toHaveAttribute("href", "/");
    expect(screen.getByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum evento à venda no momento")).toBeInTheDocument();
  });

  it("renders not-found page on unknown route", () => {
    renderApp("/rota-inexistente");

    expect(screen.getByText("Página não encontrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a vitrine" })).toHaveAttribute(
      "href",
      "/",
    );
  });

  it("navigates back to the storefront from the not-found page", async () => {
    const { router } = renderApp("/rota-inexistente");

    await userEvent.click(screen.getByRole("link", { name: "Voltar para a vitrine" }));

    expect(router.state.location.pathname).toBe("/");
    expect(await screen.findByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
  });
});
