import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";

/** What a step can read from the app window besides the framebuffer: its own screenshot and its text. */
export interface WindowView {
  screenshot(): Promise<string>;
  text(): Promise<string>;
}

/** One scenario's evidence folder: every step's framebuffer capture, window capture, and window text (criteria §6). */
export class Evidence {
  readonly dir: string;
  private readonly hypervisor: Hypervisor;
  private readonly files: string[] = [];

  private constructor(dir: string, hypervisor: Hypervisor) {
    this.dir = dir;
    this.hypervisor = hypervisor;
  }

  static async open(runDir: string, scenarioId: string, hypervisor: Hypervisor): Promise<Evidence> {
    const dir = join(runDir, scenarioId);
    await mkdir(dir, { recursive: true });
    return new Evidence(dir, hypervisor);
  }

  /** Captures the guest framebuffer, and the window's own view when one is given; returns the file names. */
  async step(label: string, view?: WindowView): Promise<string[]> {
    const base = label.replace(/[^a-z0-9.-]+/gi, "-");
    const frame = `${base}.frame.png`;
    await this.hypervisor.capture(join(this.dir, frame));
    const written = [frame];
    if (view) written.push(...(await this.window(base, view)));
    this.files.push(...written);
    return written;
  }

  async note(name: string, content: string): Promise<string> {
    await writeFile(join(this.dir, name), content);
    this.files.push(name);
    return name;
  }

  list(): string[] {
    return [...this.files];
  }

  private async window(base: string, view: WindowView): Promise<string[]> {
    const shot = `${base}.window.png`;
    const text = `${base}.text.txt`;
    await writeFile(join(this.dir, shot), Buffer.from(await view.screenshot(), "base64"));
    await writeFile(join(this.dir, text), await view.text());
    return [shot, text];
  }
}
