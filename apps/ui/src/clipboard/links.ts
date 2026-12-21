// What counts as a copied link (FEATURES F-1.2): text that is only links to
// files of the extensions the user listed.

export interface CopiedLink {
  /** The address as copied. */
  url: string;
  filename: string;
  host: string;
}

const SCHEMES: ReadonlySet<string> = new Set(["http:", "https:", "ftp:", "ftps:", "sftp:"]);
/** A longer text is not a few links. */
const MAX_LENGTH = 64 * 1024;
const MAX_LINKS = 100;

function decoded(segment: string): string {
  try {
    return decodeURIComponent(segment);
  } catch (error) {
    if (error instanceof URIError) {
      return segment;
    }
    throw error;
  }
}

function filenameOf(url: URL): string {
  const segment = url.pathname.split("/").filter((part) => part !== "").pop();
  return segment === undefined ? "" : decoded(segment);
}

function extensionOf(filename: string): string {
  const dot = filename.lastIndexOf(".");
  return dot < 0 ? "" : filename.slice(dot + 1).toLowerCase();
}

function linkOf(line: string, extensions: ReadonlySet<string>): CopiedLink | undefined {
  const url = URL.parse(line);
  if (url === null || !SCHEMES.has(url.protocol) || url.host === "") {
    return undefined;
  }
  const filename = filenameOf(url);
  return extensions.has(extensionOf(filename)) ? { url: line, filename, host: url.host } : undefined;
}

/**
 * The links in `text`, one per line, each once. The clipboard counts only
 * when every line is such a link; any other text is left alone.
 */
export function copiedLinks(text: string, extensions: readonly string[]): CopiedLink[] {
  const lines = text.length > MAX_LENGTH ? [] : text.split(/\r?\n/).map((line) => line.trim()).filter((line) => line !== "");
  const wanted = new Set(extensions.map((extension) => extension.toLowerCase()));
  const links = lines.map((line) => linkOf(line, wanted));
  const isOnlyLinks = lines.length > 0 && lines.length <= MAX_LINKS && links.every((link) => link !== undefined);
  const found = isOnlyLinks ? (links as CopiedLink[]) : [];
  return found.filter((link, index) => found.findIndex((other) => other.url === link.url) === index);
}
