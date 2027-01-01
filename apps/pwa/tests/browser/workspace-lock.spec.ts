import { expect, test } from "@playwright/test";

test("a lock in one real browser tab locks the workspace session in another tab", async ({ context }) => {
  const scope = `browser-lock-${crypto.randomUUID().replaceAll("-", "")}`;
  const first = await context.newPage();
  const second = await context.newPage();

  await Promise.all([
    first.goto(`/tests/browser/workspace-lock.html?scope=${scope}`),
    second.goto(`/tests/browser/workspace-lock.html?scope=${scope}`)
  ]);

  const firstState = first.locator("#state");
  const secondState = second.locator("#state");
  await expect(firstState).toHaveAttribute("data-status", "unlocked");
  await expect(secondState).toHaveAttribute("data-status", "unlocked");

  await first.getByRole("button", { name: "Lock workspace" }).click();
  await expect(firstState).toHaveAttribute("data-status", "locked");
  await expect(secondState).toHaveAttribute("data-status", "locked");
});
