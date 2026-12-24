import { createCipheriv } from "node:crypto";
import { connect, type Socket } from "node:net";
import { ByteReader } from "./bytes.ts";

const VERSION = "RFB 003.008\n";
const SECURITY_NONE = 1;
const SECURITY_PASSWORD = 2;
const RAW_ENCODING = 0;
const BYTES_PER_PIXEL = 4;

export type RfbAddress = { host: string; port: number; password: string };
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

/** A small RFB 3.8 client: the guest's framebuffer, keys and pointer over the hypervisor's VNC server (ADR-0014). */
export class RfbClient {
  private readonly socket: Socket;
  private readonly reader: ByteReader;
  private size = { width: 0, height: 0 };

  private constructor(socket: Socket) {
    this.socket = socket;
    this.reader = new ByteReader(socket);
  }

  static async connect(address: RfbAddress): Promise<RfbClient> {
    const socket = connect(address.port, address.host);
    await new Promise<void>((resolve, reject) => socket.once("connect", resolve).once("error", reject));
    const client = new RfbClient(socket);
    await client.handshake(address.password);
    return client;
  }

  /** The whole framebuffer as it is now. */
  async frame(): Promise<Frame> {
    const request = Buffer.alloc(10);
    request.writeUInt8(3, 0);
    request.writeUInt16BE(this.size.width, 6);
    request.writeUInt16BE(this.size.height, 8);
    this.socket.write(request);
    const { width, height } = this.size;
    const rgb = Buffer.alloc(width * height * 3);
    let isWhole = false;
    while (!isWhole) isWhole = await this.readMessage(rgb);
    return { width, height, rgb };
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
    const encodings = Buffer.alloc(8);
    encodings.set([2, 0, 0, 1], 0);
    encodings.writeInt32BE(RAW_ENCODING, 4);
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

  /** Reads one server message; true once a framebuffer update has been copied into `rgb`. */
  private async readMessage(rgb: Buffer): Promise<boolean> {
    const type = (await this.reader.read(1)).readUInt8(0);
    if (type === 0) {
      const rectangles = (await this.reader.read(3)).readUInt16BE(1);
      for (let index = 0; index < rectangles; index += 1) await this.readRectangle(rgb);
      return true;
    }
    if (type === 2) return false;
    if (type === 3) {
      // The guest's cut text is skipped unread: the harness never takes a clipboard.
      await this.reader.read((await this.reader.read(7)).readUInt32BE(3));
      return false;
    }
    throw new Error(`VNC server sent message type ${type}, which this client does not read`);
  }

  private async readRectangle(rgb: Buffer): Promise<void> {
    const head = await this.reader.read(12);
    const [x, y, width, height] = [0, 2, 4, 6].map((offset) => head.readUInt16BE(offset)) as [number, number, number, number];
    if (head.readInt32BE(8) !== RAW_ENCODING) throw new Error(`VNC rectangle in encoding ${head.readInt32BE(8)}; only raw was asked for`);
    const pixels = await this.reader.read(width * height * BYTES_PER_PIXEL);
    for (let row = 0; row < height; row += 1) {
      for (let column = 0; column < width; column += 1) {
        const from = (row * width + column) * BYTES_PER_PIXEL;
        const to = ((y + row) * this.size.width + x + column) * 3;
        rgb[to] = pixels[from + 2] ?? 0;
        rgb[to + 1] = pixels[from + 1] ?? 0;
        rgb[to + 2] = pixels[from] ?? 0;
      }
    }
  }
}
