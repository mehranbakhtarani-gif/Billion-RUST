import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { createWrappedDek, unwrapDek } from "../src/key-envelope.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

async function kek(): Promise<CryptoKey> {
  return globalThis.crypto.subtle.generateKey(
    { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]
  );
}

const context = {
  tenantId: "tenant-a",
  deviceId: "device-a",
  envelopeId: "envelope-a"
};

describe("versioned DEK envelope prototype", () => {
  it("wraps and unwraps a DEK without exposing an extractable active key", async () => {
    const wrappingKey = await kek();
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    const created = await createWrappedDek(wrappingKey, context, salt);

    expect(created.key.extractable).toBe(false);
    expect(created.envelope.salt).toEqual(salt);
    expect(created.envelope.ciphertext.byteLength).toBe(48);

    const restored = await unwrapDek(wrappingKey, context, created.envelope);
    expect(restored.extractable).toBe(false);

    const iv = globalThis.crypto.getRandomValues(new Uint8Array(12));
    const plaintext = new TextEncoder().encode("dek-envelope-round-trip");
    const ciphertext = await globalThis.crypto.subtle.encrypt(
      { name: "AES-GCM", iv }, created.key, plaintext
    );
    const recovered = await globalThis.crypto.subtle.decrypt(
      { name: "AES-GCM", iv }, restored, ciphertext
    );
    expect(new TextDecoder().decode(recovered)).toBe("dek-envelope-round-trip");
  });

  it("rejects a different tenant, device or envelope context", async () => {
    const wrappingKey = await kek();
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    const created = await createWrappedDek(wrappingKey, context, salt);

    await expect(unwrapDek(wrappingKey, { ...context, tenantId: "tenant-b" }, created.envelope))
      .rejects.toThrow("authentication failed");
    await expect(unwrapDek(wrappingKey, { ...context, deviceId: "device-b" }, created.envelope))
      .rejects.toThrow("authentication failed");
    await expect(unwrapDek(wrappingKey, { ...context, envelopeId: "envelope-b" }, created.envelope))
      .rejects.toThrow("authentication failed");
  });

  it("rejects tampered ciphertext and unsupported envelope parameters", async () => {
    const wrappingKey = await kek();
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    const created = await createWrappedDek(wrappingKey, context, salt);
    const tampered = new Uint8Array(created.envelope.ciphertext.slice(0));
    tampered[0] = tampered[0]! ^ 1;

    await expect(unwrapDek(wrappingKey, context, {
      ...created.envelope,
      ciphertext: tampered.buffer
    })).rejects.toThrow("authentication failed");

    const unsupported = { ...created.envelope, iterations: 99 } as unknown as typeof created.envelope;
    await expect(unwrapDek(wrappingKey, context, unsupported)).rejects.toThrow("malformed");
  });

  it("rejects an extractable or non-AES-GCM KEK", async () => {
    const invalid = await globalThis.crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 }, true, ["encrypt", "decrypt"]
    );
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    await expect(createWrappedDek(invalid, context, salt)).rejects.toThrow("non-extractable");
  });

  it("creates and authenticates a v2 envelope with an immutable nonce-generation descriptor", async () => {
    const { createKeyGenerationDescriptor, createWrappedDekV2, unwrapDek } =
      await import("../src/key-envelope.js");
    const wrappingKey = await kek();
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    const generation = createKeyGenerationDescriptor(globalThis.crypto);
    const created = await createWrappedDekV2(wrappingKey, context, salt, generation);

    expect(created.envelope.version).toBe(2);
    expect(created.envelope.generation.generationId).toBe(generation.generationId);
    expect(created.envelope.generation.noncePrefix).toEqual(generation.noncePrefix);
    const restored = await unwrapDek(wrappingKey, context, created.envelope);
    expect(restored.extractable).toBe(false);

    const changedPrefix = { ...created.envelope, generation: {
      ...created.envelope.generation, noncePrefix: new Uint8Array([9, 8, 7, 6])
    }};
    await expect(unwrapDek(wrappingKey, context, changedPrefix))
      .rejects.toThrow("authentication failed");

    const changedGeneration = { ...created.envelope, generation: {
      ...created.envelope.generation, generationId: "00112233445566778899aabbccddeeff"
    }};
    await expect(unwrapDek(wrappingKey, context, changedGeneration))
      .rejects.toThrow("authentication failed");
  });

  it("rejects malformed v2 generation descriptors before decryption", async () => {
    const { createKeyGenerationDescriptor, createWrappedDekV2, unwrapDek } =
      await import("../src/key-envelope.js");
    const wrappingKey = await kek();
    const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
    const generation = createKeyGenerationDescriptor(globalThis.crypto);
    const created = await createWrappedDekV2(wrappingKey, context, salt, generation);
    const malformed = { ...created.envelope, generation: {
      ...created.envelope.generation, noncePrefix: new Uint8Array(3)
    }};
    await expect(unwrapDek(wrappingKey, context, malformed))
      .rejects.toThrow("Invalid key-generation descriptor");
  });

});