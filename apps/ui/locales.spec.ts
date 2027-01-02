import { expect, test } from "@playwright/test";

const LOCALES = [
  { locale: "en-XA", dir: "ltr" },
  { locale: "ar-XB", dir: "rtl" },
] as const;
const THEMES = ["light", "dark"] as const;

for (const { locale, dir } of LOCALES) {
  for (const theme of THEMES) {
    test(`screenshot of ${locale} in ${theme}`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto(`/preview.html?window=main&locale=${locale}&theme=${theme}`);
      await expect(page.locator("html")).toHaveAttribute("lang", locale);
      await expect(page.locator("html")).toHaveAttribute("dir", dir);
      if (locale === "en-XA") {
        await expect(page.locator("body")).toContainText("⟦");
      }
      await page.screenshot({ path: `screenshots/locales/${locale}-${theme}.png` });
    });
  }
}
