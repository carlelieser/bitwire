import type { ChildProcess } from "node:child_process";
import { remote } from "webdriverio";
import type { HarnessConfig } from "../config.ts";
import type { Guest } from "../guest/ssh.ts";
import type { WindowView } from "../run/evidence.ts";
import { waitFor } from "../run/wait.ts";

type Browser = Awaited<ReturnType<typeof remote>>;

const DRIVER_PORT = 4444;
const DRIVER_PID_FILE = "/tmp/qa-tauri-driver.pid";
/** The app's own stderr in the guest, which tauri-driver's child inherits (the shell's `window.raise` lines go there). */
export const APP_STDERR = "/tmp/qa-app.stderr";
/** Extra `NAME=value` words for the app's environment, when a scenario wrote this file in the guest before the first launch (only QA-APP-16, in scenarios/childEnvironment.ts). The words are split on whitespace, so a value may hold no space or quote. */
export const APP_ENV_FILE = "/tmp/qa-app-env";
const SESSION_ENV = "WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";

/** The real app window under WebDriver: tauri-driver in the guest, reached through an SSH forward (ADR-0014). */
export class AppSession implements WindowView {
  readonly browser: Browser;
  private readonly driver: ChildProcess;
  private readonly guest: Guest;

  private constructor(browser: Browser, driver: ChildProcess, guest: Guest) {
    this.browser = browser;
    this.driver = driver;
    this.guest = guest;
  }

  /** Starts the app the way the harness always does: tauri-driver launches the installed binary. */
  static async launch(config: HarnessConfig, guest: Guest): Promise<AppSession> {
    const command = `sh -c 'echo $$ > ${DRIVER_PID_FILE}; exec env ${SESSION_ENV} $(cat ${APP_ENV_FILE} 2>/dev/null) ~/.cargo/bin/tauri-driver --port ${DRIVER_PORT} 2>> ${APP_STDERR}'`;
    const driver = guest.tunnel(command, { local: config.vm.webdriverPort, remote: DRIVER_PORT });
    const browser = await waitFor("tauri-driver session opens", 60_000, () =>
      remote({
        hostname: "127.0.0.1",
        port: config.vm.webdriverPort,
        logLevel: "warn",
        capabilities: { "tauri:options": { application: config.guest.appPath } } as WebdriverIO.Capabilities,
      }).catch(() => undefined),
    );
    return new AppSession(browser, driver, guest);
  }

  async screenshot(): Promise<string> {
    return this.browser.takeScreenshot();
  }

  async text(): Promise<string> {
    return this.browser.execute(() => document.body.innerText);
  }

  /**
   * Ends the WebDriver session (which closes the app window), the tunnel, and the guest's tauri-driver by its
   * recorded pid. Returns how the session ended: a scenario that quit the app itself finds the session gone.
   */
  async close(): Promise<string> {
    const ended = await this.browser.deleteSession().then(
      () => "session ended",
      (error: Error) => `session already gone: ${error.message}`,
    );
    this.driver.kill();
    await this.guest.exec(`test -f ${DRIVER_PID_FILE} && kill $(cat ${DRIVER_PID_FILE}) 2>/dev/null; rm -f ${DRIVER_PID_FILE}`);
    return ended;
  }
}
