declare module "virtual:bitwire-tokens.css";

declare module "virtual:bitwire-catalogue" {
  /** Off a release build: a missing message or argument throws instead of falling back. */
  export const isStrict: boolean;
  /** The catalogue's FTL texts by locale (`src/i18n/catalogueModule.ts`). */
  const sources: Readonly<Record<string, readonly string[]>>;
  export default sources;
}
