import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { IndexedDbLocalStore } from "../src/indexeddb.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const databaseNames: string[] = [];
async function openStore(name: string): Promise<IndexedDbLocalStore> {
  databaseNames.push(name);
  return IndexedDbLocalStore.open(name, globalThis.crypto);
}

afterEach(async () => {
  for (const name of databaseNames.splice(0)) {
    await new Promise<void>((resolve, reject) => {
      const request = indexedDB.deleteDatabase(name);
      request.onsuccess = () => resolve();
      request.onerror = () => reject(request.error);
      request.onblocked = () => reject(new Error("database deletion blocked"));
    });
  }
});

describe("durable IndexedDB nonce namespace prototype", () => {
  it("allocates distinct prefix||big-endian-counter values across two connections", async () => {
    const name = "nonce-two-tabs";
    const first = await openStore(name);
    const second = await openStore(name);
    await first.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));

    const values = await Promise.all([
      first.allocateNonce("generation-a"),
      second.allocateNonce("generation-a"),
      first.allocateNonce("generation-a"),
      second.allocateNonce("generation-a")
    ]);
    expect(new Set(values.map(value => Array.from(value).join(","))).size).toBe(4);
    expect(values.every(value => value.byteLength === 12)).toBe(true);
    expect(values.every(value => Array.from(value.slice(0, 4)).join(",") === "1,2,3,4")).toBe(true);
    expect(values.map(value => Array.from(value.slice(4))).sort()).toEqual([
      Array.from(new Uint8Array(8)),
      [0,0,0,0,0,0,0,1],
      [0,0,0,0,0,0,0,2],
      [0,0,0,0,0,0,0,3]
    ].sort());
    first.close();
    second.close();
  });

  it("continues after close and reopen without reusing committed counters", async () => {
    const name = "nonce-reopen";
    const first = await openStore(name);
    await first.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));
    const before = await first.allocateNonce("generation-a");
    first.close();

    const reopened = await openStore(name);
    const after = await reopened.allocateNonce("generation-a");
    expect(after.slice(0, 4)).toEqual(before.slice(0, 4));
    expect(Array.from(after.slice(4))).toEqual([0,0,0,0,0,0,0,1]);
    reopened.close();
  });

  it("fails closed for missing namespaces and duplicate initialization", async () => {
    const store = await openStore("nonce-missing");
    await expect(store.allocateNonce("unknown")).rejects.toThrow();
    await expect(store.createNonceNamespace("generation-a", new Uint8Array(3))).rejects.toThrow("four-byte");
    await store.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));
    await expect(store.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]))).rejects.toThrow();
    store.close();
  });

  it("never issues a nonce when the persisted counter is exhausted or malformed", async () => {
    const store = await openStore("nonce-state-validation");
    await store.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));
    await expect(store.allocateNonce("generation-b")).rejects.toThrow();

    const database = await new Promise<IDBDatabase>((resolve, reject) => {
      const request = indexedDB.open("nonce-state-validation", 3);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    const tx = database.transaction("nonce_state", "readwrite");
    tx.objectStore("nonce_state").put({
      generationId: "generation-a",
      prefix: new Uint8Array([1, 2, 3, 4]),
      nextCounter: "exhausted"
    });
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
    database.close();
    await expect(store.allocateNonce("generation-a")).rejects.toThrow();
    store.close();
  });
  it("burns committed counter gaps and never reuses a reserved nonce", async () => {
    const store = await openStore("nonce-gaps");
    await store.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));
    const burned = await store.allocateNonce("generation-a");
    // Simulate encryption failure after reservation: the value is intentionally unused.
    const next = await store.allocateNonce("generation-a");
    expect(Array.from(next.slice(4))).toEqual([0,0,0,0,0,0,0,1]);
    expect(Array.from(next)).not.toEqual(Array.from(burned));
    store.close();
  });

  it("allocates the maximum uint64 counter once, then fails closed", async () => {
    const store = await openStore("nonce-uint64-max");
    await store.createNonceNamespace("generation-a", new Uint8Array([1, 2, 3, 4]));
    const database = await new Promise<IDBDatabase>((resolve, reject) => {
      const request = indexedDB.open("nonce-uint64-max", 3);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    });
    const tx = database.transaction("nonce_state", "readwrite");
    tx.objectStore("nonce_state").put({
      generationId: "generation-a",
      prefix: new Uint8Array([9, 8, 7, 6]),
      nextCounter: "18446744073709551615"
    });
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
    database.close();

    const last = await store.allocateNonce("generation-a");
    expect(Array.from(last)).toEqual([
      9, 8, 7, 6, 255, 255, 255, 255, 255, 255, 255, 255
    ]);
    await expect(store.allocateNonce("generation-a")).rejects.toThrow();
    store.close();
  });

});
