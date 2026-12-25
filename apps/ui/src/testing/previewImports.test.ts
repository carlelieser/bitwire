import { describe, expect, it } from "vitest";

import { previewImporters } from "./previewImports";

const SOURCES = import.meta.glob<string>(["../**/*.ts", "../**/*.tsx"], { query: "?raw", import: "default", eager: true });

/** The bundler writes a file beside this one as `./name`, and the rest as `../folder/name`. */
const files = Object.fromEntries(Object.entries(SOURCES).map(([path, text]) => [path.replace(/^\.\.\//, "src/").replace(/^\.\//, "src/testing/"), text]));

describe("the files that reach into the dev-only preview", () => {
  it.each([
    ["a static import", 'import { FakeEngine } from "./preview/engine";\nexport const a = FakeEngine;', "src/a.ts imports ./preview/engine"],
    ["a static import of a module that never touches the marker", 'import { x } from "../preview/fakeSettings";\nexport const a = x;', "src/jobs/a.ts imports ../preview/fakeSettings"],
    ["an export from", 'export * from "./preview/engine";', "src/a.ts imports ./preview/engine"],
    ["a named export from", 'export { x } from "../preview/x";', "src/jobs/a.ts imports ../preview/x"],
    ["a dynamic import", 'export const a = () => import("./preview/engine");', "src/a.ts imports ./preview/engine"],
    ["a require", 'export const a = require("./preview/engine");', "src/a.ts imports ./preview/engine"],
    ["the preview folder itself", 'import { x } from "./preview";\nexport const a = x;', "src/a.ts imports ./preview"],
    ["an import = require", 'import x = require("./preview/engine");\nexport const a = x;', "src/a.ts imports ./preview/engine"],
    ["a template-literal dynamic import", "export const a = (n: string) => import(`./preview/${n}`);", "src/a.ts imports ./preview/"],
    ["an import.meta.glob of a preview path", 'export const a = import.meta.glob("./preview/*.ts");', "src/a.ts imports ./preview/*.ts"],
    ["an import.meta.glob array holding one", 'export const a = import.meta.glob(["./x.ts", "!./preview/*.ts"]);', "src/a.ts imports ./preview/*.ts"],
    ["the fake engine's api through request/fakeApi", 'import { fakeApi } from "./request/fakeApi";\nexport const a = fakeApi;', "src/a.ts imports ./request/fakeApi"],
    ["test support", 'import { person } from "../testing/user";\nexport const a = person;', "src/add/a.ts imports ../testing/user"],
  ])("are found: %s", (_name, source, expected) => {
    const path = expected.split(" ")[0] ?? "";

    expect(previewImporters({ [path]: source })).toEqual([expected]);
  });

  it("leave alone the preview, test support, the one fake and tests, and other imports", () => {
    const allowed = {
      "src/preview/a.ts": 'import { x } from "./engine";\nexport const a = x;',
      "src/testing/a.ts": 'import { x } from "../preview/engine";\nexport const a = x;',
      "src/request/fakeApi.ts": 'import { x } from "../preview/engine";\nexport const a = x;',
      "src/add/a.test.ts": 'import { x } from "../preview/engine";\nexport const a = x;',
      "src/add/pluginHarness.tsx": 'import { fakeApi } from "../request/fakeApi";\nimport { person } from "../testing/user";\nexport const a = [fakeApi, person];',
      "src/add/b.ts": 'import { x } from "../engine/rpc.gen";\nimport { y } from "solid-js";\nexport const a = [x, y, import("./preview-notes")];',
    };

    expect(previewImporters(allowed)).toEqual([]);
  });

  it("find none in the source tree: nothing shipped imports the preview", () => {
    expect(Object.keys(files).length).toBeGreaterThan(300);
    expect(previewImporters(files)).toEqual([]);
  });
});
