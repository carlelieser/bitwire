import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { MAX_DIRECTORY_BYTES } from "./fakePaths";
import { NEARLY_TOO_LONG } from "./longPathJobs";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

const engine = () => new FakeEngine(SCENARIOS["long-paths"], NOW);
const row = (name: string) => ({ input: `https://files.example/${name}`, suggestedName: name });

describe("the fake engine's bound on a job's path", () => {
  it("names the kept folder of a row whose category's folder is too long, and the add saves it to the download folder", async () => {
    const fake = engine();
    const preview = await fake.jobPreviewNames({ inputs: [row("backup.deep")] });
    const added = await fake.jobAdd({ inputs: ["https://files.example/backup.deep"] });

    expect(preview.names).toEqual([{ kind: "save_as", name: "backup.deep", numbered: false, folderKept: { reason: "tooLong", category: "deep" } }]);
    expect(added.jobs[0]).toMatchObject({ directory: "/Users/preview/Downloads", folderKept: { reason: "tooLong", category: "deep" } });
  });

  it("refuses at its row a given folder that the name takes past the bound, in the preview's answer and at the add", async () => {
    const fake = engine();
    const preview = await fake.jobPreviewNames({ inputs: [row("report.pdf")], options: { directory: NEARLY_TOO_LONG } });
    const data = { kind: "invalid_input", field: "directory", path: "inputs[0]", size: { bytes: NEARLY_TOO_LONG.length + "/report.pdf".length, maxBytes: MAX_DIRECTORY_BYTES } };

    expect(preview.names).toMatchObject([{ kind: "refused", error: { code: 1104, data } }]);
    await expect(fake.jobAdd({ inputs: ["https://files.example/report.pdf"], options: { directory: NEARLY_TOO_LONG } })).rejects.toMatchObject({ data });
  });

  it("refuses a shared folder too long on its own at that folder, for every row", async () => {
    const folder = `${NEARLY_TOO_LONG}${"d".repeat(8)}`;
    const preview = await engine().jobPreviewNames({ inputs: [row("a.pdf"), row("b.pdf")], options: { directory: folder } });

    expect(preview.names.map((name) => name.error?.data?.path)).toEqual(["options.directory", "options.directory"]);
  });
});
