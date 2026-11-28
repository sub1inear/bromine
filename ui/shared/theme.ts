const VSCODE_THEME_CLASSES = [
  "vscode-light",
  "vscode-dark",
  "vscode-high-contrast",
  "vscode-high-contrast-light",
];
const BUILTIN_THEME_CLASS = "builtin-theme";
const COLOR_PREFIX = "--vscode-";
const LIGHT_SCHEME = "(prefers-color-scheme: light)";

export function inVscode(): boolean {
  return VSCODE_THEME_CLASSES.some((name) => document.body.classList.contains(name));
}

export function applyTheme(): void {
  document.body.classList.toggle(BUILTIN_THEME_CLASS, !inVscode());
}

export function themeColor(name: string): string {
  return getComputedStyle(document.body).getPropertyValue(`${COLOR_PREFIX}${name}`).trim();
}

export function onThemeChange(listener: () => void): () => void {
  const observer = new MutationObserver(listener);
  observer.observe(document.body, { attributes: true, attributeFilter: ["class"] });
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
  const scheme = matchMedia(LIGHT_SCHEME);
  scheme.addEventListener("change", listener);
  return () => {
    observer.disconnect();
    scheme.removeEventListener("change", listener);
  };
}
