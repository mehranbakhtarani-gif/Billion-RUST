import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { createAesGcmKey, decryptRecord, encryptRecord } from "../src/crypto.js";
import { IndexedDbLocalStore } from "../src/indexeddb.js";
import { WorkspaceKeySession } from "../src/key-session.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const stores: IndexedDbLocalStore[] = [];

afterEach(() => {
  for (const store of stores.splice(0)) store.close();
});

describe("encrypted IndexedDB local store", () => {
  it("encrypts records and atomically stores a revision with its outbox item", async () => {
    const key = await createAesGcmKey();
    const store = await IndexedDbLocalStore.open("test-" + crypto.randomUUID());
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
    }, revision!))).toBe("revision-sensitive-content");
    expect(decoder.decode(await decryptRecord(key, {
      tenantId: "tenant-a", deviceId: "device-a", recordId: result.outboxRecordId,
      schemaVersion: 1, purpose: "sync-outbox"
    }, outbox!))).toBe("outbox-sensitive-content");

    const raw = JSON.stringify(await store.readAll());
    expect(raw).not.toContain("revision-sensitive-content");
    expect(raw).not.toContain("outbox-sensitive-content");
    expect(raw).not.toContain("tenant-a");
    expect(raw).not.toContain("device-a");
  });



  it("decrypts a record through the active workspace session", async () => {
    const key = await createAesGcmKey();
    const store = await IndexedDbLocalStore.open("test-" + crypto.randomUUID());
    stores.push(store);
    const session = new WorkspaceKeySession();
    session.activate(key);
    const context = {
      tenantId: "tenant-a", deviceId: "device-a", schemaVersion: 1
    };
    const committed = await store.commitRevisionAndOutboxWithSession(
      session, context,
      encoder.encode("session-protected-revision"),
      encoder.encode("session-protected-outbox")
    );
    const revision = await store.readDecryptedWithSession(session, {
      ...context, recordId: committed.revisionRecordId, purpose: "aggregate-revision"
    });
    expect(decoder.decode(revision)).toBe("session-protected-revision");

    session.lock();
    await expect(store.readDecryptedWithSession(session, {
      ...context, recordId: committed.revisionRecordId, purpose: "aggregate-revision"
    })).rejects.toThrow("locked");
  });

  it("does not commit a revision/outbox pair when the workspace locks during encryption", async () => {
    const key = await createAesGcmKey();
    let release!: () => void;
    let started!: () => void;
    const encryptionStarted = new Promise<void>((resolve) => { started = resolve; });
    const encryptionGate = new Promise<void>((resolve) => { release = resolve; });
    const delayedCrypto = {
      getRandomValues: webcrypto.getRandomValues.bind(webcrypto),
      subtle: {
        encrypt: async (...args: Parameters<SubtleCrypto["encrypt"]>) => {
          started();
          await encryptionGate;
          return webcrypto.subtle.encrypt(...args);
        }
      }
    } as unknown as Crypto;
    const store = await IndexedDbLocalStore.open("test-" + crypto.randomUUID(), delayedCrypto);
    stores.push(store);
    const session = new WorkspaceKeySession();
    session.activate(key);

    const pending = store.commitRevisionAndOutboxWithSession(
      session,
      { tenantId: "tenant-a", deviceId: "device-a", schemaVersion: 1 },
      encoder.encode("must-not-persist-revision"),
      encoder.encode("must-not-persist-outbox")
    );
    await encryptionStarted;
    session.lock();
    release();

    await expect(pending).rejects.toThrow();
    expect(await store.readAll()).toHaveLength(0);
  });

  it("rejects ciphertext or authenticated-context tampering", async () => {
    const key = await createAesGcmKey();
    const context = {
      tenantId: "tenant-a", deviceId: "device-a", recordId: "opaque-record",
      schemaVersion: 1, purpose: "aggregate-revision"
    };
    const envelope = await encryptRecord(key, context, encoder.encode("private"));
    const changed = new Uint8Array(envelope.ciphertext.slice(0));
    changed[0] = changed[0]! ^ 1;

    await expect(decryptRecord(key, context, {
      ...envelope, ciphertext: changed.buffer
    })).rejects.toThrow("authentication failed");

    await expect(decryptRecord(key, { ...context, tenantId: "tenant-b" }, envelope))
      .rejects.toThrow("authentication failed");
  });

  it("rejects extractable keys", async () => {
    const extractableKey = await globalThis.crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 }, true, ["encrypt", "decrypt"]
    );
    await expect(encryptRecord(extractableKey, {
      tenantId: "t", deviceId: "d", recordId: "r", schemaVersion: 1, purpose: "test"
    }, encoder.encode("x"))).rejects.toThrow("non-extractable");
  });
});
