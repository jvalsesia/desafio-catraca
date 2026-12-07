import { Link, Outlet } from "react-router";

/**
 * Application shell: header with the brand link and a right-side slot for
 * the account links (filled by F02), then the current page.
 */
export function AppLayout() {
  return (
    <div className="app">
      <header className="app-header">
        <Link to="/" className="brand">
          Catraca
        </Link>
        <nav className="app-header-slot" aria-label="Conta" data-slot="auth" />
      </header>
      <main className="app-main">
        <Outlet />
      </main>
    </div>
  );
}
