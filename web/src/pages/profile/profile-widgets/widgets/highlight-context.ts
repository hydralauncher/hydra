import { createContext, useContext } from "react";
import { DEFAULT_HIGHLIGHT_COLOR } from "../layout/layout-document";

export const HighlightContext = createContext<string>(DEFAULT_HIGHLIGHT_COLOR);

export const useHighlight = () => useContext(HighlightContext);
