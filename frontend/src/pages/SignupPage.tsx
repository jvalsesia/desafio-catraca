import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate } from "react-router";
import { ApiError } from "../api/client";
import { useAuth } from "../auth/AuthContext";
import { messageFor, UNEXPECTED_ERROR } from "../auth/messages";
import { homeFor } from "../auth/redirect";
import { FormField } from "../layout/FormField";

interface Problems {
  /** Field → message. */
  fields: Record<string, string>;
  /** A failure that belongs to no field. */
  form?: string;
}

const NO_PROBLEMS: Problems = { fields: {} };

function problemsOf(failure: unknown): Problems {
  if (!(failure instanceof ApiError)) {
    return { fields: {}, form: UNEXPECTED_ERROR };
  }
  if (failure.code === "email_taken") {
    return { fields: { email: messageFor(failure.code) } };
  }
  if (failure.fields) {
    const fields = Object.entries(failure.fields).map(([field, code]) => [field, messageFor(code)]);
    return { fields: Object.fromEntries(fields) };
  }
  return { fields: {}, form: messageFor(failure.code) };
}

/** `/signup`: every account created here is a participant. */
export function SignupPage() {
  const { loading, user, signUp } = useAuth();
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [problems, setProblems] = useState(NO_PROBLEMS);
  const [submitting, setSubmitting] = useState(false);

  if (loading) {
    return null;
  }
  if (user !== null) {
    return <Navigate to={homeFor(user.role)} replace />;
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    setProblems(NO_PROBLEMS);
    setSubmitting(true);
    try {
      await signUp({ name, email, password });
    } catch (failure) {
      setProblems(problemsOf(failure));
      // Everything typed is kept, except the password.
      setPassword("");
      setSubmitting(false);
    }
  }

  return (
    <section className="auth-page">
      <h1>Criar conta</h1>
      <form noValidate onSubmit={(event) => void submit(event)}>
        {problems.form !== undefined && (
          <p className="form-error" role="alert">
            {problems.form}
          </p>
        )}
        <FormField
          name="name"
          label="Nome"
          autoComplete="name"
          value={name}
          onValue={setName}
          error={problems.fields.name}
        />
        <FormField
          name="email"
          label="E-mail"
          type="email"
          autoComplete="email"
          value={email}
          onValue={setEmail}
          error={problems.fields.email}
        />
        <FormField
          name="password"
          label="Senha"
          type="password"
          autoComplete="new-password"
          value={password}
          onValue={setPassword}
          error={problems.fields.password}
        />
        <button type="submit" disabled={submitting}>
          Criar conta
        </button>
      </form>
    </section>
  );
}
