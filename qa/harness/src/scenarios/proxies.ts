import { fixtureById } from "../fixtures/catalog.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { downloadedFile, expectedDigest, fixtureUrl } from "./steps/files.ts";
import { addAndWait, configSet, describeAll, describeJob, directConnections, FIXTURE_HOST, logLines, manualProxy, prepareProxies, startServer, type Server } from "./steps/proxy.ts";

const F25 = "FEATURES §F-2.5 Proxies";
const BUILT = `${F25}: "for now a manual HTTP, HTTPS, or SOCKS5 proxy works when set with \`bitwire config set\` (\`proxy.mode manual\`, \`proxy.manual.host\`, \`proxy.manual.port\`), with the bypass list (\`proxy.bypass\`), without a sign-in"`;
const LOOPBACK = `${F25}: "\`localhost\` and the names under it are this machine: they always go direct, and are never looked up."`;
const BYPASS = `${F25}: "Per-host bypass list"`;
const ABSOLUTE = '#294: "Through an HTTP proxy … a plain-`http` target goes in absolute form (`GET http://host/path`)."';
const HOPS = "#294, as Engineering gave it: each hop of a redirect follows its own rule (loopback and bypassed hosts direct, the rest through the proxy)";
const REMOTE = `${F25}, Accept: "with SOCKS5 remote DNS the client host issues no DNS query for the target"; #294: "With remote DNS on, the proxy is sent the target's name and the name is never looked up here."`;
const LOCAL_DNS = '#294: "With SOCKS5 and remote DNS off, Bitwire looks the name up itself"';

const HTTP: Server = { kind: "http", port: 3128 };
const SOCKS: Server = { kind: "socks", port: 1080, extra: `files.qa.test=${FIXTURE_HOST}` };
const TINY_LINK = fixtureUrl("FX-TINY");
const WEB: Server = { kind: "web", port: 9000, extra: TINY_LINK };
const NAMED_LINK = fixtureUrl("FX-SMALL").replace(FIXTURE_HOST, "files.qa.test");
const UNKNOWN_LINK = fixtureUrl("FX-CD").replace(FIXTURE_HOST, "files.qa.test");

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });

const PRX1 = {
  through: spec("1.1", [BUILT, ABSOLUTE], "with a manual HTTP proxy set, FX-SMALL completes with the fixture's SHA-256; the proxy logged its request in absolute form; the engine's user opened no connection to the fixture server itself", "S1"),
  loopback: spec("2.1", [LOOPBACK], "a link to localhost completes; the web server on loopback logged it and the proxy logged nothing for it", "S2"),
  hops: spec("3.1", [HOPS, LOOPBACK], "a loopback link that redirects to the fixture server completes: the first hop is in the loopback server's log, the second in the proxy's, and still no direct connection to the fixture server", "S2"),
  bypass: spec("4.1", [BYPASS, BUILT], `with ${FIXTURE_HOST} on the bypass list, FX-CD completes; the proxy logged nothing for it and the direct connections rose`, "S2"),
};

const PRX2 = {
  remote: spec("1.1", [REMOTE, BUILT], "through SOCKS5 with remote DNS left on, a link by a name only the proxy can resolve completes; the proxy was sent the name (address type 3); no direct connection", "S1"),
  local: spec("2.1", [LOCAL_DNS], "with proxy.remote_dns false, a link by address completes and the proxy was sent an address (type 1)", "S2"),
  unknown: spec("2.2", [LOCAL_DNS], "with proxy.remote_dns false, a link by the name only the proxy can resolve does not complete, and the proxy is never sent that name for it", "S2"),
};

type Counted = { lines: string[]; direct: number };
const counted = async (context: ScenarioContext, server: Server): Promise<Counted> => ({ lines: await logLines(context, server), direct: await directConnections(context) });
const fresh = (before: Counted, after: Counted) => after.lines.slice(before.lines.length);
const told = (label: string, lines: string[]) => `${label}:\n${lines.length > 0 ? lines.map((line) => `  ${line}`).join("\n") : "  (nothing)"}`;

async function isIntact(context: ScenarioContext, fixtureId: string, name: string): Promise<{ isSame: boolean; words: string }> {
  const file = await downloadedFile(context, name);
  return { isSame: file.sha256 === expectedDigest(fixtureById(fixtureId)), words: file.describe() };
}

/** Step 1 of QA-PRX-01: a plain http download through the HTTP proxy. */
async function stepThrough(context: ScenarioContext): Promise<boolean> {
  const set = await configSet(context, manualProxy("http", HTTP.port));
  const before = await counted(context, HTTP);
  const { added, job } = await addAndWait(context, fixtureUrl("FX-SMALL"), 60_000);
  const after = await counted(context, HTTP);
  const file = await isIntact(context, "FX-SMALL", "small.bin");
  const lines = fresh(before, after);
  const isMet = set.every((result) => result.code === 0) && job?.state === "complete" && file.isSame && lines.some((line) => line.endsWith(` ${fixtureUrl("FX-SMALL")}`)) && after.direct === before.direct;
  context.record.verify(PRX1.through, { isMet, observed: `${describeAll(set)}\n${added}\n${describeJob(job)}\n${file.words}\n${told("the proxy's log", lines)}\ndirect connections to the fixture server: ${after.direct - before.direct}`, evidence: [] });
  return isMet;
}

