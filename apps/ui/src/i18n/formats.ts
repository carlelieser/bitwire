// Numbers and dates follow the system's regional format, whatever the text's language; plural forms still follow the text's language.

import { FluentDateTime, FluentNone, FluentNumber, type FluentFunction, type FluentValue, type FluentVariable } from "@fluent/bundle";

export type MessageArgs = Readonly<Record<string, string | number | Date>>;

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

// Fluent's own options, plus `style` for a percentage.
const NUMBER_OPTIONS: readonly string[] = ["unitDisplay", "currencyDisplay", "useGrouping", "minimumIntegerDigits", "minimumFractionDigits", "maximumFractionDigits", "minimumSignificantDigits", "maximumSignificantDigits", "style"];

const DATETIME_OPTIONS: readonly string[] = ["dateStyle", "timeStyle", "fractionalSecondDigits", "dayPeriod", "hour12", "weekday", "era", "year", "month", "day", "hour", "minute", "second", "timeZoneName"];

function options(named: Record<string, FluentValue>, allowed: readonly string[]): Record<string, unknown> {
  return Object.fromEntries(Object.entries(named).flatMap(([name, value]) => (allowed.includes(name) ? [[name, value.valueOf()]] : [])));
}

// A bad argument is an error Fluent records.
function regionalNumber(region: string | undefined): FluentFunction {
  return ([value], named) => {
    if (value instanceof FluentNone) {
      return new FluentNone(`NUMBER(${value.valueOf()})`);
    }
    if (value instanceof FluentNumber) {
      return new RegionalNumber(value.valueOf(), { ...value.opts, ...options(named, NUMBER_OPTIONS) }, region);
    }
    if (value instanceof FluentDateTime) {
      return new RegionalNumber(value.toNumber(), options(named, NUMBER_OPTIONS), region);
    }
    throw new TypeError("Invalid argument to NUMBER");
  };
}

function regionalDateTime(region: string | undefined): FluentFunction {
  return ([value], named) => {
    if (value instanceof FluentNone) {
      return new FluentNone(`DATETIME(${value.valueOf()})`);
    }
    if (value instanceof FluentDateTime || value instanceof FluentNumber) {
      return new RegionalDateTime(value instanceof FluentDateTime ? value.toNumber() : value.valueOf(), options(named, DATETIME_OPTIONS), region);
    }
    throw new TypeError("Invalid argument to DATETIME");
  };
}

export function regionalFunctions(region: string | undefined): Record<string, FluentFunction> {
  return { NUMBER: regionalNumber(region), DATETIME: regionalDateTime(region) };
}

export function regionalArgs(args: MessageArgs, region: string | undefined): Record<string, FluentVariable> {
  return Object.fromEntries(Object.entries(args).map(([name, value]) => [name, regional(value, region)]));
}

function regional(value: string | number | Date, region: string | undefined): FluentVariable {
  if (typeof value === "number") {
    return new RegionalNumber(value, {}, region);
  }
  return value instanceof Date ? new RegionalDateTime(value, {}, region) : value;
}
