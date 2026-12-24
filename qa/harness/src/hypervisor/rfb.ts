import { createCipheriv } from "node:crypto";
import { connect, type Socket } from "node:net";
import { ByteReader } from "./bytes.ts";

const VERSION = "RFB 003.008\n";
const SECURITY_NONE = 1;
const SECURITY_PASSWORD = 2;
const RAW_ENCODING = 0;
/** Pseudo-encodings: no pixels, only news. Virtualization.framework's server ends the guest for a client that takes none of them. */
const DESKTOP_SIZE = -223;
const LAST_RECT = -224;
const EXTENDED_DESKTOP_SIZE = -308;
const ENCODINGS = [RAW_ENCODING, DESKTOP_SIZE, EXTENDED_DESKTOP_SIZE, LAST_RECT];
/** Bytes a pixel takes on the wire: 4 as RFB's 32-bit format, or 8 where the server sends 16-bit floats. */
export type PixelBytes = 4 | 8;

/**
 * `pixelBytes` is 8 for Virtualization.framework's server (tart): it announces 32-bit pixels and sends each as four
 * little-endian 16-bit floats, red first, whatever `SetPixelFormat` asks for (seen with tart 2.43.0, 2026-12-24).
 * Which colour space the floats are in was not checked: the picture looked right, and no colour is judged from it.
 */
export type RfbAddress = { host: string; port: number; password: string; pixelBytes?: PixelBytes };
export type Frame = { width: number; height: number; rgb: Buffer };

/** The answer to a VNC password challenge: DES with each key byte's bits reversed (RFB §7.2.2). */
export function answerChallenge(password: string, challenge: Buffer): Buffer {
  const key = Buffer.alloc(8);
  Buffer.from(password, "latin1").copy(key, 0, 0, 8);
  const reversed = Buffer.from([...key].map((byte) => Number.parseInt(byte.toString(2).padStart(8, "0").split("").reverse().join(""), 2)));
  // Triple DES with one key three times is single DES, which OpenSSL 3 no longer offers by itself.
  const cipher = createCipheriv("des-ede3-ecb", Buffer.concat([reversed, reversed, reversed]), null);
  cipher.setAutoPadding(false);
  return Buffer.concat([cipher.update(challenge), cipher.final()]);
}

/** 32-bit little-endian pixels with red in bits 16 to 23, as `SetPixelFormat` asks for them. */
function pixelFormat(): Buffer {
  const message = Buffer.alloc(20);
  message.set([0, 0, 0, 0, 32, 24, 0, 1], 0);
  message.writeUInt16BE(255, 8);
  message.writeUInt16BE(255, 10);
  message.writeUInt16BE(255, 12);
  message.set([16, 8, 0], 14);
  return message;
}

/** A 16-bit float as a byte: 0 to 1 spread over 0 to 255, brighter cut off at 255, negative and not-a-number as 0. */
function halfAsByte(half: number): number {
  const exponent = (half >> 10) & 0x1f;
  const fraction = half & 0x3ff;
  if ((half & 0x8000) !== 0 || (exponent === 0x1f && fraction !== 0)) return 0;
  if (exponent === 0x1f) return 255;
  const value = exponent === 0 ? (fraction / 1024) * 2 ** -14 : (1 + fraction / 1024) * 2 ** (exponent - 15);
  return Math.min(255, Math.round(value * 255));
}

/** Every 16-bit float's byte, worked out once: a frame holds millions of channels. */
const HALF_BYTES = Uint8Array.from({ length: 0x10000 }, (_, half) => halfAsByte(half));
const FRAME_BOUND_MS = 30_000;

/** A small RFB 3.8 client: the guest's framebuffer, keys and pointer over the hypervisor's VNC server (ADR-0014). */
export class RfbClient {
  private readonly socket: Socket;
  private readonly reader: ByteReader;
  private size = { width: 0, height: 0 };
  private pixels: Buffer = Buffer.alloc(0);
  private readonly pixelBytes: PixelBytes;
  /** Pixels that updates have filled in since the last frame request. */
  private covered = 0;

  private constructor(socket: Socket, pixelBytes: PixelBytes) {
    this.socket = socket;
    this.pixelBytes = pixelBytes;
    this.reader = new ByteReader(socket);
  }

  static async connect(address: RfbAddress): Promise<RfbClient> {
    const socket = connect(address.port, address.host);
    await new Promise<void>((resolve, reject) => socket.once("connect", resolve).once("error", reject));
    const client = new RfbClient(socket, address.pixelBytes ?? 4);
    await client.handshake(address.password);
    return client;
  }

  /**
   * The whole framebuffer as it is now. Ends once updates read since the request cover the screen, so an update of
   * part of it left from before does not pass for the frame. Fails, closing the connection, after 30 s without one.
   */
  async frame(): Promise<Frame> {
    this.requestFrame();
    this.pixels = Buffer.alloc(this.size.width * this.size.height * 3);
    this.covered = 0;
    const late = setTimeout(() => this.socket.destroy(new Error(`VNC server sent no whole frame within ${FRAME_BOUND_MS / 1000} s`)), FRAME_BOUND_MS);
    try {
      while (this.covered < this.size.width * this.size.height) await this.readMessage();
    } finally {
      clearTimeout(late);
    }
    const { width, height } = this.size;
    return { width, height, rgb: this.pixels };
  }

