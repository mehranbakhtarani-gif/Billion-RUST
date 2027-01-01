import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests/browser",
  testMatch: "**/*.spec.ts",
  timeout: 150_000,
  expect: { timeout: 120_000 },
  use: { browserName: "chromium", headless: true, baseURL: "http://127.0.0.1:5173" },
  webServer: {
    command: "npm run dev -- --host 127.0.0.1",
    url: "http://127.0.0.1:5173/tests/browser/kdf-worker.html",
    reuseExistingServer: !process.env.CI,
    timeout: 30_000
  }
});
