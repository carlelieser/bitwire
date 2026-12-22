// The fake engine's request options: checked as `job.add`, `job.probe`, and
// `job.update` check them, each entry's own in place of the shared ones,
// and kept only as `job.get` shows them, so no value is ever held.

import type { AddEntry, AddInput, AddOptions, ConflictPolicy, ErrorField, OptionsChange, RequestParams, RequestView } from "../engine/rpc.gen";
import { SLOW_REQUEST_MS } from "./jobs";
import { Refusal, type Values, check, checkCappedLimit, checkConnections, checkDownloadLimit, checkSentTo, referrerOf } from "./requestRules";

/** What one job of a `job.add` takes: its request view, its own limits, and its conflict policy. */
export interface Planned {
  request?: RequestView;
  maxConnections?: number;
  downloadLimit?: number;
  conflict?: ConflictPolicy;
}

/** A job's own limits. */
type Limits = Pick<Planned, "maxConnections" | "downloadLimit">;

/** Runs `step`, placing a refusal's path under `prefix`. */
function within<T>(prefix: string | undefined, step: () => T): T {
  try {
    return step();
  } catch (error) {
    throw error instanceof Refusal ? error.toError(prefix) : error;
  }
}

function valuesOf(params: RequestParams): Values {
  return {
    headers: params.headers ?? [],
    ...(params.cookies === undefined ? {} : { cookies: params.cookies }),
    ...(params.userAgent === undefined ? {} : { userAgent: params.userAgent }),
    ...(params.referrer === undefined ? {} : { referrer: referrerOf(params.referrer) }),
    ...(params.credentials === undefined ? {} : { credentials: params.credentials }),
  };
}

/** A field of `change`: kept when absent, removed when `null`. */
function replaced<T>(current: T | undefined, given: T | null | undefined): T | undefined {
  return given === undefined ? current : (given ?? undefined);
}

function changed(values: Values, change: OptionsChange): Values {
  const referrer = change.referrer === undefined || change.referrer === null ? change.referrer : referrerOf(change.referrer);
  const merged = {
    headers: change.headers ?? values.headers,
    cookies: replaced(values.cookies, change.cookies),
    userAgent: replaced(values.userAgent, change.userAgent),
    referrer: replaced(values.referrer, referrer),
    credentials: replaced(values.credentials, change.credentials),
  };
  return Object.fromEntries(Object.entries(merged).filter(([, value]) => value !== undefined)) as unknown as Values;
}

/** The new values of `change` alone, checked before anything changes. */
function checkChange(change: OptionsChange): void {
  check(changed({ headers: [] }, change));
  checkConnections(change.maxConnections);
  checkDownloadLimit(change.downloadLimit);
}

function cookieNames(cookies: string): RequestView["cookies"] {
  const pairs = cookies
    .split(";")
    .map((pair) => pair.trim())
    .filter((pair) => pair.length > 0);
  const names = pairs.flatMap((pair) => {
    const name = pair.split("=", 1)[0]?.trim() ?? "";
    return pair.includes("=") && name.length > 0 ? [name] : [];
  });
  return { count: pairs.length, names };
}

/** `job.get`'s view of `values`: names and counts, and the referrer's origin alone. */
function viewOf(values: Values): RequestView | undefined {
  const view: RequestView = {
    ...(values.userAgent === undefined ? {} : { userAgent: values.userAgent }),
    ...(values.referrer === undefined ? {} : { referrerOrigin: new URL(values.referrer).origin }),
    ...(values.headers.length === 0 ? {} : { headerNames: values.headers.map((header) => header.name) }),
    ...(values.cookies === undefined ? {} : { cookies: cookieNames(values.cookies) }),
    ...(values.credentials === undefined ? {} : { credentials: { scheme: values.credentials.scheme, allowUnencrypted: values.credentials.allowUnencrypted ?? false } }),
  };
  return Object.keys(view).length === 0 ? undefined : view;
}

