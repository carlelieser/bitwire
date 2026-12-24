// Checks a method's params against the engine's own schema, api/bitwire-rpc.json,
// so a test of what the window sends fails when the engine would refuse it.
// It reads the parts of JSON Schema that file uses. Test-only.

import document from "../../../../api/bitwire-rpc.json";

type Schema = Record<string, unknown>;

const schemas = (document as unknown as { components: { schemas: Record<string, Schema> } }).components.schemas;
const methods = (document as unknown as { methods: { name: string; params: { name: string; required?: boolean; schema: Schema }[] }[] }).methods;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

function resolved(schema: Schema): Schema {
  const ref = schema["$ref"];
  return typeof ref === "string" ? resolved({ ...schemas[ref.replace("#/components/schemas/", "")], ...Object.fromEntries(Object.entries(schema).filter(([key]) => key !== "$ref")) }) : schema;
}

const TYPES: Record<string, (value: unknown) => boolean> = {
  string: (value) => typeof value === "string",
  integer: (value) => Number.isInteger(value),
  number: (value) => typeof value === "number" && Number.isFinite(value),
  boolean: (value) => typeof value === "boolean",
  null: (value) => value === null,
  array: Array.isArray,
  object: isObject,
};

function isTyped(schema: Schema, value: unknown): boolean {
  const type = schema["type"];
  const types = Array.isArray(type) ? (type as string[]) : typeof type === "string" ? [type] : [];
  return types.length === 0 || types.some((each) => TYPES[each]?.(value) === true);
}

function objectRefusal(schema: Schema, value: Record<string, unknown>, at: string): string | undefined {
  const properties = isObject(schema["properties"]) ? (schema["properties"] as Record<string, Schema>) : {};
  const missing = ((schema["required"] as string[] | undefined) ?? []).find((name) => !(name in value));
  if (missing !== undefined) {
    return `${at}.${missing}`;
  }
  const rest = schema["additionalProperties"];
  for (const [key, each] of Object.entries(value)) {
    const own = properties[key];
    const inner = own ?? (isObject(rest) ? (rest as Schema) : undefined);
    if (inner === undefined && rest === false) {
      return `${at}.${key}`;
    }
    const found = inner === undefined ? undefined : refusal(inner, each, `${at}.${key}`);
    if (found !== undefined) {
      return found;
    }
  }
  return undefined;
}

/** Where `value` breaks `schema`, if anywhere: the path to the first part it refuses. */
export function refusal(raw: Schema, value: unknown, at = "params"): string | undefined {
  const schema = resolved(raw);
  const options = (schema["anyOf"] ?? schema["oneOf"]) as Schema[] | undefined;
  if (options !== undefined && !options.some((option) => refusal(option, value, at) === undefined)) {
    return at;
  }
  const all = (schema["allOf"] as Schema[] | undefined) ?? [];
  const inAll = all.map((each) => refusal(each, value, at)).find((each) => each !== undefined);
  if (inAll !== undefined) {
    return inAll;
  }
  const isListed = !Array.isArray(schema["enum"]) || (schema["enum"] as unknown[]).includes(value);
  if (!isTyped(schema, value) || !isListed || ("const" in schema && schema["const"] !== value)) {
    return at;
  }
  if (Array.isArray(value) && isObject(schema["items"])) {
    const index = value.findIndex((each, n) => refusal(schema["items"] as Schema, each, `${at}[${n}]`) !== undefined);
    return index === -1 ? undefined : refusal(schema["items"] as Schema, value[index], `${at}[${index}]`);
  }
  return isObject(value) && (schema["properties"] !== undefined || schema["additionalProperties"] !== undefined) ? objectRefusal(schema, value, at) : undefined;
}

/** Where `params` break `method`'s params in the engine's schema, if anywhere. */
export function paramsRefusal(method: string, params: unknown): string | undefined {
  const found = methods.find((each) => each.name === method);
  if (found === undefined || !isObject(params)) {
    return method;
  }
  const properties = Object.fromEntries(found.params.map((param) => [param.name, param.schema]));
  const required = found.params.filter((param) => param.required === true).map((param) => param.name);
  return objectRefusal({ properties, required, additionalProperties: false }, params, "params");
}
