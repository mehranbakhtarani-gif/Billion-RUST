import { expect, test } from "@playwright/test";

test("concurrent rewraps from two real tabs cannot overwrite or corrupt the active envelope", async ({ context }) => {
  const suffix = crypto.randomUUID().replaceAll("-", "");
  const database = `rewrap-race-db-${suffix}`;
  const scope = `rewrap-race-scope-${suffix}`;
  const first = await context.newPage();
  const second = await context.newPage();
  const url = (tab: string) =>
    `/tests/browser/workspace-rewrap.html?database=${database}&scope=${scope}&tab=${tab}`;

  await Promise.all([first.goto(url("one")), second.goto(url("two"))]);
  await first.getByRole("button", { name: "Create workspace key" }).click();
  await expect(first.locator("#state")).toHaveAttribute("data-status", "unlocked");
  await second.getByRole("button", { name: "Unlock workspace key" }).click();
  await expect(second.locator("#state")).toHaveAttribute("data-status", "unlocked");

  await Promise.all([
    first.getByRole("button", { name: "Start concurrent rewrap" }).click(),
    second.getByRole("button", { name: "Start concurrent rewrap" }).click()
  ]);
  await expect(first.locator("#rewrap-result")).toHaveAttribute("data-status", /success|rejected/);
  await expect(second.locator("#rewrap-result")).toHaveAttribute("data-status", /success|rejected/);
  await expect(first.locator("#state")).toHaveAttribute("data-status", "locked");
  await expect(second.locator("#state")).toHaveAttribute("data-status", "locked");

  const verifier = await context.newPage();
  await verifier.goto(url("verify"));
  const candidates = [
    ["old", "Verify old passphrase"],
    ["one", "Verify passphrase one"],
    ["two", "Verify passphrase two"]
  ] as const;
  const accepted: string[] = [];
  for (const [candidate, label] of candidates) {
    await verifier.getByRole("button", { name: label }).click();
    const result = verifier.locator("#verification");
    await expect(result).toHaveAttribute("data-status", /accepted|rejected/);
    if (await result.getAttribute("data-status") === "accepted") accepted.push(candidate);
  }
  expect(accepted).toHaveLength(1);
});
