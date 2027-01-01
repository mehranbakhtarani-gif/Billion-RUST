import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { createWorkspaceKey, unlockWorkspaceKey, type KdfKeyDeriver } from "../src/key-vault.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const context = { tenantId: "tenant-a", deviceId: "device-a", envelopeId: "vault-a" };

const testKdf: KdfKeyDeriver = {
  async deriveKey(passphrase, salt) {
    const input = new Uint8Array(passphrase.byteLength + salt.byteLength);
    input.set(passphrase);
    input.set(salt, passphrase.byteLength);
    const digest = await crypto.subtle.digest("SHA-256", input);
    input.fill(0);
    return crypto.subtle.importKey(
      "raw", digest, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
    );
  }
};

describe("workspace key lifecycle orchestration", () => {
  it("creates, persists-compatible and unlocks a wrapped workspace key", async () => {
    const passphrase = new TextEncoder().encode("test-passphrase-for-unit-tests");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    expect(created.key.extractable).toBe(false);
    expect(created.envelope.salt.byteLength).toBe(16);

    const unlocked = await unlockWorkspaceKey(passphrase, context, created.envelope, testKdf);
    expect(unlocked.extractable).toBe(false);

    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plaintext = new TextEncoder().encode("workspace-key-round-trip");
    const ciphertext = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, created.key, plaintext);
    const recovered = await crypto.subtle.decrypt({ name: "AES-GCM", iv }, unlocked, ciphertext);
    expect(new TextDecoder().decode(recovered)).toBe("workspace-key-round-trip");
  });

  it("rejects an incorrect passphrase and wrong workspace context", async () => {
    const passphrase = new TextEncoder().encode("correct-passphrase");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    await expect(unlockWorkspaceKey(
      new TextEncoder().encode("incorrect-passphrase"), context, created.envelope, testKdf
    )).rejects.toThrow("authentication failed");

    await expect(unlockWorkspaceKey(
      passphrase, { ...context, tenantId: "tenant-b" }, created.envelope, testKdf
    )).rejects.toThrow("authentication failed");
  });

  it("rejects malformed envelopes before invoking the expensive KDF", async () => {
    let calls = 0;
    const countingKdf: KdfKeyDeriver = {
      async deriveKey() {
        calls += 1;
        return testKdf.deriveKey(new TextEncoder().encode("unused"), new Uint8Array(16));
      }
    };
    const passphrase = new TextEncoder().encode("correct-passphrase");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    const malformed = { ...created.envelope, salt: new Uint8Array(8) };

    await expect(unlockWorkspaceKey(passphrase, context, malformed, countingKdf))
      .rejects.toThrow("malformed DEK envelope");
    expect(calls).toBe(0);
  });

  it("rejects empty or oversized passphrase byte input", async () => {
    await expect(createWorkspaceKey(new Uint8Array(), context, testKdf)).rejects.toThrow("1 to 1024");
    await expect(createWorkspaceKey(new Uint8Array(1025), context, testKdf)).rejects.toThrow("1 to 1024");
  });
});
