import { useFeature } from "./use-feature";

export function useInstantGamingFeature() {
  const { isFeatureEnabled, isFeaturesLoaded, Feature } = useFeature();

  return {
    isEnabled: isFeatureEnabled(Feature.InstantGaming),
    isLoaded: isFeaturesLoaded,
  };
}
