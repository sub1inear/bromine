/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

export type Child = Node | string | false | null | undefined;

const ARIA_LABEL = "aria-label";
const LABELLED_BY_TITLE = new Set<string>(["select", "input", "textarea"]);

export interface Props {
  readonly class?: string;
  readonly title?: string;
  readonly onClick?: (event: Event) => void;
  readonly attrs?: Readonly<Record<string, string>>;
}

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (props.class) {
    element.className = props.class;
  }
  if (props.title) {
    element.title = props.title;
    if (LABELLED_BY_TITLE.has(tag)) {
      element.setAttribute(ARIA_LABEL, props.title);
    }
  }
  if (props.onClick) {
    const onClick = props.onClick;
    element.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      onClick(event);
    });
  }
  for (const [key, value] of Object.entries(props.attrs ?? {})) {
    element.setAttribute(key, value);
  }
  for (const child of children) {
    if (child !== false && child !== null && child !== undefined) {
      element.append(child);
    }
  }
  return element;
}

export function icon(name: string, extra = ""): HTMLElement {
  return h("span", { class: `codicon codicon-${name} ${extra}`.trim() });
}

export interface ButtonOptions {
  readonly primary?: boolean;
  readonly title?: string;
  readonly disabled?: boolean;
  readonly class?: string;
}

export function button(
  label: string,
  iconName: string | undefined,
  onClick: () => void,
  options: ButtonOptions = {},
): HTMLButtonElement {
  const classes = ["button", options.primary ? "primary" : "secondary", options.class ?? ""];
  const element = h(
    "button",
    {
      class: classes.join(" ").trim(),
      onClick,
      ...(options.title ? { title: options.title } : {}),
    },
    iconName ? icon(iconName) : null,
    h("span", {}, label),
  );
  element.disabled = options.disabled ?? false;
  return element;
}

export function iconButton(
  iconName: string,
  title: string,
  onClick: () => void,
  disabled = false,
): HTMLButtonElement {
  const element = h(
    "button",
    { class: "icon-button", title, onClick, attrs: { "aria-label": title } },
    icon(iconName),
  );
  element.disabled = disabled;
  return element;
}

export function mount(content: Node[]): void {
  const root = document.getElementById("root");
  root?.replaceChildren(...content);
}
