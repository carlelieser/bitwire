// The `ui.describe` documents of the preview's plugins, as `plugin.ui` would
// send them. Between them they use every element, field type, predicate
// operator, and effect of PLUGINS §7.

export const GITHUB = "dev.bitwire.github";
export const NTFY = "dev.bitwire.ntfy";
export const MIRRORS = "dev.example.mirrors";
export const MEDIA = "dev.example.mediainfo";
export const HOSTILE = "dev.example.hostile";
export const BROKEN = "dev.example.broken";
export const TORRENT = "dev.example.torrent";
export const BLOCKED = "dev.example.blocked";

const ASSETS = ["dmg", "pkg", "zip", "tar.gz", "AppImage", "deb", "rpm", "exe", "msi"].map((kind) => ({ value: kind, label: `.${kind}` }));

const PLATFORMS = [
  { value: "macos", label: "macOS" },
  { value: "windows", label: "Windows" },
  { value: "linux", label: "Linux" },
];

/** What the add dialog asks of a release page: the platform, then an asset of it from the release's own list. */
const RELEASE_FIELDS: { id: string; [key: string]: unknown }[] = [
  { id: "platform", type: "select", label: "Platform", options: PLATFORMS, default: "macos" },
  { id: "asset", type: "select", label: "Asset", optionsFrom: "assets", description: "The release's files for that platform." },
  { id: "prerelease", type: "bool", label: "Take a newer pre-release instead" },
  { id: "keep", type: "number", label: "Older releases to keep", min: 0, max: 10, default: 2, visibleWhen: "settings.prerelease == true" },
];

export const GITHUB_DOC = {
  version: 1,
  signInAction: "sign-in",
  groups: [
    { id: "account", label: "Account", description: "A token raises GitHub's limit from 60 to 5,000 checks an hour." },
    { id: "checks", label: "Checks" },
  ],
  settings: [
    { id: "token", type: "secret", label: "Personal access token", group: "account", credentialKey: "token", placeholder: "ghp_…" },
    { id: "signIn", type: "button", label: "Sign in with GitHub", group: "account", action: "sign-in", visibleWhen: "settings.token == ''" },
    { id: "owner", type: "string", label: "Owner", group: "checks", required: true, pattern: "^[A-Za-z0-9-]+$", maxLength: 39, placeholder: "bitwire", description: "The user or organization whose releases are watched." },
    { id: "repo", type: "select", label: "Repository", group: "checks", optionsFrom: "repos", visibleWhen: "settings.owner != ''" },
    { id: "interval", type: "number", label: "Minutes between checks", group: "checks", min: 5, max: 1440, step: 5, default: 60 },
    { id: "prerelease", type: "bool", label: "Include pre-releases", group: "checks", default: false },
    { id: "assets", type: "multiselect", label: "Assets to download", group: "checks", options: ASSETS, default: ["dmg"] },
    { id: "mirrors", type: "list", label: "Mirrors", group: "checks", pattern: "^https://", maxItems: 5, description: "Tried in order when GitHub is slow." },
    { id: "about", type: "info", label: "Checks run in the engine, even with this window closed." },
  ],
  columns: [
    { id: "release", label: "Release", metaKey: "release" },
    { id: "assetSize", label: "Asset size", metaKey: "assetBytes", align: "end", format: "bytes" },
  ],
  jobPanels: [
    {
      id: "release",
      label: "Release",
      when: "job.host == 'github.com' || job.host =~ '*.githubusercontent.com'",
      fields: [
        { label: "Tag", metaKey: "release" },
        { label: "Published", metaKey: "publishedAt", format: "datetime" },
        { label: "Release page", metaKey: "releaseUrl", format: "url" },
        { label: "Asset size", metaKey: "assetBytes", format: "bytes" },
      ],
    },
  ],
  contextActions: [
    { id: "copy-checksums", label: "Copy checksums", when: "job.host == 'github.com' && job.state == 'complete'" },
    { id: "open-release", label: "Open release page", when: "job.meta.releaseUrl != '' && selection.count == 1" },
    { id: "release-notes", label: "Release notes…", when: "job.meta.release =~ 'v*' && !(job.state == 'failed')" },
    { id: "open-changelog", label: "Open the changelog", when: "job.host == 'github.com' && job.size >= 1000000" },
  ],
  globalActions: [
    { id: "check-now", label: "Check for new releases", placement: "palette" },
    { id: "show-latest", label: "Show the latest release", placement: "palette" },
    { id: "open-releases", label: "Open the releases page", placement: "tray" },
  ],
  addDialog: [{ extension: "releases", fields: RELEASE_FIELDS }],
  stepOptions: [{ extension: "verify-assets", fields: [{ id: "requireSignature", type: "bool", label: "Require a signature", default: false, description: "Fail the download when the release has no signature for it." }] }],
};

/** GitHub Releases as an engine whose plugin was updated since the dialog read it: Linux is no longer a platform. */
export const GITHUB_UPDATED_DOC = { ...GITHUB_DOC, addDialog: [{ extension: "releases", fields: RELEASE_FIELDS.map((field) => (field.id === "platform" ? { ...field, options: PLATFORMS.slice(0, 2) } : field)) }] };

