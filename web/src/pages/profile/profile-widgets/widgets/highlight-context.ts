import { createContext, useContext } from "react";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  type HighlightStyle,
} from "../layout/layout-document";

export const HighlightContext = createContext<string>(DEFAULT_HIGHLIGHT_COLOR);

export const HighlightStyleContext = createContext<HighlightStyle>("tones");

export const useHighlight = () => useContext(HighlightContext);

export const useHighlightFlat = () =>
  useContext(HighlightStyleContext) === "flat";
