import { useState } from "react";
import type { MouseEvent } from "react";
import { Link, useNavigate } from "react-router";
import { UNEXPECTED_ERROR } from "../auth/messages";
import { useAuth } from "../auth/AuthContext";

/** The account links in the header, according to who is logged in. */
export function AuthNav() {
  const { loading, user, logOut } = useAuth();
  const navigate = useNavigate();
  const [failed, setFailed] = useState(false);

  if (loading) {
    return null;
  }
  if (user === null) {
    return (
      <>
        <Link to="/login">Entrar</Link>
        <Link to="/signup">Criar conta</Link>
      </>
    );
  }

  async function leave(event: MouseEvent) {
    event.preventDefault();
    setFailed(false);
    // Leave the page first: a guarded one would otherwise send the visitor
    // that results from the logout to the login page.
    await navigate("/");
    try {
      await logOut();
    } catch {
      setFailed(true);
    }
  }

  return (
    <>
      <span className="user-name">{user.name}</span>
      {user.role === "organizer" ? (
        <Link to="/organizer/events">Meus eventos</Link>
      ) : (
        <Link to="/my-tickets">Meus ingressos</Link>
      )}
      <Link to="/" onClick={(event) => void leave(event)}>
        Sair
      </Link>
      {failed && (
        <span className="form-error" role="alert">
          {UNEXPECTED_ERROR}
        </span>
      )}
    </>
  );
}
