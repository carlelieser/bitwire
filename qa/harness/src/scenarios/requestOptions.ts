// QA-REQ-01 and QA-REQ-02: a download's own request options and sign-in, typed in the add dialog (FEATURES §F-2.6).

import { addDialogText, clickDownload } from "../app/screens.ts";
import { waitFor } from "../run/wait.ts";
import { chooseTab, readPanel } from "../app/detailPane.ts";
import type { RequestRecord } from "../fixtures/server.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { machineOf, openAndType, waitForGone, waitForSteadyDialog } from "./steps/dialogs.ts";
import { downloadedFile, expectedDigest, fixtureUrl } from "./steps/files.ts";
import { rowFor, UI_BOUND_MS, waitForState } from "./steps/jobs.ts";
import { clickDialogButton, clickDialogButtonIfShown, describeHeaders, dialogTextWhen, openAdvanced, plainTraces, rowState, tickLabeled, typeIntoLabeled } from "./steps/requestFields.ts";
import { fixtureById } from "../fixtures/catalog.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const ACCEPT = 'FEATURES §F-2.6, Accept: "each option is observable in the test server\'s request log"';
const SECRETS = 'FEATURES §F-2.6, Accept: "credentials are absent in plain text from the database and logs"';
const ADVANCED = "FEATURES §5 Add dialog, Advanced";
const OPTION = { header: ["x-qa-probe", "hdr-7c1"], cookie: "qa=ck91", agent: "QA-Agent/1.0", referrer: "http://ref.qa.test/page?x=1" } as const;

const REQ1 = {
  header: spec("1.1", [ACCEPT, `${ADVANCED}: "**Headers:** a list of name and value rows, **Add header** below it"`], "every GET of small.bin carries X-QA-Probe: hdr-7c1", "S2"),
  cookie: spec("1.2", [ACCEPT, `${ADVANCED}: "**Cookies:** one masked field, a \`Cookie\` value such as \`name=value; name=value\`"`], "every GET of small.bin carries Cookie: qa=ck91", "S2"),
  agent: spec("1.3", [ACCEPT, `${ADVANCED}: "**User agent** and **Referrer:** plain fields"`], "every GET of small.bin carries User-Agent: QA-Agent/1.0", "S2"),
  referrer: spec("1.4", [ACCEPT, 'ARCHITECTURE §7.2: "the referrer as a browser\'s default policy, `strict-origin-when-cross-origin`, sends it: whole to its own origin, only its origin (`https://example.com/`) to any other"'], "every GET of small.bin carries Referer: http://ref.qa.test/ (the fixture server is another origin)", "S2"),
  shown: spec("2.1", ['FEATURES §5 Detail pane, Request: "headers and cookies as \\"{n} headers saved: {names}. Values are not shown.\\" (\\"1 header saved: {name}. Its value is not shown.\\")"', 'FEATURES §5 Detail pane, Accept: "no header, cookie, or `Authorization` value appears in the Request tab"'], "the Request tab reads \"1 header saved: X-QA-Probe. Its value is not shown.\", the user agent QA-Agent/1.0, the referrer's site alone, and neither hdr-7c1 nor ck91 anywhere", "S2"),
  sealed: spec("2.2", [SECRETS, 'FEATURES §F-2.6: "Cookies, headers, and every other secret"'], "neither hdr-7c1 nor ck91 in plain text under the user's data, config and cache folders, the app's output, or the user journal", "S1"),
};

/** The file's own requests, not the add dialog's probes (a GET of byte 0 alone). */
const bodyGets = (records: readonly RequestRecord[]) => records.filter((record) => record.method === "GET" && record.range !== "bytes=0-0");
const allCarry = (records: readonly RequestRecord[], name: string, value: string) => records.length > 0 && records.every((record) => record.headers[name] === value);

