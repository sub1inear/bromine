export type UiApp = "path" | "scope";

export const STATE_ELEMENT_ID = "bromine-state";

export type UiState = Readonly<Record<string, unknown>>;

export type FromUi =
  | { readonly kind: "ready" }
  | { readonly kind: "message"; readonly message: unknown }
  | { readonly kind: "state"; readonly key: string; readonly value: unknown };

export interface ToUi {
  readonly kind: "message";
  readonly message: unknown;
}
