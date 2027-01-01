import { expect, test } from "@playwright/test";

test("runs WASM Argon2id in a module Worker and clones a non-extractable CryptoKey", async ({ page }) => {
  await page.goto("/tests/browser/kdf-worker.html");
  const result = page.locator("#result");
  await expect(result).toHaveAttribute("data-status", "passed", { timeout: 120_000 });
  await expect(result).toContainText("PASS:");
});
