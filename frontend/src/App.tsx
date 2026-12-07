import type { RouteObject } from "react-router";
import { RequireRole } from "./auth/RequireRole";
import { AppLayout } from "./layout/AppLayout";
import { EventManagementPage } from "./pages/EventManagementPage";
import { EventPage } from "./pages/EventPage";
import { LoginPage } from "./pages/LoginPage";
import { MyTicketsPage } from "./pages/MyTicketsPage";
import { NewEventPage } from "./pages/NewEventPage";
import { NotFoundPage } from "./pages/NotFoundPage";
import { OrganizerEventsPage } from "./pages/OrganizerEventsPage";
import { SignupPage } from "./pages/SignupPage";
import { StorefrontPage } from "./pages/StorefrontPage";

/**
 * The route table: the single place where pages are registered.
 * Later features add their entries to `children` (keep `*` last). Pages of a
 * reserved area go inside its `RequireRole` entry.
 */
export const routes: RouteObject[] = [
  {
    path: "/",
    element: <AppLayout />,
    children: [
      { index: true, element: <StorefrontPage /> },
      { path: "login", element: <LoginPage /> },
      { path: "signup", element: <SignupPage /> },
      { path: "events/:eventId", element: <EventPage /> },
      {
        path: "organizer",
        element: <RequireRole role="organizer" />,
        children: [
          { path: "events", element: <OrganizerEventsPage /> },
          { path: "events/new", element: <NewEventPage /> },
          { path: "events/:eventId", element: <EventManagementPage /> },
          { path: "*", element: <NotFoundPage /> },
        ],
      },
      {
        path: "my-tickets",
        element: <RequireRole role="participant" />,
        children: [
          { index: true, element: <MyTicketsPage /> },
          { path: "*", element: <NotFoundPage /> },
        ],
      },
      { path: "*", element: <NotFoundPage /> },
    ],
  },
];