/** Steps 2 and 3 of QA-PRX-01: a loopback link, then one that redirects from loopback to the fixture server. */
async function stepLoopback(context: ScenarioContext): Promise<boolean> {
  const before = { proxy: await counted(context, HTTP), web: await logLines(context, WEB) };
  const local = await addAndWait(context, `http://localhost:${WEB.port}/local.bin`, 30_000);
  const middle = { proxy: await counted(context, HTTP), web: await logLines(context, WEB) };
  const isLocal = local.job?.state === "complete" && middle.web.slice(before.web.length).some((line) => line.endsWith(" /local.bin")) && fresh(before.proxy, middle.proxy).length === 0;
  context.record.verify(PRX1.loopback, { isMet: isLocal, observed: `${local.added}\n${describeJob(local.job)}\n${told("the loopback server's log", middle.web.slice(before.web.length))}\n${told("the proxy's log", fresh(before.proxy, middle.proxy))}`, evidence: [] });
  const hop = await addAndWait(context, `http://127.0.0.1:${WEB.port}/hop`, 30_000);
  const after = { proxy: await counted(context, HTTP), web: await logLines(context, WEB) };
  const proxied = fresh(middle.proxy, after.proxy);
  const isHopped = hop.job?.state === "complete" && after.web.slice(middle.web.length).some((line) => line.endsWith(" /hop")) && proxied.some((line) => line.endsWith(` ${TINY_LINK}`)) && !proxied.some((line) => line.includes("/hop")) && after.proxy.direct === before.proxy.direct;
  context.record.verify(PRX1.hops, { isMet: isHopped, observed: `${hop.added}\n${describeJob(hop.job)}\n${told("the loopback server's log", after.web.slice(middle.web.length))}\n${told("the proxy's log", proxied)}\ndirect connections to the fixture server: ${after.proxy.direct - before.proxy.direct}`, evidence: [] });
  return isLocal && isHopped;
}

async function runPrx01(context: ScenarioContext): Promise<boolean> {
  await context.launchedApp();
  await prepareProxies(context);
  await startServer(context, HTTP);
  await startServer(context, WEB);
  const isThrough = await stepThrough(context);
  const isLoopback = await stepLoopback(context);
  const set = await configSet(context, [["proxy.bypass", FIXTURE_HOST]]);
  const before = await counted(context, HTTP);
  const { added, job } = await addAndWait(context, fixtureUrl("FX-CD"), 60_000);
  const after = await counted(context, HTTP);
  const isBypassed = set[0]?.code === 0 && job?.state === "complete" && fresh(before, after).length === 0 && after.direct > before.direct;
  context.record.verify(PRX1.bypass, { isMet: isBypassed, observed: `${describeAll(set)}\n${added}\n${describeJob(job)}\n${told("the proxy's log", fresh(before, after))}\ndirect connections to the fixture server: ${after.direct - before.direct}`, evidence: [] });
  return isThrough && isLoopback && isBypassed;
}

/** One SOCKS5 download: what was added, the job, what the proxy logged for it, and the direct connections it made. */
async function throughSocks(context: ScenarioContext, link: string, boundMs: number) {
  const before = await counted(context, SOCKS);
  const { added, job } = await addAndWait(context, link, boundMs);
  const after = await counted(context, SOCKS);
  const lines = fresh(before, after);
  return { job, lines, direct: after.direct - before.direct, observed: `${added}\n${describeJob(job)}\n${told("the proxy's log", lines)}\ndirect connections to the fixture server: ${after.direct - before.direct}` };
}

async function runPrx02(context: ScenarioContext): Promise<boolean> {
  await context.launchedApp();
  await prepareProxies(context);
  await startServer(context, SOCKS);
  const set = await configSet(context, manualProxy("socks5", SOCKS.port));
  const named = await throughSocks(context, NAMED_LINK, 60_000);
  const file = await isIntact(context, "FX-SMALL", "small.bin");
  const isRemote = set.every((result) => result.code === 0) && named.job?.state === "complete" && file.isSame && named.lines.some((line) => line.includes("address-type 3") && line.includes("files.qa.test:")) && named.direct === 0;
  context.record.verify(PRX2.remote, { isMet: isRemote, observed: `${describeAll(set)}\n${named.observed}\n${file.words}`, evidence: [] });
  const off = await configSet(context, [["proxy.remote_dns", "false"]]);
  const byAddress = await throughSocks(context, TINY_LINK, 60_000);
  const isLocal = off[0]?.code === 0 && byAddress.job?.state === "complete" && byAddress.lines.some((line) => line.includes("address-type 1") && line.includes(`${FIXTURE_HOST}:`)) && byAddress.direct === 0;
  context.record.verify(PRX2.local, { isMet: isLocal, observed: `${describeAll(off)}\n${byAddress.observed}`, evidence: [] });
  const byName = await throughSocks(context, UNKNOWN_LINK, 20_000);
  const isUnknown = byName.job?.state !== "complete" && !byName.lines.some((line) => line.includes("files.qa.test")) && byName.direct === 0;
  context.record.verify(PRX2.unknown, { isMet: isUnknown, observed: `after 20 s: ${byName.observed}`, evidence: [] });
  return isRemote && isLocal && isUnknown;
}

export const PROXY_SCENARIOS: Scenario[] = [
  { id: "QA-PRX-01", title: "A manual HTTP proxy: through it, loopback direct, redirects by hop, the bypass list", checks: Object.values(PRX1), run: runPrx01 },
  { id: "QA-PRX-02", title: "A manual SOCKS5 proxy with remote DNS on and off", checks: Object.values(PRX2), run: runPrx02 },
];
