import axios, { AxiosError, type AxiosRequestConfig } from "axios";
import { SubscriptionRequiredError, UserNotLoggedInError } from "@shared";

import { env } from "./env";

export interface HydraApiOptions {
  params?: unknown;
  needsAuth?: boolean;
  needsSubscription?: boolean;
  ifModifiedSince?: Date;
  ifNoneMatch?: string;
  acceptedStatuses?: number[];
  timeout?: number;
  signal?: AbortSignal;
}

export interface HydraApiBodyOptions extends HydraApiOptions {
  data?: unknown;
}

/** The error an API call rejects with: the API's message, status and code. */
export class HydraApiError extends Error {
  constructor(
    message: string,
    readonly status: number | null,
    readonly code: string | null,
    readonly data: unknown = null
  ) {
    super(message);
    this.name = "HydraApiError";
  }
}

interface SessionHooks {
  isSignedIn: () => boolean;
  hasActiveSubscription: () => boolean;
  refreshSubscription: () => Promise<void>;
  onUnauthorized: () => void;
}

let hooks: SessionHooks = {
  isSignedIn: () => false,
  hasActiveSubscription: () => false,
  refreshSubscription: async () => {},
  onUnauthorized: () => {},
};

export const bindSession = (sessionHooks: SessionHooks) => {
  hooks = sessionHooks;
};

// The session lives in an HttpOnly cookie on the API host, so every request
// carries credentials and no token is ever visible to page scripts.
export const http = axios.create({
  baseURL: env.apiUrl,
  withCredentials: true,
});

type MutationListener = (url: string) => void;

const mutationListeners = new Set<MutationListener>();

export const onHydraApiMutation = (listener: MutationListener) => {
  mutationListeners.add(listener);
  return () => {
    mutationListeners.delete(listener);
  };
};

const READ_METHODS = new Set(["get", "head", "options"]);

http.interceptors.response.use((response) => {
  const method = response.config.method?.toLowerCase() ?? "get";
  if (!READ_METHODS.has(method)) {
    const url = response.config.url ?? "";
    mutationListeners.forEach((listener) => listener(url));
  }
  return response;
});

const toError = (error: unknown): Error => {
  if (error instanceof HydraApiError) return error;
  if (error instanceof AxiosError) {
    const message = (error.response?.data as { message?: unknown } | undefined)
      ?.message;
    if (typeof message === "string") {
      return new HydraApiError(
        message,
        error.response?.status ?? null,
        error.code ?? null,
        error.response?.data
      );
    }
    if (!error.response) {
      return new HydraApiError(
        `Request failed with ${error.code ?? "ERR_NETWORK"} ${error.message}`,
        null,
        error.code ?? null
      );
    }
    return new HydraApiError(
      error.message,
      error.response.status,
      error.code ?? null
    );
  }
  if (error instanceof Error) return error;
  return new Error("hydra-api-call-failed");
};

const validate = async (options?: HydraApiOptions) => {
  const needsAuth = options?.needsAuth !== false;
  if (needsAuth && !hooks.isSignedIn()) throw new UserNotLoggedInError();
  if (options?.needsSubscription && !hooks.hasActiveSubscription()) {
    await hooks.refreshSubscription();
    if (!hooks.hasActiveSubscription()) throw new SubscriptionRequiredError();
  }
};

const requestConfig = (options?: HydraApiOptions): AxiosRequestConfig => ({
  timeout: options?.timeout,
  signal: options?.signal,
  ...(options?.acceptedStatuses
    ? {
        validateStatus: (status: number) =>
          status !== 401 &&
          (options.acceptedStatuses?.includes(status) ?? false),
      }
    : {}),
});

const run = async <T>(
  options: HydraApiOptions | undefined,
  request: () => Promise<T>
): Promise<T> => {
  await validate(options);
  try {
    return await request();
  } catch (error) {
    if (
      options?.needsAuth !== false &&
      error instanceof AxiosError &&
      error.response?.status === 401
    ) {
      hooks.onUnauthorized();
    }
    throw toError(error);
  }
};

const conditionalHeaders = (options?: HydraApiOptions) => ({
  ...(options?.ifModifiedSince
    ? { "Hydra-If-Modified-Since": options.ifModifiedSince.toUTCString() }
    : {}),
  ...(options?.ifNoneMatch ? { "If-None-Match": options.ifNoneMatch } : {}),
});

export const hydraApi = {
  get: <T = any>(url: string, options?: HydraApiOptions) =>
    run(options, () =>
      http
        .get<T>(url, {
          ...requestConfig(options),
          params: options?.params,
          headers: conditionalHeaders(options),
        })
        .then((response) => response.data)
    ),

  getResponse: <T = unknown>(url: string, options?: HydraApiOptions) =>
    run(options, () =>
      http
        .get<T>(url, {
          ...requestConfig(options),
          params: options?.params,
          headers: conditionalHeaders(options),
        })
        .then((response) => ({ status: response.status, data: response.data }))
    ),

  post: <T = any>(url: string, options?: HydraApiBodyOptions) =>
    run(options, () =>
      http
        .post<T>(url, options?.data, requestConfig(options))
        .then((response) => response.data)
    ),

  postResponse: <T = unknown>(url: string, options?: HydraApiBodyOptions) =>
    run(options, () =>
      http
        .post<T>(url, options?.data, requestConfig(options))
        .then((response) => ({ status: response.status, data: response.data }))
    ),

  put: <T = any>(url: string, options?: HydraApiBodyOptions) =>
    run(options, () =>
      http
        .put<T>(url, options?.data, requestConfig(options))
        .then((response) => response.data)
    ),

  patch: <T = any>(url: string, options?: HydraApiBodyOptions) =>
    run(options, () =>
      http
        .patch<T>(url, options?.data, requestConfig(options))
        .then((response) => response.data)
    ),

  delete: <T = any>(url: string, options?: HydraApiOptions) =>
    run(options, () =>
      http
        .delete<T>(url, { ...requestConfig(options), params: options?.params })
        .then((response) => response.data)
    ),
};

export type HydraApiClient = typeof hydraApi;
