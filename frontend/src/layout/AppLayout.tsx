import { Link, Outlet } from "react-router";
import { AuthNav } from "./AuthNav";

/**
 * Application shell: header with the brand link and the account links on the
 * right, then the current page.
 */
export function AppLayout() {
  return (
    <div className="app">
      <header className="app-header">
        <Link to="/" className="brand">
          Catraca
        </Link>
        <nav className="app-header-slot" aria-label="Conta" data-slot="auth">
          <AuthNav />
        </nav>
      </header>
      <main className="app-main">
        <Outlet />
      </main>
    </div>
  );
}
