// Turns the tokens into CSS custom properties. Vite serves the result as
// `virtual:bitwire-tokens.css`, so no stylesheet repeats a raw value.

import { shared, themed, typeStyles, type Theme, type TokenValue } from "./tokens.ts";

function value(token: TokenValue): string {
  return typeof token === "string" ? token : `var(--${token.alias})`;
}

function declarations(theme: Theme): string {
  return Object.entries(themed)
    .map(([name, values]) => `  --${name}: ${value(values[theme])};`)
    .join("\n");
}

function sharedDeclarations(): string {
  const plain = Object.entries(shared).map(([name, raw]) => `  --${name}: ${raw};`);
  const type = Object.entries(typeStyles).flatMap(([name, style]) => [
    `  --type-${name}-family: var(--${style.family});`,
    `  --type-${name}-size: ${style.size};`,
    `  --type-${name}-line: ${style.line};`,
    `  --type-${name}-weight: ${style.weight};`,
    `  --type-${name}-tracking: ${style.tracking ?? "normal"};`,
  ]);
  return [...plain, ...type].join("\n");
}

/**
 * Light by default, dark when the system asks for it, and either one when
 * `data-theme` on the root element overrides the system setting.
 */
export function tokenCss(): string {
  const light = declarations("light");
  const dark = declarations("dark");
  return [
    `:root {\n${sharedDeclarations()}\n${light}\n  color-scheme: light;\n}`,
    `@media (prefers-color-scheme: dark) {\n  :root:not([data-theme="light"]) {\n${dark}\n  color-scheme: dark;\n  }\n}`,
    `:root[data-theme="dark"] {\n${dark}\n  color-scheme: dark;\n}`,
  ].join("\n\n");
}
