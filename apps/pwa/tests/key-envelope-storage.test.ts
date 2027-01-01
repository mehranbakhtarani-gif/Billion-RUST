import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { createWrappedDek } from "../src/key-envelope.js";
import { IndexedDbLocalStore } from "../src/indexeddb.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

function createLegacyV1Database(name: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(name, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore("encrypted_records", { keyPath: "recordId" });
    };
    request.onsuccess = () => {
      request.result.close();
      resolve();
    };
    request.onerror = () => reject(request.error ?? new Error("legacy database creation failed"));
  });
}

describe("IndexedDB DEK envelope persistence", () => {
  it("upgrades a version-1 database and persists only the wrapped envelope", async () => {
    const name = "key-envelope-" + crypto.randomUUID();
    await createLegacyV1Database(name);
    const store = await IndexedDbLocalStore.open(name);
    try {
      const kek = await crypto.subtle.generateKey(
        { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]
      );
      const salt = crypto.getRandomValues(new Uint8Array(16));
      const context = { tenantId: "tenant-a", deviceId: "device-a", envelopeId: "opaque-envelope" };
      const created = await createWrappedDek(kek, context, salt);

      await store.putKeyEnvelope(context.envelopeId, created.envelope);
      const restored = await store.readKeyEnvelope(context.envelopeId);
      expect(restored).toEqual(created.envelope);
      expect(restored).toBeDefined();

      const raw = JSON.stringify(restored);
      expect(raw).not.toContain(context.tenantId);
      expect(raw).not.toContain(context.deviceId);
      expect(raw).not.toContain("dek-envelope-round-trip");

      await store.deleteKeyEnvelope(context.envelopeId);
      expect(await store.readKeyEnvelope(context.envelopeId)).toBeUndefined();
    } finally {
      store.close();
      indexedDB.deleteDatabase(name);
    }
  });
});
