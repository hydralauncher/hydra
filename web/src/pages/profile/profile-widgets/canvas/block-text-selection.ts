const prevent = (event: Event) => event.preventDefault();

export function blockTextSelection() {
  document.addEventListener("selectstart", prevent, true);
  return () => document.removeEventListener("selectstart", prevent, true);
}
