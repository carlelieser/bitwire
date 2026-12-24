import type { GuestAgent } from "../guest/agent.ts";

/** tauri-driver's port inside the guest (session.ts starts it there). */
const DRIVER_PORT = 4444;

const POST_JSON =
  "import sys, urllib.request as u; " +
  "r = u.Request(sys.argv[1], data=sys.stdin.buffer.read(), headers={'Content-Type': 'application/json'}); " +
  "print(u.urlopen(r).read().decode())";

export class OfflineScriptError extends Error {}

/**
 * Runs a script in the app's window while the guest's network link is down, and with it the SSH forward the
 * WebDriver session normally goes through: the request goes to tauri-driver on the guest's loopback, sent from
 * inside the guest by the guest agent. The script is a function's source; it receives `args`.
 */
export async function executeOffline<T>(agent: GuestAgent, sessionId: string, call: { script: string; args: unknown[] }): Promise<T> {
  const body = JSON.stringify({ script: `return (${call.script}).apply(null, arguments);`, args: call.args });
  const encoded = Buffer.from(body).toString("base64");
  const url = `http://127.0.0.1:${DRIVER_PORT}/session/${sessionId}/execute/sync`;
  const reply = JSON.parse(await agent.exec(`echo ${encoded} | base64 -d | python3 -c "${POST_JSON}" ${url}`)) as {
    value: T | { error: string; message: string };
  };
  const value = reply.value as { error?: string; message?: string };
  if (value && typeof value === "object" && typeof value.error === "string") throw new OfflineScriptError(`${value.error}: ${value.message}`);
  return reply.value as T;
}
