import { useEffect } from "react";
import { Navigate, Outlet, useLocation } from "react-router";
import type { Role } from "../api/auth";
import { ForbiddenPage } from "../pages/ForbiddenPage";
import { useAuth } from "./AuthContext";

/**
 * Route guard for in-app navigation (full page loads are guarded by the web
 * server). Wrap an area's routes with it: visitors go to the login page, which
 * brings them back, and the other role sees the restriction.
 */
export function RequireRole({ role }: { role: Role }) {
  const { loading, user, refresh } = useAuth();
  const { pathname } = useLocation();

  // The session may have expired since it was loaded.
  useEffect(() => {
    void refresh();
  }, [pathname, refresh]);

  if (loading) {
    return null;
  }
  if (user === null) {
    return <Navigate to={`/login?next=${encodeURIComponent(pathname)}`} replace />;
  }
  if (user.role !== role) {
    return <ForbiddenPage role={role} />;
  }
  return <Outlet />;
}
