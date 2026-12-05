import type { ReactNode } from "react";
import { Navigate } from "react-router-dom";

/**
 * Renders a page only on Linux. Elsewhere a direct link (or restored
 * location) to it goes back to the home page instead.
 */
export function LinuxOnlyRoute({
  children,
}: Readonly<{ children: ReactNode }>) {
  if (window.electron.platform !== "linux") return <Navigate to="/" replace />;
  return children;
}
