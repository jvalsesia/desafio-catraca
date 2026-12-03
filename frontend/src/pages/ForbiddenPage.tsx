import { Link } from "react-router";
import type { Role } from "../api/auth";

const TITLES: Record<Role, string> = {
  organizer: "Acesso restrito a organizadores",
  participant: "Acesso restrito a participantes",
};

/** The 403 page of an area reserved to `role`. */
export function ForbiddenPage({ role }: { role: Role }) {
  return (
    <section>
      <h1>{TITLES[role]}</h1>
      <p>
        <Link to="/">Voltar para a vitrine</Link>
      </p>
    </section>
  );
}
