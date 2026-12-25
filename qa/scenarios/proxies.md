# Proxies: downloads through an HTTP or SOCKS5 proxy

Fields follow [TEMPLATE.md](TEMPLATE.md). Common to every scenario here:
Platform Linux; Network host-only; Preconditions as in [add.md](add.md);
Teardown: revert the VM to `qa-base`. Added 2026-12-25 by QA B for #294, the
first slice of FEATURES §F-2.5 (manual HTTP and SOCKS5 proxies, bypass, the
refusals). The exact documentation each check is judged by is quoted in the
scenario's code (`harness/src/scenarios/proxies.ts`, `proxyFailures.ts`) and
printed in every run report.

How it is set up in the guest:

- The proxies are `harness/guest/proxies.py`, run as root: an HTTP proxy (absolute-form requests and `CONNECT`), a SOCKS5 proxy that can resolve a name only it knows (`files.qa.test`), a SOCKS5 proxy that answers every request with one reply code, and a small web server on loopback (`/local.bin`, and `/hop`, which redirects to the fixture server). Each writes one log line per request.
- "No direct connection" is a firewall counter (`nft`) of new connections the person's user opens to the fixture server. The proxies run as root, so what they open is not counted.
- Settings are changed with `bitwire config set` (`proxy.mode`, `proxy.manual.type`, `proxy.manual.host`, `proxy.manual.port`, `proxy.bypass`, `proxy.remote_dns`); Settings has no proxy controls on this build.
- Links are added through the window's add dialog (the CLI has no `add` yet).

Not covered, and why: an `https` target through `CONNECT` (the fixture server
is `http` only); a proxy of type HTTPS; proxy sign-in (a later slice); system
and PAC modes (not built).

## QA-PRX-01: An HTTP proxy carries a download, and what goes around it

- Criticality: C1.
- Steps:
  1. Manual HTTP proxy on 127.0.0.1:3128; add FX-SMALL — wait: Completed, bound 60 s.
     - Check 1.1: the file has the fixture's SHA-256; the proxy logged the request in absolute form; the counter of direct connections is 0.
  2. Add `http://localhost:9000/local.bin`.
     - Check 2.1: it completes; the loopback server logged it and the proxy logged nothing for it.
  3. Add `http://127.0.0.1:9000/hop`, which redirects to FX-TINY on the fixture server.
     - Check 3.1: it completes; the first hop is in the loopback server's log, the second in the proxy's; still no direct connection.
  4. `proxy.bypass` set to the fixture server's address; add FX-CD.
     - Check 4.1: it completes; the proxy logged nothing for it and the direct connections rose.

## QA-PRX-02: A SOCKS5 proxy, and who looks up the name

- Criticality: C1.
- Steps:
  1. Manual SOCKS5 proxy on 127.0.0.1:1080, remote DNS left on; add `http://files.qa.test:8080/small.bin`.
     - Check 1.1: it completes; the proxy was sent the name (address type 3); no direct connection.
  2. `proxy.remote_dns false`; add a link by the fixture server's address, then one by `files.qa.test`.
     - Check 2.1: the first completes and the proxy was sent an address (type 1).
     - Check 2.2: the second does not complete within 30 s, and the proxy is never sent that name.

## QA-PRX-03: A proxy that goes away or refuses never leads to a direct connection

- Criticality: C1.
- Steps:
  1. Manual HTTP proxy; add FX-LARGE; once it has bytes, stop the proxy — wait: a `retrying` entry in the download's log (`job.get` with its log), bound 20 s.
     - Check 1.1: the entry says the proxy could not be reached; the download is neither complete nor failed; 0 direct connections.
  2. Start the proxy again — wait: the download's bytes grow, bound 60 s.
     - Check 1.2: they grow, the proxy logs a new request, and nothing went direct.
  3. Change the setting to a SOCKS5 proxy that answers reply 5 (connection refused) and stop the HTTP proxy, cutting the connection in use.
     - Check 2.1: a `retrying` entry says the proxy would not connect; 10 s later the download is still not failed, the proxy was asked more than once, and nothing went direct.
  4. Change the port to a SOCKS5 proxy that answers reply 2 (not allowed) — wait: failed, bound 60 s.
     - Check 3.1: the download is failed, its error names `proxy_refused`, and nothing went direct.
  5. With that proxy still set, type a new link into the add dialog and press **Download**.
     - Check 4.1: a Failed row and "None of these links can be downloaded yet."; nothing is added and nothing goes direct. The row's reason is recorded (issue #473).

## QA-PRX-04: Settings and links the proxy rules refuse

- Criticality: C2.
- Steps:
  1. `bitwire config set proxy.mode manual` with no host or port set.
     - Check 1.1: a nonzero exit, a reason naming `proxy.manual.host` or `proxy.manual.port`, and `proxy.mode` still reads `system`.
  2. `proxy.manual.port 25`; then `proxy.bypass` with a second entry that is not a host.
     - Check 2.1: refused with "proxy.manual.port is on the blocked-port list"; the reason does not hold `25`.
     - Check 2.2: refused with "proxy.bypass entry 2"; the reason does not hold the entry. (The CLI's own first line repeats what was typed; only the reason is judged.)
  3. In the add dialog: `http://0.0.0.0/a.bin`, then `http://[::]/a.bin`.
     - Check 3.1: **Download** adds nothing for either; what the dialog says is recorded.
