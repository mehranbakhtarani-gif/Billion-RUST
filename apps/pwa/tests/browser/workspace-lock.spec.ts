import { expect, test, type BrowserContext } from "@playwright/test";

async function openWorkspaceTabs(context: BrowserContext) {
  const scope = `browser-lock-${crypto.randomUUID().replaceAll("-", "")}`;
  const first = await context.newPage();
  const second = await context.newPage();
  await Promise.all([
    first.goto(`/tests/browser/workspace-lock.html?scope=${scope}`),
    second.goto(`/tests/browser/workspace-lock.html?scope=${scope}`)
  ]);
  await expect(first.locator("#state")).toHaveAttribute("data-status", "unlocked");
  await expect(second.locator("#state")).toHaveAttribute("data-status", "unlocked");
  return { first, second };
}

test("locks propagate across real tabs and a later local unlock is possible", async ({ context }) => {
  const { first, second } = await openWorkspaceTabs(context);
  const firstState = first.locator("#state");
  const secondState = second.locator("#state");

  await first.getByRole("button", { name: "Lock workspace", exact: true }).click();
  await expect(firstState).toHaveAttribute("data-status", "locked");
  await expect(secondState).toHaveAttribute("data-status", "locked");

  await second.getByRole("button", { name: "Unlock workspace", exact: true }).click();
  await expect(secondState).toHaveAttribute("data-status", "unlocked");

  await first.getByRole("button", { name: "Unlock workspace", exact: true }).click();
  await expect(firstState).toHaveAttribute("data-status", "unlocked");
  await first.getByRole("button", { name: "Lock workspace", exact: true }).click();
  await expect(firstState).toHaveAttribute("data-status", "locked");
  await expect(secondState).toHaveAttribute("data-status", "locked");
});

test("a remote lock invalidates an in-flight protected operation in another tab", async ({ context }) => {
  const { first, second } = await openWorkspaceTabs(context);
  const operation = second.locator("#operation");

  await second.getByRole("button", { name: "Start protected operation", exact: true }).click();
  await expect(operation).toHaveAttribute("data-status", "running");

  await first.getByRole("button", { name: "Lock workspace", exact: true }).click();
  await expect(first.locator("#state")).toHaveAttribute("data-status", "locked");
  await expect(second.locator("#state")).toHaveAttribute("data-status", "locked");
  await expect(operation).toHaveAttribute("data-status", "invalidated");
});
