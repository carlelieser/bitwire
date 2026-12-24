# ADR-0014: End-to-end QA drives the real app in VMs

Status: Accepted (2026-12-23)

## Context
The desktop app must be checked as a person uses it, on macOS, Windows
and Linux, without anyone's input and without taking over the
developer's display. Apple ships no WebDriver for WKWebView, so the
official tauri-driver serves only Windows and Linux.

## Decision
Each platform runs in a VM reverted to a clean snapshot per run. The
real shell and engine are driven by W3C WebDriver: tauri-driver on
Windows and Linux, and on macOS an embedded WebDriver server compiled in
only under the non-default `qa-webdriver` feature, which no release
build enables, and started by the app's `--qa-webdriver-port <port>`
argument on loopback only. OS-level parts are driven by input the
hypervisor sends into the guest, and every screenshot is taken by the
hypervisor from the guest framebuffer. Guests are on a host-only network with a fixture server; a scenario marked as needing the internet gets a NAT interface for its duration only, with the host and local networks blocked and the block checked before it runs. Steps wait for stated conditions with bounds, never
for a fixed time.

## Consequences
Positive: the evidence shows the real window; runs start from a known
state; the host display and its permissions are never used.
Negative / costs: a test-only feature in the desktop shell, guarded by a
check on release builds; VM images and their licences; arm64 guests
only on this host, so x64 is a stated gap.

## Alternatives considered
- Accessibility-driven control in a macOS guest: rejected, as it needs
  SIP off or TCC grants that change what is under test.
- Driving the host's own display: rejected, as it takes the display and
  needs host permissions.
- A paid WebDriver fork for macOS: rejected, as it needs an account and
  key.
