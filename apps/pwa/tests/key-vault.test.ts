import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { createWorkspaceKey, rewrapWorkspaceKey, unlockWorkspaceKey, type KdfKeyDeriver } from "../src/key-vault.js";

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


  it("rewraps the same DEK under a new passphrase without changing record encryption", async () => {
    const currentPassphrase = new TextEncoder().encode("current-passphrase");
    const nextPassphrase = new TextEncoder().encode("next-passphrase");
    const created = await createWorkspaceKey(currentPassphrase, context, testKdf);
    const originalEnvelope = {
      ...created.envelope,
      salt: Uint8Array.from(created.envelope.salt),
      nonce: Uint8Array.from(created.envelope.nonce),
      ciphertext: created.envelope.ciphertext.slice(0)
    };
    const rewrapped = await rewrapWorkspaceKey(
      currentPassphrase, nextPassphrase, context, created.envelope, testKdf
    );

    expect(rewrapped.salt).not.toEqual(originalEnvelope.salt);
    expect(rewrapped.nonce).not.toEqual(originalEnvelope.nonce);
    expect(new Uint8Array(rewrapped.ciphertext)).not.toEqual(new Uint8Array(originalEnvelope.ciphertext));
    expect(created.envelope.salt).toEqual(originalEnvelope.salt);
    expect(created.envelope.nonce).toEqual(originalEnvelope.nonce);
    expect(new Uint8Array(created.envelope.ciphertext)).toEqual(new Uint8Array(originalEnvelope.ciphertext));

    const restored = await unlockWorkspaceKey(nextPassphrase, context, rewrapped, testKdf);
    expect(restored.extractable).toBe(false);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plaintext = new TextEncoder().encode("record-ciphertext-is-not-reencrypted");
    const recordCiphertext = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, created.key, plaintext);
    const recovered = await crypto.subtle.decrypt({ name: "AES-GCM", iv }, restored, recordCiphertext);
    expect(new TextDecoder().decode(recovered)).toBe("record-ciphertext-is-not-reencrypted");

    await expect(unlockWorkspaceKey(currentPassphrase, context, rewrapped, testKdf))
      .rejects.toThrow("authentication failed");
    const stillOldKey = await unlockWorkspaceKey(currentPassphrase, context, originalEnvelope, testKdf);
    const oldKeyRecovered = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv }, stillOldKey, recordCiphertext
    );
    expect(new TextDecoder().decode(oldKeyRecovered)).toBe("record-ciphertext-is-not-reencrypted");
  });

  it("does not rewrap when the current passphrase or workspace context is wrong", async () => {
    const currentPassphrase = new TextEncoder().encode("current-passphrase");
    const created = await createWorkspaceKey(currentPassphrase, context, testKdf);
    await expect(rewrapWorkspaceKey(
      new TextEncoder().encode("wrong-passphrase"),
      new TextEncoder().encode("next-passphrase"),
      context, created.envelope, testKdf
    )).rejects.toThrow("rewrap authentication failed");
    await expect(rewrapWorkspaceKey(
      currentPassphrase,
      new TextEncoder().encode("next-passphrase"),
      { ...context, tenantId: "tenant-other" }, created.envelope, testKdf
    )).rejects.toThrow("rewrap authentication failed");
  });

  it("rejects empty or oversized passphrase byte input", async () => {
    await expect(createWorkspaceKey(new Uint8Array(), context, testKdf)).rejects.toThrow("1 to 1024");
    await expect(createWorkspaceKey(new Uint8Array(1025), context, testKdf)).rejects.toThrow("1 to 1024");
  });

  it("rewraps a v2 envelope without changing its authenticated generation descriptor", async () => {
    const { createKeyGenerationDescriptor } = await import("../src/key-envelope.js");
    const currentPassphrase = new TextEncoder().encode("current-v2-passphrase");
    const nextPassphrase = new TextEncoder().encode("next-v2-passphrase");
    const generation = createKeyGenerationDescriptor(crypto);
    const created = await (await import("../src/key-vault.js")).createWorkspaceKeyV2(
      currentPassphrase, context, generation, testKdf
    );
    const rewrapped = await rewrapWorkspaceKey(
      currentPassphrase, nextPassphrase, context, created.envelope, testKdf
    );

    expect(rewrapped.version).toBe(2);
    if (rewrapped.version !== 2) throw new Error("Expected v2 envelope");
    expect(rewrapped.generation.generationId).toBe(generation.generationId);
    expect(rewrapped.generation.noncePrefix).toEqual(generation.noncePrefix);
    const restored = await unlockWorkspaceKey(nextPassphrase, context, rewrapped, testKdf);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plaintext = new TextEncoder().encode("same-dek-after-v2-rewrap");
    const ciphertext = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, created.key, plaintext);
    const recovered = await crypto.subtle.decrypt({ name: "AES-GCM", iv }, restored, ciphertext);
    expect(new TextDecoder().decode(recovered)).toBe("same-dek-after-v2-rewrap");
  });

});