/** The secrets a job's view shows it holds, in the order the engine names them. */
const HELD: readonly (readonly [ErrorField, (view: RequestView) => boolean])[] = [
  ["cookies", (view) => view.cookies !== undefined],
  ["headers", (view) => view.headerNames !== undefined],
  ["credentials", (view) => view.credentials !== undefined],
];

/** `job.probe`'s options for `input`, refused as the engine refuses them. */
export function checkProbe(options: RequestParams | undefined, input: string): void {
  within("options", () => {
    const values = valuesOf(options ?? {});
    check(values);
  });
  checkLinkLogin(input, "input");
  within("options", () => checkSentTo(valuesOf(options ?? {}).credentials, input));
}

/** Refuses a login `link` holds that the engine could not send, at `path`, the link's own place in the params. */
function checkLinkLogin(link: string, path: string): void {
  const login = loginOf(link);
  if (login === undefined) {
    return;
  }
  try {
    check({ headers: [], credentials: login });
  } catch (error) {
    throw error instanceof Refusal ? new Refusal(error.field, path, error.reason).toError() : error;
  }
}

/** The options bound to one origin, in the order the engine checks them. */
const SECRETS: readonly (readonly [ErrorField, (options: AddOptions) => boolean, (own: OptionsChange) => boolean])[] = [
  ["cookies", (options) => options.cookies !== undefined, (own) => own.cookies !== undefined],
  ["headers", (options) => (options.headers?.length ?? 0) > 0, (own) => own.headers !== undefined],
  ["credentials", (options) => options.credentials !== undefined, (own) => own.credentials !== undefined],
];

const ownOf = (input: AddInput): OptionsChange | undefined => (typeof input === "string" ? undefined : input.options);
const inputOf = (input: AddInput): string => (typeof input === "string" ? input : input.input);

/** A link's origin; anything without one is its own. */
function originOf(input: string): string | symbol {
  const origin = URL.parse(input)?.origin;
  return origin === undefined || origin === "null" ? Symbol(input) : origin;
}

/** Refuses shared cookies, headers, or credentials that inputs of more than one origin would take. */
function checkOrigins(inputs: readonly AddInput[], options: AddOptions): void {
  for (const [field, isShared, isReplaced] of SECRETS) {
    const inheriting = inputs.filter((input) => isShared(options) && !isReplaced(ownOf(input) ?? {}));
    if (new Set(inheriting.map((input) => originOf(inputOf(input)))).size > 1) {
      throw new Refusal(field, field, `the shared ${field} would reach more than one site; give each input its own`);
    }
  }
}

/** Refuses `to` as a job's new link when it is on another origin than `from` while the job holds secrets, as `job.refreshSource` does. */
export function checkMoved(view: RequestView | undefined, from: string, to: string): void {
  const held = HELD.find(([, isHeld]) => view !== undefined && isHeld(view))?.[0];
  if (held === undefined || originOf(from) === originOf(to)) {
    return;
  }
  throw new Refusal(held, held, `the secrets saved as the job's ${held} reach only the site they were given for; clear them before giving a link on another site`).toError();
}

/** The user name and password a link holds, as credentials that may go over `http` only when the link is `http`. */
function loginOf(input: string): Values["credentials"] {
  const url = URL.parse(input);
  if (url === null || url.username === "") {
    return undefined;
  }
  const decode = (text: string) => decodeURIComponent(text);
  return { scheme: "password", userName: decode(url.username), password: decode(url.password), allowUnencrypted: url.protocol === "http:" };
}

/** `entry` without the user name and password its link holds, as the engine stores and reports it. */
export function withoutLogin(entry: AddEntry): AddEntry {
  const url = URL.parse(entry.input);
  if (url === null || (url.username === "" && url.password === "")) {
    return entry;
  }
  url.username = "";
  url.password = "";
  return { ...entry, input: url.href };
}

function planned(values: Values, limits: Limits, conflict: ConflictPolicy | undefined): Planned {
  const request = viewOf(values);
  const { maxConnections, downloadLimit } = limits;
  return { ...(request === undefined ? {} : { request }), ...(maxConnections === undefined ? {} : { maxConnections }), ...(downloadLimit === undefined ? {} : { downloadLimit }), ...(conflict === undefined ? {} : { conflict }) };
}

