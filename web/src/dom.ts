// Elements without a framework.

type Child = Node | string | null | undefined | false;
type Props<T> = Partial<Omit<T, "style" | "dataset">> & { data?: Record<string, string>; aria?: Record<string, string | null> };

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Props<HTMLElementTagNameMap[K]> = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  const { data, aria, ...rest } = props;
  Object.assign(element, rest);
  Object.assign(element.dataset, data);
  for (const [name, value] of Object.entries(aria ?? {})) if (value !== null) element.setAttribute(name === "role" ? name : `aria-${name}`, value);
  element.append(...children.filter((c): c is Node | string => c !== null && c !== undefined && c !== false));
  return element;
}

export function $<T extends HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}