  key(keysym: number, isDown: boolean): void {
    const message = Buffer.alloc(8);
    message.writeUInt8(4, 0);
    message.writeUInt8(isDown ? 1 : 0, 1);
    message.writeUInt32BE(keysym, 4);
    this.socket.write(message);
  }

  /** Moves the pointer with the buttons in the mask held (bit 0 left, bit 2 right). */
  pointer(point: { x: number; y: number }, buttonMask: number): void {
    const message = Buffer.alloc(6);
    message.writeUInt8(5, 0);
    message.writeUInt8(buttonMask, 1);
    message.writeUInt16BE(point.x, 2);
    message.writeUInt16BE(point.y, 4);
    this.socket.write(message);
  }

  close(): void {
    this.socket.destroy();
  }

  private async handshake(password: string): Promise<void> {
    await this.reader.read(12);
    this.socket.write(VERSION);
    const types = [...(await this.reader.read((await this.reader.read(1)).readUInt8(0)))];
    if (types.length === 0) throw new Error(`VNC server refused: ${await this.reason()}`);
    await this.authenticate(types, password);
    if ((await this.reader.read(4)).readUInt32BE(0) !== 0) throw new Error(`VNC sign-in failed: ${await this.reason()}`);
    this.socket.write(Buffer.from([1]));
    const init = await this.reader.read(24);
    this.size = { width: init.readUInt16BE(0), height: init.readUInt16BE(2) };
    await this.reader.read(init.readUInt32BE(20));
    this.socket.write(pixelFormat());
    const encodings = Buffer.alloc(4 + ENCODINGS.length * 4);
    encodings.set([2, 0, 0, ENCODINGS.length], 0);
    ENCODINGS.forEach((encoding, index) => encodings.writeInt32BE(encoding, 4 + index * 4));
    this.socket.write(encodings);
  }

  private async authenticate(types: number[], password: string): Promise<void> {
    if (types.includes(SECURITY_PASSWORD)) {
      this.socket.write(Buffer.from([SECURITY_PASSWORD]));
      this.socket.write(answerChallenge(password, await this.reader.read(16)));
      return;
    }
    if (!types.includes(SECURITY_NONE)) throw new Error(`VNC server offers only security types ${types.join(", ")}`);
    this.socket.write(Buffer.from([SECURITY_NONE]));
  }

  private async reason(): Promise<string> {
    const length = (await this.reader.read(4)).readUInt32BE(0);
    return (await this.reader.read(length)).toString("utf8");
  }

  /** Reads one server message; true once a framebuffer update with pixels has been copied in. */
  private async readMessage(): Promise<boolean> {
    const type = (await this.reader.read(1)).readUInt8(0);
    if (type === 0) {
      const rectangles = (await this.reader.read(3)).readUInt16BE(1);
      let hasPixels = false;
      for (let index = 0; index < rectangles; index += 1) {
        const kind = await this.readRectangle();
        if (kind === "last") break;
        hasPixels ||= kind === "pixels";
      }
      if (!hasPixels) this.requestFrame();
      return hasPixels;
    }
    if (type === 2) return false;
    if (type === 3) {
      // The guest's cut text is skipped unread: the harness never takes a clipboard.
      await this.reader.read((await this.reader.read(7)).readUInt32BE(3));
      return false;
    }
    throw new Error(`VNC server sent message type ${type}, which this client does not read`);
  }

  private requestFrame(): void {
    const request = Buffer.alloc(10);
    request.writeUInt8(3, 0);
    request.writeUInt16BE(this.size.width, 6);
    request.writeUInt16BE(this.size.height, 8);
    this.socket.write(request);
  }

  /** Reads one rectangle: pixels, a new screen size (the frame starts over at that size), or the end mark. */
  private async readRectangle(): Promise<"pixels" | "news" | "last"> {
    const head = await this.reader.read(12);
    const [x, y, width, height] = [0, 2, 4, 6].map((offset) => head.readUInt16BE(offset)) as [number, number, number, number];
    const encoding = head.readInt32BE(8);
    if (encoding === LAST_RECT) return "last";
    if (encoding === DESKTOP_SIZE || encoding === EXTENDED_DESKTOP_SIZE) {
      if (encoding === EXTENDED_DESKTOP_SIZE) await this.reader.read(4 + 16 * (await this.reader.read(4)).readUInt8(0));
      this.size = { width, height };
      this.pixels = Buffer.alloc(width * height * 3);
      this.covered = 0;
      return "news";
    }
    if (encoding !== RAW_ENCODING) throw new Error(`VNC rectangle in encoding ${encoding}, which was not asked for`);
    this.copyPixels({ x, y, width, height }, await this.reader.read(width * height * this.pixelBytes));
    this.covered += width * height;
    return "pixels";
  }

  private copyPixels(area: { x: number; y: number; width: number; height: number }, pixels: Buffer): void {
    for (let row = 0; row < area.height; row += 1) {
      for (let column = 0; column < area.width; column += 1) {
        const from = (row * area.width + column) * this.pixelBytes;
        const to = ((area.y + row) * this.size.width + area.x + column) * 3;
        if (this.pixelBytes === 8) {
          for (let channel = 0; channel < 3; channel += 1) this.pixels[to + channel] = HALF_BYTES[pixels.readUInt16LE(from + channel * 2)] ?? 0;
          continue;
        }
        this.pixels[to] = pixels[from + 2] ?? 0;
        this.pixels[to + 1] = pixels[from + 1] ?? 0;
        this.pixels[to + 2] = pixels[from] ?? 0;
      }
    }
  }
}
