import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  testMatch: "locales.spec.ts",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: "list",
  use: { baseURL: "http://localhost:1421" },
  webServer: {
    command: "pnpm exec vite --port 1421 --strictPort",
    url: "http://localhost:1421/preview.html",
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
