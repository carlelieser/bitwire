# tray-icon 0.27.0, patched for Bitwire

This folder is the published crate tray-icon **0.27.0** from crates.io, with
one change. The root `Cargo.toml` uses it through
`[patch.crates-io] tray-icon = { path = "third_party/tray-icon" }`.

## Where it came from

Copied from the local cargo registry, not downloaded again:

- source: `~/.cargo/registry/src/index.crates.io-*/tray-icon-0.27.0/`,
  identical to the unpacked `.crate` apart from cargo's `.cargo-ok` marker,
  which is left out;
- sha256 of `~/.cargo/registry/cache/index.crates.io-*/tray-icon-0.27.0.crate`:
  `19886363e700addca09f3787a1394eda88a80c89b9305f96effb9ea5ce09146d`;
- checksum that `Cargo.lock` held for tray-icon 0.27.0 before this patch:
  `19886363e700addca09f3787a1394eda88a80c89b9305f96effb9ea5ce09146d`.
  The two match.
- upstream commit, from `.cargo_vcs_info.json`:
  `58976883e84e18874fdd1a8de5963eaeb42a7428`.

The licence files `LICENSE-APACHE`, `LICENSE-MIT` and `LICENSE.spdx` are
upstream's, unchanged.

## The change

In `src/platform_impl/ksni/mod.rs`, the Linux backend, `StatusNotifierTray`'s
`impl ksni::Tray` sets

```rust
const MENU_ON_ACTIVATE: bool = true;
```

so the item says `ItemIsMenu = true` and does not export `Activate`. Nothing
else in the crate differs from 0.27.0.

## Why

#567, Architect's ruling:
https://github.com/carlelieser/bitwire/issues/567#issuecomment-8067175559
(Product's words: https://github.com/carlelieser/bitwire/issues/567#issuecomment-8067191453).

GNOME's AppIndicator host ignores `ItemIsMenu`. For an item that exports both
a menu and `Activate`, it waits out the double-click interval on a single
click and never sends `Activate` for it, so a single left click on Bitwire's
Linux icon did nothing. With `Activate` gone, GNOME and KDE open the menu on
a single click, as macOS does. **Open Bitwire** in the menu shows the window.

## Dropping the patch

Once upstream tray-icon lets an app choose menu-on-activate on Linux:

1. Move to that release (through tauri) and set the option in
   `apps/desktop/src/tray/show.rs`.
2. Remove the `[patch.crates-io]` entry, and `"third_party"` from the
   workspace's `exclude`, in the root `Cargo.toml`.
3. Delete `third_party/tray-icon/`.
4. Refresh the lock offline (`bw-cargo --offline metadata`) so tray-icon takes
   its registry source and checksum back, and check on GNOME that a single
   click still opens the menu.