async function fillOptions(context: ScenarioContext): Promise<void> {
  const machine = await machineOf(context);
  await openAdvanced(machine.app);
  await clickDialogButton(machine.app, "Add header");
  await typeIntoLabeled(machine, "Header 1 name", "X-QA-Probe");
  await typeIntoLabeled(machine, "Header 1 value", OPTION.header[1]);
  await typeIntoLabeled(machine, "Cookies", OPTION.cookie);
  await typeIntoLabeled(machine, "User agent", OPTION.agent);
  await typeIntoLabeled(machine, "Referrer", OPTION.referrer);
}

async function runReq01(context: ScenarioContext): Promise<boolean> {
  const app = await context.launchedApp();
  await openAndType(context, [fixtureUrl("FX-SMALL")]);
  await fillOptions(context);
  await waitForSteadyDialog(app, 10_000);
  const filled = await context.evidence.step("step1-options", app);
  await clickDownload(app, 10_000);
  const isAdded = await waitForGone(app.browser, "#add-inputs", 10_000).then(() => true, () => false);
  if (!isAdded) {
    const left = await context.evidence.step("step1-still-open", app);
    context.record.blockRemaining(Object.values(REQ1), `the dialog stayed open 10 s after Download; it read:\n${await addDialogText(app)}\n(see ${left.join(", ")})`);
    return false;
  }
  await waitForState(context, "small.bin", "complete", 30_000);
  const gets = bodyGets(context.fixtures.requestsFor(fixtureById("FX-SMALL").path));
  const log = describeHeaders(gets, ["x-qa-probe", "cookie", "user-agent", "referer"]);
  const isHeader = context.record.verify(REQ1.header, { isMet: allCarry(gets, ...OPTION.header), observed: log, evidence: filled });
  context.record.verify(REQ1.cookie, { isMet: allCarry(gets, "cookie", OPTION.cookie), observed: log, evidence: filled });
  context.record.verify(REQ1.agent, { isMet: allCarry(gets, "user-agent", OPTION.agent), observed: log, evidence: filled });
  context.record.verify(REQ1.referrer, { isMet: allCarry(gets, "referer", "http://ref.qa.test/"), observed: log, evidence: filled });
  await rowFor(app, "small.bin").click();
  await chooseTab(app, "Request");
  const panel = await readPanel(app);
  const shots = await context.evidence.step("step2-request-tab", app);
  const rows = new Map(panel.rows.map((row) => [row.label, row.text]));
  const isQuiet = !panel.text.includes(OPTION.header[1]) && !panel.text.includes("ck91");
  const isShown = rows.get("Headers") === "1 header saved: X-QA-Probe. Its value is not shown." && rows.get("User agent") === OPTION.agent && (rows.get("Referrer") ?? "").startsWith("http://ref.qa.test") && isQuiet;
  context.record.verify(REQ1.shown, { isMet: isShown, observed: panel.text, evidence: shots });
  const traces = await plainTraces(context, [OPTION.header[1], "ck91"]);
  context.record.verify(REQ1.sealed, { isMet: traces === "", observed: traces || "no file or journal entry holds either value", evidence: shots });
  return isHeader && traces === "";
}

const AUTH = fixtureById("FX-AUTH");
const SIGN = AUTH.behaviour.kind === "basicAuth" ? AUTH.behaviour : { userName: "", password: "", realm: "" };
const REQ2 = {
  asked: spec("1.1", ['FEATURES §5 Add dialog, messages: "Sign-in required (probe failed with `auth_required`) | Row status | … the row\'s Advanced section opens on the Sign-in field | \\"Sign-in required\\" | … | Row unchecked until the probe succeeds with the sign-in"'], "the row reads \"Sign-in required\", the Sign-in fields show, and the row is unchecked", "S2"),
  answer: spec("1.2", ['FEATURES §5 Add dialog, messages, Sign-in required: "Status column, the server\'s answer (\\"401 Unauthorized\\") on the second line"'], "the row's second line reads \"401 Unauthorized\"", "S3"),
  signed: spec("1.3", ['FEATURES §5 Add dialog, messages, Sign-in required: "**Sign in** (probes again with the typed sign-in…) | Row unchecked until the probe succeeds with the sign-in, which checks it"', `${ADVANCED}: "For an \`http\` link the field warns… and offers **Allow sending it unencrypted**"`], "with the user name, password and Allow sending it unencrypted, Sign in: the row is checked and no longer reads Sign-in required", "S2"),
  done: spec("2.1", ['FEATURES §F-2.6: "HTTP auth (Basic, Digest, Bearer)"'], "the download completes with the fixture's SHA-256", "S1"),
  after401: spec("2.2", ['FEATURES §F-2.6, Sign-in: "They are sent only once the server answers `401` with a challenge, never before"'], "the server's first request for the file carries no Authorization, and every request that carries one comes after a 401", "S2"),
  sealed: spec("2.3", [SECRETS], "the password in plain text nowhere under the user's data, config and cache folders, the app's output, or the user journal", "S1"),
};

