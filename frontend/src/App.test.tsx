import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { describe, expect, it } from "vitest";
import { routes } from "./App";

function renderAt(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(<RouterProvider router={router} />);
  return router;
}

describe("App routes", () => {
  it("renders layout header and storefront placeholder at /", () => {
    renderAt("/");

    expect(screen.getByRole("link", { name: "Catraca" })).toHaveAttribute("href", "/");
    expect(screen.getByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum evento à venda no momento")).toBeInTheDocument();
  });

  it("renders not-found page on unknown route", () => {
    renderAt("/rota-inexistente");

    expect(screen.getByText("Página não encontrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a vitrine" })).toHaveAttribute(
      "href",
      "/",
    );
  });

  it("navigates back to the storefront from the not-found page", async () => {
    const router = renderAt("/rota-inexistente");

    await userEvent.click(screen.getByRole("link", { name: "Voltar para a vitrine" }));

    expect(router.state.location.pathname).toBe("/");
    expect(await screen.findByRole("heading", { name: "Eventos à venda" })).toBeInTheDocument();
  });
});
