// Drives a guest's VNC server by hand while the base image is set up (vm/macos/README.md).
// usage: node vnc.ts <vnc://:password@host:port> shot <file.png> | click <x> <y> | keys <key>… | type <text>
import { writeFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";
import { chordFor } from "../../src/hypervisor/keyboard.ts";
import { keysymFor } from "../../src/hypervisor/keysyms.ts";
import { encodePng } from "../../src/hypervisor/png.ts";
import { RfbClient } from "../../src/hypervisor/rfb.ts";

const KEY_GAP_MS = 60;
const [address, action, ...rest] = process.argv.slice(2);
if (!address || !action) throw new Error("usage: vnc.ts <vnc url> shot <file> | click <x> <y> | keys <key>… | type <text>");
const url = new URL(address);
const client = await RfbClient.connect({ host: url.hostname, port: Number(url.port), password: decodeURIComponent(url.password), pixelBytes: 8 });

async function chord(keys: string[]): Promise<void> {
  for (const key of keys) client.key(keysymFor(key), true);
  for (const key of [...keys].reverse()) client.key(keysymFor(key), false);
  await delay(KEY_GAP_MS);
}

if (action === "shot") {
  const frame = await client.frame();
  await writeFile(rest[0] ?? "frame.png", encodePng(frame, frame.rgb));
  console.log(`${frame.width}x${frame.height}`);
} else if (action === "click") {
  const point = { x: Number(rest[0]), y: Number(rest[1]) };
  client.pointer(point, 0);
  await delay(KEY_GAP_MS);
  client.pointer(point, 1);
  await delay(KEY_GAP_MS);
  client.pointer(point, 0);
} else if (action === "keys") {
  await chord(rest);
} else if (action === "type") {
  for (const character of rest.join(" ")) await chord(chordFor(character));
} else {
  throw new Error(`unknown action ${action}`);
}
await delay(200);
client.close();