async function runReq02(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  const { app } = machine;
  await openAndType(context, [fixtureUrl("FX-AUTH")]);
  const asked = await dialogTextWhen(app, (text) => text.includes("Sign-in required"));
  const first = await rowState(app);
  const askedShots = await context.evidence.step("step1-asked", app);
  const rowLines = asked.split("\n").map((line) => line.trim()).filter(Boolean);
  const statusAt = rowLines.indexOf("Sign-in required");
  context.record.verify(REQ2.asked, { isMet: statusAt >= 0 && first.isSignInShown && !first.isChecked, observed: `${JSON.stringify(first)}\n${asked}`, evidence: askedShots });
  context.record.verify(REQ2.answer, { isMet: rowLines[statusAt + 1] === "401 Unauthorized", observed: `the line after "Sign-in required": ${JSON.stringify(rowLines[statusAt + 1] ?? null)}`, evidence: askedShots });
  await openAdvanced(app);
  await typeIntoLabeled(machine, "User name", SIGN.userName);
  await typeIntoLabeled(machine, "Password", SIGN.password);
  const isAllowed = await tickLabeled(machine, "Allow sending it unencrypted");
  const isButtonShown = await clickDialogButtonIfShown(app, "Sign in");
  const second = await waitFor("the row checked", 10_000, async () => {
    const state = await rowState(app);
    return state.isChecked ? state : undefined;
  }).catch(() => rowState(app));
  const signed = await addDialogText(app);
  const signedShots = await context.evidence.step("step2-signed", app);
  context.record.verify(REQ2.signed, { isMet: second.isChecked && !signed.includes("Sign-in required"), observed: `${JSON.stringify({ ...second, isAllowed, isButtonShown })}\n${signed}`, evidence: signedShots });
  await clickDownload(app, UI_BOUND_MS);
  const isDone = await waitForState(context, "basic.bin", "complete", 30_000).then(() => true, () => false);
  const file = await downloadedFile(context, "basic.bin");
  const doneShots = await context.evidence.step("step3-done", app);
  context.record.verify(REQ2.done, { isMet: isDone && file.sha256 === expectedDigest(AUTH), observed: file.describe(), evidence: doneShots });
  const records = context.fixtures.requestsFor(AUTH.path);
  const firstAuth = records.findIndex((record) => record.headers["authorization"] !== undefined);
  const isAfter = firstAuth > 0 && records.slice(0, firstAuth).some((record) => record.status === 401);
  context.record.verify(REQ2.after401, { isMet: isAfter && records[0]?.headers["authorization"] === undefined, observed: describeHeaders(records, ["authorization"]).replaceAll(SIGN.password, "(password)"), evidence: doneShots });
  const traces = await plainTraces(context, [SIGN.password]);
  context.record.verify(REQ2.sealed, { isMet: traces === "", observed: traces || "no file or journal entry holds the password", evidence: doneShots });
  return isDone && traces === "";
}

export const REQUEST_SCENARIOS: Scenario[] = [
  { id: "QA-REQ-01", title: "A download's own header, cookie, user agent and referrer reach the server", checks: Object.values(REQ1), run: runReq01 },
  { id: "QA-REQ-02", title: "A download behind a Basic sign-in, signed in from the add dialog", checks: Object.values(REQ2), run: runReq02 },
];
