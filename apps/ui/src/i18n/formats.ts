// Numbers and dates in a message follow the system's regional format, whatever
// the text's language (P-80 point 2). Their plural forms still follow the
// text's language, which Fluent picks from the bundle's locale.

import { FluentDateTime, FluentNone, FluentNumber, type FluentFunction, type FluentValue, type FluentVariable } from "@fluent/bundle";

/** What a message's arguments may be: text, a number, or a moment. */
export type MessageArgs = Readonly<Record<string, string | number | Date>>;

/** A number shown in the regional format; `undefined` is the runtime's own. */
class RegionalNumber extends FluentNumber {
  readonly region: string | undefined;

  constructor(value: number, opts: Intl.NumberFormatOptions, region: string | undefined) {
    super(value, opts);
    this.region = region;
  }

  override toString(): string {
    return new Intl.NumberFormat(this.region, this.opts).format(this.value);
  }
}

/** A date and time shown in the regional format. */
class RegionalDateTime extends FluentDateTime {
  readonly region: string | undefined;

  constructor(value: number | Date, opts: Intl.DateTimeFormatOptions, region: string | undefined) {
    super(value, opts);
    this.region = region;
  }

  override toString(): string {
    return new Intl.DateTimeFormat(this.region, this.opts).format(this.toNumber());
  }
}

/** The options a message gives `NUMBER()` or `DATETIME()`, unwrapped from Fluent's values. */
function options(named: Record<string, FluentValue>): Record<string, unknown> {
  return Object.fromEntries(Object.entries(named).map(([name, value]) => [name, value.valueOf()]));
}

/** `NUMBER()` and `DATETIME()` as Fluent defines them, formatting in `region`. */
export function regionalFunctions(region: string | undefined): Record<string, FluentFunction> {
  return {
    NUMBER: ([value], named) => (value instanceof FluentNumber ? new RegionalNumber(value.valueOf(), { ...value.opts, ...options(named) }, region) : (value ?? new FluentNone("NUMBER()"))),
    DATETIME: ([value], named) => (value instanceof FluentDateTime ? new RegionalDateTime(value.toNumber(), { ...value.opts, ...options(named) }, region) : (value ?? new FluentNone("DATETIME()"))),
  };
}

/** The arguments as Fluent takes them, with every number and date formatting in `region`. */
export function regionalArgs(args: MessageArgs, region: string | undefined): Record<string, FluentVariable> {
  return Object.fromEntries(Object.entries(args).map(([name, value]) => [name, regional(value, region)]));
}

function regional(value: string | number | Date, region: string | undefined): FluentVariable {
  if (typeof value === "number") {
    return new RegionalNumber(value, {}, region);
  }
  return value instanceof Date ? new RegionalDateTime(value, {}, region) : value;
}
