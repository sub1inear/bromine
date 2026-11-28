export type UiApp = "path" | "scope";

export type FromUi =
  { readonly kind: "ready" } | { readonly kind: "message"; readonly message: unknown };

export interface ToUi {
  readonly kind: "message";
  readonly message: unknown;
}
