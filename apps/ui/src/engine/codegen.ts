// Builds `rpc.gen.ts` from the engine's OpenRPC document
// (api/bitwire-rpc.json). Pure, so the staleness test can run it.

export interface Schema {
  $ref?: string;
  type?: string | string[];
  description?: string;
  properties?: Record<string, Schema>;
  additionalProperties?: Schema;
  required?: string[];
  items?: Schema;
  enum?: unknown[];
  const?: unknown;
  anyOf?: Schema[];
  oneOf?: Schema[];
  /** An optional field that also takes `null`, which clears the value. */
  "x-clearable"?: boolean;
}

interface Param {
  name: string;
  required: boolean;
  schema: Schema;
}

interface Method {
  name: string;
  summary: string;
  params: Param[];
  result: { schema: Schema };
}

export interface OpenRpc {
  methods: Method[];
  "x-notifications": { name: string; params: Schema }[];
  components: { schemas: Record<string, Schema> };
}

const HEADER = `// Generated from api/bitwire-rpc.json by \`pnpm gen:rpc\`; do not edit.

export interface RpcCaller {
  call(method: string, params?: unknown): Promise<unknown>;
}
`;

export function generate(document: OpenRpc): string {
  const types = Object.entries(document.components.schemas).map(([name, schema]) => declaration(name, schema));
  const params = document.methods.filter((method) => method.params.length > 0).map(paramsDeclaration);
  return [HEADER, ...types, ...params, events(document), client(document)].join("\n");
}

/** `job.add` becomes `JobAdd`. */
function pascal(method: string): string {
  return method
    .split(/[._]/)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join("");
}

/** `job.add` becomes `jobAdd`. */
function camel(method: string): string {
  const name = pascal(method);
  return name.charAt(0).toLowerCase() + name.slice(1);
}

function docComment(text: string | undefined, indent: string): string {
  if (text === undefined) {
    return "";
  }
  const lines = text.split("\n").map((line) => `${indent} * ${line}`.trimEnd());
  return `${indent}/**\n${lines.join("\n")}\n${indent} */\n`;
}

function declaration(name: string, schema: Schema): string {
  const comment = docComment(schema.description, "");
  if (schema.properties === undefined) {
    return `${comment}export type ${name} = ${typeOf(schema)};\n`;
  }
  const variants = schema.anyOf ?? schema.oneOf;
  if (variants !== undefined) {
    return `${comment}export type ${name} = ${objectBody(schema, "")} & (${variants.map(typeOf).join(" | ")});\n`;
  }
  return `${comment}export interface ${name} ${objectBody(schema, "")}\n`;
}

function objectBody(schema: Schema, indent: string): string {
  const required = new Set(schema.required ?? []);
  const fields = Object.entries(schema.properties ?? {}).map(([field, property]) => {
    const isRequired = required.has(field);
    const isNullKept = isRequired || property["x-clearable"] === true;
    const type = isNullKept ? typeOf(property) : typeOf(withoutNull(property));
    const comment = docComment(property.description, `${indent}  `);
    return `${comment}${indent}  ${propertyName(field)}${isRequired ? "" : "?"}: ${type};`;
  });
  return `{\n${fields.join("\n")}\n${indent}}`;
}

/** Quotes keys that are not identifiers, such as `"connections.per_job"`. */
export function propertyName(field: string): string {
  return /^[A-Za-z_$][\w$]*$/.test(field) ? field : JSON.stringify(field);
}

/** Optional fields are omitted rather than null on the wire, unless null clears them. */
function withoutNull(schema: Schema): Schema {
  if (Array.isArray(schema.type)) {
    const types = schema.type.filter((type) => type !== "null");
    return { ...schema, type: types.length === 1 ? types[0] : types };
  }
  const variants = schema.anyOf ?? schema.oneOf;
  if (variants !== undefined) {
    const kept = variants.filter((variant) => variant.type !== "null");
    return kept.length === 1 && kept[0] !== undefined ? kept[0] : { anyOf: kept };
  }
  return schema;
}

export function typeOf(schema: Schema): string {
  if (schema.$ref !== undefined) {
    return schema.$ref.split("/").pop() ?? "unknown";
  }
  if (schema.const !== undefined) {
    return JSON.stringify(schema.const);
  }
  if (schema.enum !== undefined) {
    return schema.enum.map((value) => JSON.stringify(value)).join(" | ");
  }
  const variants = schema.anyOf ?? schema.oneOf;
  if (variants !== undefined) {
    return variants.map(typeOf).join(" | ");
  }
  if (Array.isArray(schema.type)) {
    return schema.type.map((type) => typeOf({ ...schema, type })).join(" | ");
  }
  switch (schema.type) {
    case "string":
      return "string";
    case "integer":
    case "number":
      return "number";
    case "boolean":
      return "boolean";
    case "null":
      return "null";
    case "array":
      return `${wrap(typeOf(schema.items ?? {}))}[]`;
    case "object":
      return schema.properties === undefined ? `Record<string, ${typeOf(schema.additionalProperties ?? {})}>` : objectBody(schema, "");
    default:
      return "unknown";
  }
}

function wrap(type: string): string {
  return type.includes(" | ") ? `(${type})` : type;
}

function paramsDeclaration(method: Method): string {
  const properties: Record<string, Schema> = {};
  for (const param of method.params) {
    properties[param.name] = param.schema;
  }
  const required = method.params.filter((param) => param.required).map((param) => param.name);
  const schema = { properties, required, description: `\`${method.name}\` params.` };
  return declaration(`${pascal(method.name)}Params`, schema);
}

function events(document: OpenRpc): string {
  const entries = document["x-notifications"].map((event) => `  "${event.name}": ${typeOf(event.params)};`);
  return `/** Notifications pushed after \`events.subscribe\`, by name. */\nexport interface EngineEvents {\n${entries.join("\n")}\n}\n`;
}

function client(document: OpenRpc): string {
  const methods = document.methods.map((method) => {
    const result = typeOf(method.result.schema);
    const hasParams = method.params.length > 0;
    const isOptional = method.params.every((param) => !param.required);
    const signature = hasParams ? `params: ${pascal(method.name)}Params${isOptional ? " = {}" : ""}` : "";
    const args = hasParams ? `"${method.name}", params` : `"${method.name}"`;
    const body = `    return this.caller.call(${args}) as Promise<${result}>;`;
    return `${docComment(method.summary, "  ")}  ${camel(method.name)}(${signature}): Promise<${result}> {\n${body}\n  }`;
  });
  const constructor = "  private readonly caller: RpcCaller;\n\n  constructor(caller: RpcCaller) {\n    this.caller = caller;\n  }";
  return `/** One typed method per engine call. */\nexport class EngineApi {\n${constructor}\n\n${methods.join("\n\n")}\n}\n`;
}
