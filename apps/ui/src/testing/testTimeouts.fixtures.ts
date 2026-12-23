// Test code as text, for the check on time limits to read. Not a test file, so
// the check does not read it as one.

export const LIMITS_RAISED = {
  perTestNumber: 'it("a", () => {\n  run();\n}, 20_000);\n',
  oneLine: 'it("a", async () => void (await run()), 9000);\n',
  option: 'it("a", { timeout: 20_000 }, () => run());\n',
  config: "export default { test: { testTimeout: 30_000 } };\n",
  setConfig: "vi.setConfig({ hookTimeout: 1 });\n",
  waitFor: "await waitFor(() => ready(), { timeout: 4000 });\n",
};

export const LIMITS_LEFT_ALONE = {
  plain: 'it("a", () => {\n  expect(run(1, 5000)).toBe(true);\n});\n',
  each: 'it.each([1, 2])("a %i", (count) => run(count));\n',
  setting: 'const view = { "connections.read_timeout": "30s" };\n',
  fakeTimers: "await vi.advanceTimersByTimeAsync(5000);\n",
};
