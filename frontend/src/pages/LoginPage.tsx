import { useState } from "react";
import type { FormEvent } from "react";
import { Link, Navigate, useSearchParams } from "react-router";
import { ApiError } from "../api/client";
import { useAuth } from "../auth/AuthContext";
import { messageFor, UNEXPECTED_ERROR } from "../auth/messages";
import { homeFor, safeNext } from "../auth/redirect";
import { FormField } from "../layout/FormField";

/** `/login`, optionally with `?next=` set by a guard. */
export function LoginPage() {
  const { loading, user, logIn } = useAuth();
  const [params] = useSearchParams();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  if (loading) {
    return null;
  }
  if (user !== null) {
    // Just logged in through this form: back to where the guard came from.
    // Already logged in on arrival: home.
    const target = submitting ? safeNext(params.get("next"), user.role) : homeFor(user.role);
    return <Navigate to={target} replace />;
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await logIn({ email, password });
    } catch (failure) {
      setError(failure instanceof ApiError ? messageFor(failure.code) : UNEXPECTED_ERROR);
      setPassword("");
      setSubmitting(false);
    }
  }

  return (
    <section className="auth-page">
      <h1>Entrar</h1>
      <form noValidate onSubmit={(event) => void submit(event)}>
        {error !== null && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
        <FormField
          name="email"
          label="E-mail"
          type="email"
          autoComplete="email"
          value={email}
          onValue={setEmail}
        />
        <FormField
          name="password"
          label="Senha"
          type="password"
          autoComplete="current-password"
          value={password}
          onValue={setPassword}
        />
        <button type="submit" disabled={submitting}>
          Entrar
        </button>
      </form>
      <p>
        Ainda não tem conta? <Link to="/signup">Criar conta</Link>
      </p>
    </section>
  );
}
