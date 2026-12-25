import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import type { ErrorCause } from "../engine/rpc.gen";
import { probeFailure } from "./probeFailure";

function failed(cause: ErrorCause, message: string): EngineError {
  return new EngineError({ code: 1104, message, data: { kind: "invalid_input", error: cause } });
}

describe("probeFailure", () => {
  it("words an HTTP status from its code, not from the message", () => {
    expect(probeFailure(failed({ kind: "no_source", status: 404 }, "files.example.org answered 404 Not Found"))).toBe("404 Not Found");
    expect(probeFailure(failed({ kind: "link_expired", status: 410 }, "files.example.org answered 410 Gone"))).toBe("410 Gone");
  });

  it("words a sign-in required with the server's answer, not the sign-in detail", () => {
    const needed = new EngineError({
      code: 1104,
      message: "files.example.org answered 401 Unauthorized",
      data: { kind: "invalid_input", error: { kind: "auth_required", status: 401, detail: "sign_in_needed" } },
    });

    expect(probeFailure(needed)).toBe("401 Unauthorized");
  });

  it("words a host that did not resolve and a certificate that is not trusted", () => {
    const lookup = "request to nowhere.example failed: client error (Connect): dns error: failed to lookup address information";
    const certificate = "TLS with self-signed.example failed: invalid peer certificate: UnknownIssuer";

    expect(probeFailure(failed({ kind: "network", detail: "unresolved_host" }, lookup))).toBe("Couldn't resolve host");
    expect(probeFailure(failed({ kind: "tls", detail: "untrusted_certificate" }, certificate))).toBe("Certificate not trusted");
  });

  it("words a withdrawn certificate and one whose status is unknown from the detail, not from the message", () => {
    const withdrawn = "the certificate of files.example.org was withdrawn by the authority that issued it";
    const unknown = "bitwire couldn't check whether the certificate of files.example.org is still valid";

    expect(probeFailure(failed({ kind: "tls", detail: "revoked_certificate" }, withdrawn))).toBe("Certificate withdrawn");
    expect(probeFailure(failed({ kind: "tls", detail: "revocation_unknown" }, unknown))).toBe("Certificate status unknown");
  });

  it("words a keychain failure from its detail, not from the message", () => {
    const stored = (detail: "credentials_unavailable" | "credentials_unreadable") =>
      new EngineError({ code: 1301, message: "the credential store could not be reached: locked", data: { kind: "storage", error: { kind: "storage", detail } } });

    expect(probeFailure(stored("credentials_unavailable"))).toBe("keychain unavailable");
    expect(probeFailure(stored("credentials_unreadable"))).toBe("saved cookies unreadable");
  });

  it("shows the engine's message as sent where FEATURES gives no wording", () => {
    const expired = "TLS with old.example failed: invalid peer certificate: Expired";
    const odd = "files.example.org answered 599 <unknown status code>";

    expect(probeFailure(failed({ kind: "tls" }, expired))).toBe(expired);
    expect(probeFailure(failed({ kind: "http_status", status: 599 }, odd))).toBe(odd);
    expect(probeFailure(new EngineError({ code: 1201, message: "no adapter downloads ftp://a.example/x", data: { kind: "unsupported_locator" } }))).toBe(
      "no adapter downloads ftp://a.example/x",
    );
  });

  it("words a file not on this computer's own drives from the rule, not from the message", () => {
    const refused = new EngineError({
      code: 1201,
      message: "\\\\nas\\share\\a.torrent isn't on one of this computer's own drives",
      data: { kind: "unsupported_locator", path: "input", rule: { name: "networkPath" } },
    });

    expect(probeFailure(refused)).toBe("Bitwire only opens files on this computer's own drives. Copy it to one, then add it.");
  });

  it("says why a probe that never reached the engine failed", () => {
    expect(probeFailure(new LinkError({ kind: "notConnected" }))).toBe("Bitwire isn't connected to the engine.");
  });
});