export const NTFY_DOC = {
  version: 1,
  groups: [{ id: "server", label: "Server" }, { id: "message", label: "Message" }],
  settings: [
    { id: "server", type: "url", label: "Server", group: "server", required: true, schemes: ["https", "http"], grant: "network", default: "https://ntfy.sh" },
    { id: "topic", type: "string", label: "Topic", group: "server", required: true, minLength: 3, maxLength: 64, pattern: "^[A-Za-z0-9_-]+$" },
    { id: "token", type: "secret", label: "Access token", group: "server", credentialKey: "token", description: "Only for a server that asks for one." },
    { id: "priority", type: "select", label: "Priority", group: "message", default: "default", options: [{ value: "min", label: "Lowest" }, { value: "low", label: "Low" }, { value: "default", label: "Normal" }, { value: "high", label: "High" }, { value: "urgent", label: "Urgent" }] },
    { id: "tags", type: "list", label: "Tags", group: "message", maxItems: 5, pattern: "^[a-z_]+$" },
    { id: "headers", type: "map", label: "Extra headers", group: "message", keyPattern: "^[A-Za-z-]+$", maxItems: 8 },
    { id: "template", type: "text", label: "Message", group: "message", maxLength: 500, default: "{name} finished downloading." },
    { id: "attachTo", type: "path", label: "Save receipts to", group: "message" },
    { id: "test", type: "button", label: "Send a test notification", group: "message", action: "test" },
    { id: "quiet", type: "bool", label: "Only when the window is closed", default: true },
    { id: "quietNote", type: "info", label: "Notifications are sent while Bitwire is in the background.", visibleWhen: "settings.quiet == true" },
  ],
  contextActions: [
    { id: "notify-when-done", label: "Notify me when done", when: "(job.state == 'active' || job.state == 'queued') && job.size > 100000000" },
    { id: "send-now", label: "Send to ntfy now", when: "job.state == 'complete' && settings.topic != ''" },
  ],
  globalActions: [{ id: "send-test", label: "Send a test notification", placement: "palette" }],
  stepOptions: [{ extension: "summary", fields: [{ id: "title", type: "string", label: "Summary title", default: "Downloads finished", maxLength: 60 }, { id: "each", type: "bool", label: "Name every file in it", default: true }] }],
};

export const MIRRORS_DOC = {
  version: 1,
  settings: [
    { id: "region", type: "select", label: "Region", options: [{ value: "eu", label: "Europe" }, { value: "us", label: "Americas" }, { value: "ap", label: "Asia and Pacific" }], default: "eu" },
    { id: "relay", type: "url", label: "Mirror relay", schemes: ["tcp"], grant: "sockets", description: "A relay on your network that knows nearer mirrors." },
  ],
  contextActions: [{ id: "find-mirror", label: "Find a faster mirror", when: "job.ext == 'iso' && job.state != 'complete' && selection.count <= 10" }],
};

/** A needs-input form Mirror Finder paused a download with. */
export const MIRROR_QUESTION = {
  title: "Choose a mirror",
  message: "Two mirrors have this file. Mirror Finder can't tell which is closer.",
  submit: "Use this mirror",
  fields: [
    { id: "mirror", type: "select", label: "Mirror", required: true, options: [{ value: "fra", label: "Frankfurt (mirror.example.de)" }, { value: "ams", label: "Amsterdam (mirror.example.nl)" }] },
    { id: "remember", type: "bool", label: "Use it for this site from now on", default: true },
  ],
};

/** The form the Release notes… action shows. */
export const RELEASE_NOTES = {
  title: "Bitwire v2.3.0",
  message: "Faster resumes over flaky links.\nNew: plugin forms.\nFixed: a crash when a queue was renamed while paused.",
  submit: "Mark as read",
  fields: [{ id: "note", type: "text", label: "Your notes", placeholder: "Anything to remember about this release" }],
};

const MARKUP = "<img src=x onerror=alert(1)><b>Bold</b>";

/** Text that tries to be markup, links, and floods: drawn as bounded text. */
export function hostileDoc(): unknown {
  return {
    version: 1,
    settings: [
      { id: "markup", type: "string", label: MARKUP, description: `<a href="javascript:alert(1)">Click</a> ${"very long words ".repeat(60)}` },
      { id: "long", type: "string", label: "W".repeat(500), placeholder: "x".repeat(400) },
      { id: "rtl", type: "info", label: "\u202Egnp.exe\u202C hidden direction marks are removed" },
    ],
    contextActions: [{ id: "markup-action", label: `${MARKUP}${"!".repeat(200)}`, when: "job.state == 'complete'" }],
    addDialog: [
      {
        extension: "main",
        fields: [
          { id: "markup", type: "string", label: MARKUP, placeholder: "<script>alert(1)</script>", description: `\u202Eexe.txt\u202C ${"flood ".repeat(120)}` },
          { id: "never", type: "string", label: "Hidden by a predicate that is too long", visibleWhen: `job.host == '${"x".repeat(300)}' || true` },
          { id: "pick", type: "select", label: "W".repeat(300), options: [{ value: "a", label: `${MARKUP} a` }, { value: "b", label: "\u0007bell\u200b" }], default: "a" },
        ],
      },
    ],
    globalActions: [{ id: "unsafe-link", label: "Open a javascript: link", placement: "palette" }],
  };
}

/** Wrong in a way the check refuses: the plugin's UI is turned off, nothing else. */
export const BROKEN_DOC = { version: 9, settings: [] };
