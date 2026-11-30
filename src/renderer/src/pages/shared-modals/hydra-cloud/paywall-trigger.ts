import type { HydraCloudFeature } from "@types";

/**
 * Why the Cloud paywall was opened, for `cloud_paywall_viewed.trigger`.
 * Known values from the analytics spec: achievements, saves, cta, direct.
 * Features that don't map to those are sent as themselves.
 */
export function paywallTrigger(feature: HydraCloudFeature | undefined): string {
  if (feature === "achievements" || feature === "achievements-points") {
    return "achievements";
  }

  if (feature === "backup") {
    return "saves";
  }

  if (feature) {
    return feature;
  }

  return "direct";
}
