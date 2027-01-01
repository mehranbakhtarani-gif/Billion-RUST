import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { createAesGcmKey, decryptRecord, encryptRecord } from "../src/crypto.js";
import { IndexedDbLocalStore } from "../src/indexeddb.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const stores: IndexedDbLocalStore[] = [];

afterEach(() => {
  for (const store of stores.splice(0)) store.close();
});

describe("encrypted IndexedDB local store", () => {
  it("encrypts records and atomically stores a revision with its outbox item", async () => {
    const key = await createAesGcmKey(webcrypto);
    const store = await IndexedDbLocalStore.open("test-" + crypto.randomUUID(), webcrypto);
    stores.push(store);

    const result = await store.commitRevisionAndOutbox(
      key,
      { tenantId: "tenant-a", deviceId: "device-a", schemaVersion: 1 },
      encoder.encode("revision-sensitive-content"),
      encoder.encode("outbox-sensitive-content")
    );

    const revision = await store.read(result.revisionRecordId);
    const outbox = await store.read(result.outboxRecordId);
    expect(revision).toBeDefined();
    expect(outbox).toBeDefined();
    expect(decoder.decode(await decryptRecord(key, {
      tenantId: "tenant-a", deviceId: "device-a", recordId: result.revisionRecordId,
      schemaVersion: 1, purpose: "aggregate-revision"
    }, revision!, webcrypto))).toBe("revision-sensitive-content");
    expect(decoder.decode(await decryptRecord(key, {
      tenantId: "tenant-a", deviceId: "device-a", recordId: result.outboxRecordId,
      schemaVersion: 1, purpose: "sync-outbox"
    }, outbox!, webcrypto))).toBe("outbox-sensitive-content");

    const raw = JSON.stringify(await store.readAll());
    expect(raw).not.toContain("revision-sensitive-content");
    expect(raw).not.toContain("outbox-sensitive-content");
    expect(raw).not.toContain("tenant-a");
    expect(raw).not.toContain("device-a");
  });

  it("rejects ciphertext or authenticated-context tampering", async () => {
    const key = await createAesGcmKey(webcrypto);
    const context = {
      tenantId: "tenant-a", deviceId: "device-a", recordId: "opaque-record",
      schemaVersion: 1, purpose: "aggregate-revision"
    };
    const envelope = await encryptRecord(key, context, encoder.encode("private"), webcrypto);
    const changed = new Uint8Array(envelope.ciphertext.slice(0));
    changed[0] = changed[0]! ^ 1;

    await expect(decryptRecord(key, context, {
      ...envelope, ciphertext: changed.buffer
    }, webcrypto)).rejects.toThrow("authentication failed");

    await expect(decryptRecord(key, { ...context, tenantId: "tenant-b" }, envelope, webcrypto))
      .rejects.toThrow("authentication failed");
  });

  it("rejects extractable keys", async () => {
    const extractableKey = await webcrypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 }, true, ["encrypt", "decrypt"]
    );
    await expect(encryptRecord(extractableKey, {
      tenantId: "t", deviceId: "d", recordId: "r", schemaVersion: 1, purpose: "test"
    }, encoder.encode("x"), webcrypto)).rejects.toThrow("non-extractable");
  });
});
