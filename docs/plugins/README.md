# Writing a Bitwire plugin

This is the guide for people who write plugins for Bitwire. It is written for a developer who knows Rust or TypeScript and has never seen Bitwire. [PLUGINS.md](../PLUGINS.md) is the normative spec: this guide explains and links to it, and never restates a rule differently. Every page is for WIT version `bitwire:plugin@1.0.0-rc.1` (v0.2) and says at its top what you will have done by its end.

None of the pages below is written yet: until they are, this folder holds only this index.

## The pages

1. **Start here** (`getting-started.md`): installing the toolchain (Rust with `wasm32-wasip2`, or Node with `@bitwire/plugin`); `bitwire-plugin new resolver my-first`, `build`, then `bitwire plugin dev ./my-first`; seeing it work in Bitwire (a link it resolves opens the selection dialog); changing one line and seeing it reload. A reader with the tools installed finishes in 15 minutes.
2. **One guide per v0.2 kind** (resolver, request-signer, post-processor, notifier, event-handler, scheduled, ui). Each guide builds a small real plugin end to end, from its `new` template; shows the manifest, the code in Rust and TypeScript, and a test with `bitwire-plugin test`; and shows what the person using Bitwire sees: the permission prompt, the settings page, the result. The first-party plugins ([PLUGINS §13](../PLUGINS.md#13-first-party-plugins)) are the worked examples where a kind has one; their source is linked.
3. **Concepts:** capabilities and the permission the person is asked for, each capability in the words the person sees; declarative UI and its fields; lifecycle (install, update and `migrate`, uninstall); errors, how each reaches the person, and how to word them; limits and what happens past them (the fault the person sees); secrets and the keychain; platforms.
4. **Testing:** `bitwire-plugin test`, recorded HTTP fixtures, `--conformance`, and testing UI with the fake engine.
5. **Sharing a plugin:** `pack`, sideloading a `.bwx` and the "unverified" warning the person sees, and signing. From v0.3, the registry and its review policy.
6. **Troubleshooting:** the plugin log in `bitwire plugin dev`, each fault and its cause, and the ten likeliest mistakes with their fixes.
7. **Reference,** generated, never hand-written: every WIT interface, function, and type from the WIT package; every manifest key from its schema; every UI element and field from [PLUGINS §7](../PLUGINS.md); every error kind. Each entry links to its PLUGINS.md section.

## Rules for every page

- Every code sample is a file in the repository that `xtask docs` builds and tests in the merge-time check; the page includes it, and no sample is typed into a page by hand.
- Every page names the WIT version it is for (`bitwire:plugin@1.0.0-rc.1` in v0.2).
- Plain words, as [DESIGN §2](../DESIGN.md), and English.
- A part not yet built is stated with the docs' "not built yet" clause.
- What a plugin may do to a person (send data, run a program, read files) is stated where the guide uses it, in the words of the permission prompt.
- A plugin author is told how to word what the person sees: short, plain, no blame, the reason and what to do. [DESIGN §2](../DESIGN.md) is linked.

## Kept current

A change to the WIT package, the manifest schema, or PLUGINS §7 regenerates the reference. The merge-time check fails while a guide's sample no longer builds or the reference differs from a fresh generation. This is not built yet: until it is, no reference is generated and no check covers a sample.
