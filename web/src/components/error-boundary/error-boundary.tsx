import { Component } from "react";
import type { ErrorInfo, ReactNode } from "react";

import { logger } from "../../logger";
import { reportRenderError } from "../../services/analytics";
import { ErrorFallback } from "./error-fallback";

export interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
  componentStack?: string;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    reportRenderError(error);
    logger.uncaught("Unhandled render error", error, info.componentStack);
    this.setState({ componentStack: info.componentStack ?? undefined });
  }

  render() {
    const { error, componentStack } = this.state;

    if (error) {
      return <ErrorFallback error={error} componentStack={componentStack} />;
    }

    return this.props.children;
  }
}
