import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { plain } from "../i18n";
import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { SECTIONS } from "./catalog";
import { createEngineSettings } from "./engine";
import { createHostEditor, fromFile, hostEntry, RISK, skipChecksBody } from "./hosts";

/** An editor over an engine that answers each patch with `answer`. */
function subject(hosts: string[], answer: (params: unknown) => Promise<unknown> = (params) => Promise.resolve(params)) {
  let notify: (notification: EngineNotification) => void = () => undefined;
  const patches: unknown[] = [];
  const transport = {
    call: (method: string, params?: unknown) => {
      if (method === "settings.reset") {
        return Promise.resolve({ "tls.insecure_hosts": [], sources: {} });
      }
      return method === "settings.patch" ? (patches.push(params), answer(params)) : new Promise(() => undefined);
    },
    listen: (listener: typeof notify) => ((notify = listener), () => undefined),
  } as unknown as EngineTransport;
  const engine = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  const editor = createRoot(() => createHostEditor(engine));
  const settings = { "tls.insecure_hosts": hosts, sources: { "tls.insecure_hosts": { layer: "stored" } } } as unknown as SettingsView;
  notify({ method: "settings.changed", params: { seq: 1, settings } });
  return { editor, engine, patches };
}

describe("insecure hosts", () => {
  it("takes one host name, lower-cased, that is not listed yet", () => {
    expect(hostEntry("  NAS.Local ", [])).toEqual({ value: "nas.local" });
    expect(hostEntry("[::1]", [])).toEqual({ value: "[::1]" });
    expect(hostEntry("", [])).toEqual({ problem: "Enter a host name, such as nas.local." });
    expect(hostEntry("*.example.com", [])).toEqual({ problem: "Enter each host by its full name. Wildcards aren't allowed." });
    for (const text of ["https://nas.local", "nas.local:8443", "nas.local/files", "10.0.0.0/8", "me@nas.local", "nas local"]) {
      expect(hostEntry(text, [])).toEqual({ problem: "Enter the host name alone, without https://, a port, or a path." });
    }
    for (const text of ["bad!host", ".nas.local", "nas..local", "nas.local."]) {
      expect(hostEntry(text, [])).toEqual({ problem: "Enter a host name or IP address, such as nas.local or 192.168.1.20." });
    }
    expect(hostEntry("Bücher.example", [])).toEqual({ value: "bücher.example" });
    expect(hostEntry("nas.local", ["nas.local"])).toEqual({ problem: "nas.local is already on the list." });
  });

  it("states the risk in the spec's words, under the spec's label", () => {
    const advanced = SECTIONS.find((section) => section.id === "advanced");

    expect(RISK).toBe("Downloads from these hosts aren't protected against tampering.");
    expect(advanced?.settings.insecureHosts).toBe("Skip certificate checks for");
  });

  it("names the file a listed host comes from", () => {
    expect(fromFile({ layer: "file", origin: "/etc/bitwire/config.toml" })).toBe("Set in /etc/bitwire/config.toml.");
    expect(fromFile({ layer: "stored" })).toBeUndefined();
  });

  it("asks before adding, and adds only once confirmed", async () => {
    const { editor, patches } = subject(["nas.local"]);
    editor.setText("Build.Internal");

    editor.ask();
    expect(editor.asking()).toBe("build.internal");
    expect(patches).toEqual([]);
    await editor.add("build.internal");

    expect(patches).toEqual([{ "tls.insecure_hosts": ["nas.local", "build.internal"] }]);
    expect(editor.text()).toBe("");
    expect(editor.problem()).toBeUndefined();
  });

  it("says why and asks nothing for text that is not a host", () => {
    const { editor, patches } = subject([]);
    editor.setText("*.local");

    editor.ask();

    expect(editor.asking()).toBeUndefined();
    expect(editor.problem()).toBe("Enter each host by its full name. Wildcards aren't allowed.");
    expect(patches).toEqual([]);
  });

  it("keeps the typed host and answers the engine's reason, with no key, under the row's label, for the question to show, when it refuses", async () => {
    const message = "tls.insecure_hosts entry 1 is not a host name or IP address";
    const { editor } = subject([], () => Promise.reject(new EngineError({ code: 1104, message, data: { kind: "invalid_input" } })));
    editor.setText("999.1.1.1");

    const refusal = await editor.add("999.1.1.1");

    expect(editor.text()).toBe("999.1.1.1");
    expect(plain(refusal?.text ?? "")).toBe("Bitwire couldn't save Skip certificate checks for: entry 1 is not a host name or IP address.");
    expect(editor.problem()).toBeUndefined();
  });

  it("drops what was typed when the settings are reset", async () => {
    const { editor, engine } = subject(["nas.local"]);
    editor.setText("*.local");
    editor.ask();

    await engine.reset(["tls.insecure_hosts"]);

    expect(editor.hosts()).toEqual([]);
    expect(editor.text()).toBe("");
    expect(editor.problem()).toBeUndefined();
  });

  it("removes a host without asking", () => {
    const { editor, patches } = subject(["10.0.0.2", "nas.local"]);

    editor.remove("10.0.0.2");

    expect(patches).toEqual([{ "tls.insecure_hosts": ["nas.local"] }]);
  });
});

describe("skipChecksBody", () => {
  it("says a withdrawn certificate is still refused where the system checks for one", () => {
    const body = "Bitwire won't check whether nas.local's certificate is trusted, but still refuses one its issuer withdrew. Downloads from it aren't protected against tampering.";

    expect(skipChecksBody("nas.local", "MacIntel")).toBe(body);
    expect(skipChecksBody("nas.local", "Win32")).toBe(body);
  });

  it("keeps the plain sentence on Linux, which checks for no withdrawn certificate", () => {
    expect(skipChecksBody("nas.local", "Linux x86_64")).toBe("Bitwire won't check nas.local's certificate. Downloads from it aren't protected against tampering.");
  });
});
