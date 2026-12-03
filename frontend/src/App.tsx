import type { RouteObject } from "react-router";
import { AppLayout } from "./layout/AppLayout";
import { NotFoundPage } from "./pages/NotFoundPage";
import { StorefrontPage } from "./pages/StorefrontPage";

/**
 * The route table: the single place where pages are registered.
 * Later features add their entries to `children` (keep `*` last).
 */
export const routes: RouteObject[] = [
  {
    path: "/",
    element: <AppLayout />,
    children: [
      { index: true, element: <StorefrontPage /> },
      { path: "*", element: <NotFoundPage /> },
    ],
  },
];
