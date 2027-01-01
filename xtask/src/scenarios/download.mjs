// One download through Playwright. Prints {"ms", "kind", "version"} on
// stdout. Exit 1: the download failed. Exit 2: no browser could launch.
const [url, outPath] = process.argv.slice(2);
let playwright;
try {
  playwright = await import(process.env.PLAYWRIGHT_PACKAGE ?? "playwright");
} catch (error) {
  console.error(`playwright is not installed: ${error.message}`);
  process.exit(2);
}
const { chromium } = playwright;
let browser;
let kind;
try {
  browser = await chromium.launch({ channel: "chrome", headless: true });
  kind = "chrome (Playwright chrome channel)";
} catch {
  try {
    browser = await chromium.launch({ headless: true });
    kind = "chromium (Playwright bundled)";
  } catch (error) {
    console.error(`could not launch Chrome or Chromium: ${error.message}`);
    process.exit(2);
  }
}
const started = Date.now();
try {
  const context = await browser.newContext({ acceptDownloads: true });
  const page = await context.newPage();
  const downloadPromise = page.waitForEvent("download", { timeout: 120_000 });
  await page.goto(url).catch(() => {});
  const download = await downloadPromise;
  await download.saveAs(outPath);
  const version = browser.version();
  await browser.close();
  console.log(JSON.stringify({ ms: Date.now() - started, kind, version }));
} catch (error) {
  await browser.close().catch(() => {});
  console.error(`download of ${url} failed: ${error.message}`);
  process.exit(1);
}
