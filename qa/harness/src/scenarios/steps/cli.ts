import { quote } from "../../guest/files.ts";
import type { ScenarioContext } from "../../run/context.ts";

/** What one CLI command did: its exit status and its two streams, apart (F-5.2 Conventions, Streams). */
export type CliResult = { code: number; stdout: string; stderr: string; command: string };

/**
 * Runs `bitwire` in the guest as a script would: off a TTY, from the home folder, the streams kept apart.
 * Never throws for a nonzero exit, which is what several checks look for.
 */
export async function runCli(context: ScenarioContext, args: string[]): Promise<CliResult> {
  const cli = context.config.guest.appPath.replace(/[^/]+$/, "bitwire");
  const command = `bitwire ${args.join(" ")}`;
  const line = [cli, ...args.map(quote)].join(" ");
  const code = await context.guest.exec(`cd ~ && { ${line} > /tmp/qa-cli.out 2> /tmp/qa-cli.err < /dev/null; echo $?; }`);
  const stdout = await context.guest.exec("cat /tmp/qa-cli.out");
  const stderr = await context.guest.exec("cat /tmp/qa-cli.err");
  return { code: Number(code.trim()), stdout, stderr, command };
}

/** The command, its exit status, and both streams, for a check's observation. */
export function describeCli(result: CliResult): string {
  return `$ ${result.command}\nexit ${result.code}\nstdout:\n${result.stdout || "(empty)"}\nstderr:\n${result.stderr || "(empty)"}`;
}
