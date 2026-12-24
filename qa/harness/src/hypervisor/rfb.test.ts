import { createServer, type Socket } from "node:net";
import { expect, test } from "vitest";
import { answerChallenge, RfbClient } from "./rfb.ts";

/** A VNC server of one 2x1 screen (a red and a blue pixel) that needs no password and records what the client sends. */
const BGRX = [0, 0, 255, 0, 255, 0, 0, 0];
/** The same two pixels as Virtualization.framework sends them: four 16-bit floats each, red first, 1.0 being 0x3c00. */
const HALF_FLOATS = [0, 0x3c, 0, 0, 0, 0, 0, 0x3c, 0, 0, 0, 0, 0, 0x3c, 0, 0x3c];

async function fakeServer(pixels: number[] = BGRX): Promise<{ port: number; received: Buffer[]; close: () => void }> {
  const received: Buffer[] = [];
  const serve = (socket: Socket) => {
    let step = 0;
    socket.write("RFB 003.008\n");
    socket.on("data", (data: Buffer) => {
      received.push(data);
      step += 1;
      if (step === 1) socket.write(Buffer.from([1, 1]));
      if (step === 2) socket.write(Buffer.from([0, 0, 0, 0]));
      if (step === 3) socket.write(Buffer.concat([Buffer.from([0, 2, 0, 1]), Buffer.alloc(16), Buffer.from([0, 0, 0, 1, 0x71])]));
      const isFrameRequest = data.includes(Buffer.from([3, 0, 0, 0, 0, 0, 0, 2, 0, 1]));
      if (isFrameRequest) socket.write(Buffer.from([2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, ...pixels]));
    });
  };
  const server = createServer(serve);
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  return { port: (server.address() as { port: number }).port, received, close: () => server.close() };
}

test("the answer to a password challenge is 16 bytes that depend on the password, block by block", () => {
  const answer = answerChallenge("password", Buffer.alloc(16));
  expect(answer).toHaveLength(16);
  expect(answer.subarray(0, 8)).toEqual(answer.subarray(8, 16));
  expect(answerChallenge("password", Buffer.alloc(16))).toEqual(answer);
  expect(answerChallenge("passwore", Buffer.alloc(16))).not.toEqual(answer);
});

test("a frame is read as RGB after a bell, and keys and pointer moves are sent in RFB's form", async () => {
  const server = await fakeServer();
  const client = await RfbClient.connect({ host: "127.0.0.1", port: server.port, password: "" });
  const frame = await client.frame();
  expect({ width: frame.width, height: frame.height }).toEqual({ width: 2, height: 1 });
  expect([...frame.rgb]).toEqual([255, 0, 0, 0, 0, 255]);
  client.key(0xff0d, true);
  client.pointer({ x: 258, y: 3 }, 1);
  await new Promise((resolve) => setTimeout(resolve, 50));
  const sent = Buffer.concat(server.received);
  expect(sent.includes(Buffer.from([4, 1, 0, 0, 0, 0, 0xff, 0x0d]))).toBe(true);
  expect(sent.includes(Buffer.from([5, 1, 1, 2, 0, 3]))).toBe(true);
  client.close();
  server.close();
});

test("a server that sends 16-bit float pixels is read as the same RGB", async () => {
  const server = await fakeServer(HALF_FLOATS);
  const client = await RfbClient.connect({ host: "127.0.0.1", port: server.port, password: "", pixelBytes: 8 });
  const frame = await client.frame();
  expect([...frame.rgb]).toEqual([255, 0, 0, 0, 0, 255]);
  client.close();
  server.close();
});
