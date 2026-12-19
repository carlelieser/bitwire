// Rewrites src/engine/rpc.gen.ts from api/bitwire-rpc.json.

import { readFileSync, writeFileSync } from "node:fs";

import { generate, type OpenRpc } from "../src/engine/codegen.ts";

const document = JSON.parse(readFileSync(new URL("../../../api/bitwire-rpc.json", import.meta.url), "utf8")) as OpenRpc;
writeFileSync(new URL("../src/engine/rpc.gen.ts", import.meta.url), generate(document));
