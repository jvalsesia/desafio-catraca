/** Typed calls to `/api/auth/*`. */
import { ApiError, apiGet, apiPost } from "./client";

export type Role = "participant" | "organizer";

export interface User {
  id: string;
  name: string;
  email: string;
  role: Role;
}

export interface Credentials {
  email: string;
  password: string;
}

export interface NewAccount extends Credentials {
  name: string;
}

interface UserBody {
  user: User;
}

/** The account of the current session, or `null` for a visitor. */
export async function getMe(): Promise<User | null> {
  try {
    return (await apiGet<UserBody>("/api/auth/me")).user;
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      return null;
    }
    throw error;
  }
}

/** Creates a participant account and logs it in. */
export async function signUp(account: NewAccount): Promise<User> {
  return (await apiPost<UserBody>("/api/auth/signup", account)).user;
}

export async function logIn(credentials: Credentials): Promise<User> {
  return (await apiPost<UserBody>("/api/auth/login", credentials)).user;
}

export function logOut(): Promise<void> {
  return apiPost<void>("/api/auth/logout");
}