const nameOf = (input: AddInput): string | undefined => (typeof input === "string" ? undefined : input.name);

/** Refuses `overwrite` for an input without its own name, where the `overwrite` is, as the engine does. */
function checkOverwrite(input: AddInput, index: number, options: AddOptions): void {
  const own = ownOf(input)?.conflict;
  if ((own ?? options.conflict) !== "overwrite" || nameOf(input) !== undefined) {
    return;
  }
  const where = own === undefined ? "options" : `inputs[${index}].options`;
  throw new Refusal("conflict", "conflict", "overwrite needs the file's name, so the file it replaces is known").toError(where);
}

/** What each input of a `job.add` takes, or the refusal the engine would send for the first it refuses. */
export function planAdd(inputs: readonly AddInput[], options: AddOptions = {}): Planned[] {
  const shared = within("options", () => {
    const values = valuesOf(options);
    check(values);
    checkConnections(options.maxConnections);
    checkDownloadLimit(options.downloadLimit);
    checkOrigins(inputs, options);
    return values;
  });
  inputs.forEach((input, index) => checkOverwrite(input, index, options));
  inputs.forEach((input, index) => checkLinkLogin(inputOf(input), typeof input === "string" ? `inputs[${index}]` : `inputs[${index}].input`));
  return inputs.map((input, index) => {
    const own = ownOf(input);
    const isShared = own?.credentials === undefined;
    const values = within(`inputs[${index}].options`, () => {
      if (own === undefined) {
        return shared;
      }
      checkChange(own);
      checkCappedLimit(inputOf(input), own.downloadLimit);
      const merged = changed(shared, own);
      check(merged);
      return merged;
    });
    within(isShared ? "options" : `inputs[${index}].options`, () => checkSentTo(values.credentials, inputOf(input)));
    const login = loginOf(inputOf(input));
    const signed = values.credentials === undefined && login !== undefined ? { ...values, credentials: login } : values;
    const limits =
      own === undefined
        ? { maxConnections: options.maxConnections, downloadLimit: options.downloadLimit }
        : { maxConnections: replaced(options.maxConnections, own.maxConnections), downloadLimit: replaced(options.downloadLimit, own.downloadLimit) };
    return planned(signed, limits, own?.conflict ?? options.conflict);
  });
}

/** Refuses `job.update`'s request options and limits as the engine does, before anything changes; credentials for the job's `input` too. */
export function checkUpdate(change: OptionsChange, input?: string): void {
  within(undefined, () => {
    checkChange(change);
    if (input !== undefined) {
      checkSentTo(change.credentials ?? undefined, input);
    }
  });
}

/** A job's view after `job.update`'s `change`; the fake keeps no values, so a kept option keeps its names. */
export function updatedView(current: RequestView | undefined, change: OptionsChange): RequestView | undefined {
  checkUpdate(change);
  const values = changed({ headers: [] }, change);
  const fresh = viewOf(values) ?? {};
  const keep = <Key extends keyof RequestView>(key: Key, given: unknown) => (given === undefined ? current?.[key] : fresh[key]);
  const view: RequestView = {
    userAgent: keep("userAgent", change.userAgent),
    referrerOrigin: keep("referrerOrigin", change.referrer),
    headerNames: keep("headerNames", change.headers),
    cookies: keep("cookies", change.cookies),
    credentials: keep("credentials", change.credentials),
  } as RequestView;
  const shown = Object.fromEntries(Object.entries(view).filter(([, value]) => value !== undefined)) as RequestView;
  return Object.keys(shown).length === 0 ? undefined : shown;
}

/** Jobs whose reads of their request options answer late, as a keychain that takes a while does. */
export class SlowRequestReads {
  private readonly slow: ReadonlySet<string>;

  constructor(ids: readonly string[] = []) {
    this.slow = new Set(ids);
  }

  /** Answers when the options can be read: `SLOW_REQUEST_MS` for a slow job, on each visit to it. */
  async ready(id: string): Promise<void> {
    if (this.slow.has(id)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_REQUEST_MS));
    }
  }
}
