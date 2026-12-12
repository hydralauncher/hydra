import { hydraApi, type HydraApiOptions } from "../../hydra-api";
import {
  getCurrentUser,
  hasActiveSubscription,
  isSignedIn,
} from "../../session";

export type { HydraApiOptions };

export interface HydraApiAuthContext {
  userId: string;
  generation: number;
}

/**
 * A static HydraApi over the browser client, for the services in
 * `platform/main`.
 */
export class HydraApi {
  static isLoggedIn() {
    return isSignedIn();
  }

  static hasActiveSubscription() {
    return hasActiveSubscription();
  }

  static getAuthContext(): HydraApiAuthContext | null {
    const user = getCurrentUser();
    return user ? { userId: user.id, generation: 0 } : null;
  }

  static isAuthContextCurrent(context: HydraApiAuthContext) {
    return getCurrentUser()?.id === context.userId;
  }

  static get<T = any>(
    url: string,
    params?: unknown,
    options?: HydraApiOptions
  ) {
    return hydraApi.get<T>(url, { ...options, params });
  }

  static getResponse<T = any>(
    url: string,
    params?: unknown,
    options?: HydraApiOptions
  ) {
    return hydraApi.getResponse<T>(url, { ...options, params });
  }

  static post<T = any>(url: string, data?: unknown, options?: HydraApiOptions) {
    return hydraApi.post<T>(url, { ...options, data });
  }

  static put<T = any>(url: string, data?: unknown, options?: HydraApiOptions) {
    return hydraApi.put<T>(url, { ...options, data });
  }

  static patch<T = any>(
    url: string,
    data?: unknown,
    options?: HydraApiOptions
  ) {
    return hydraApi.patch<T>(url, { ...options, data });
  }

  static delete<T = any>(url: string, options?: HydraApiOptions) {
    return hydraApi.delete<T>(url, options);
  }
}
