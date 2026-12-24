declare module "virtual:bitwire-tokens.css";

declare module "virtual:bitwire-catalogue" {
  /** The catalogue's FTL texts by locale (`src/i18n/catalogueModule.ts`). */
  const sources: Readonly<Record<string, readonly string[]>>;
  export default sources;
}
