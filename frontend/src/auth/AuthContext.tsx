import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import * as authApi from "../api/auth";
import type { Credentials, NewAccount, User } from "../api/auth";

export interface Auth {
  /** True until the first answer about the current session arrives. */
  loading: boolean;
  /** `null` for a visitor. */
  user: User | null;
  signUp: (account: NewAccount) => Promise<User>;
  logIn: (credentials: Credentials) => Promise<User>;
  logOut: () => Promise<void>;
  /** Asks the backend again, e.g. after a `401` revealed an expired session. */
  refresh: () => Promise<void>;
}

interface Session {
  loading: boolean;
  user: User | null;
}

const AuthContext = createContext<Auth | null>(null);

/** Who is logged in, loaded once at startup and kept by the auth actions. */
export function AuthProvider({ children }: { children: ReactNode }) {
  const [session, setSession] = useState<Session>({ loading: true, user: null });
  // Bumped by every sign-up, login and logout, so that the answer to a question
  // asked before the change is discarded.
  const changes = useRef(0);

  const refresh = useCallback(async () => {
    const asked = changes.current;
    let answer: (previous: Session) => Session;
    try {
      const user = await authApi.getMe();
      answer = () => ({ loading: false, user });
    } catch {
      // No answer (network, server): keep what was known.
      answer = (previous) => ({ loading: false, user: previous.user });
    }
    if (asked === changes.current) {
      setSession(answer);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const become = useCallback((user: User | null) => {
    changes.current += 1;
    setSession({ loading: false, user });
  }, []);

  const auth = useMemo<Auth>(
    () => ({
      ...session,
      refresh,
      async signUp(account) {
        const user = await authApi.signUp(account);
        become(user);
        return user;
      },
      async logIn(credentials) {
        const user = await authApi.logIn(credentials);
        become(user);
        return user;
      },
      async logOut() {
        await authApi.logOut();
        become(null);
      },
    }),
    [session, refresh, become],
  );

  return <AuthContext.Provider value={auth}>{children}</AuthContext.Provider>;
}

export function useAuth(): Auth {
  const auth = useContext(AuthContext);
  if (auth === null) {
    throw new Error("useAuth must be used inside <AuthProvider>");
  }
  return auth;
}
