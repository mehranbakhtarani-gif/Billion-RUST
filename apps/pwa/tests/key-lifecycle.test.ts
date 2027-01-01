import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { IndexedDbLocalStore } from "../src/indexeddb.js";
import { WorkspaceKeySession } from "../src/key-session.js";
import { WorkspaceKeyLifecycle } from "../src/key-lifecycle.js";
import type { KdfKeyDeriver } from "../src/key-vault.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const context = { tenantId: "tenant-a", deviceId: "device-a", envelopeId: "workspace-main" };
const passphrase = new TextEncoder().encode("workspace-lifecycle-test-passphrase");
const kdf: KdfKeyDeriver = {
  async deriveKey(password, salt) {
    const input = new Uint8Array(password.byteLength + salt.byteLength);
    input.set(password);
    input.set(salt, password.byteLength);
    const digest = await crypto.subtle.digest("SHA-256", input);
    input.fill(0);
    return crypto.subtle.importKey("raw", digest, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
  }
};

const stores: IndexedDbLocalStore[] = [];
afterEach(() => {
  for (const store of stores.splice(0)) store.close();
});

async function setup() {
  const store = await IndexedDbLocalStore.open("key-lifecycle-" + crypto.randomUUID());
  stores.push(store);
  const session = new WorkspaceKeySession();
  let lockCount = 0;
  const lifecycle = new WorkspaceKeyLifecycle(store, session, {
    lock() {
      lockCount += 1;
      session.lock();
    }
  });
  return { store, session, lifecycle, getLockCount: () => lockCount };
}

describe("workspace key lifecycle", () => {
  it("persists a new envelope before activating its DEK", async () => {
    const { store, session, lifecycle, getLockCount } = await setup();
    await lifecycle.createAndActivate(passphrase, context, kdf);

    expect(session.state).toBe("unlocked");
    expect(getLockCount()).toBe(1);
    expect(await store.readKeyEnvelope(context.envelopeId)).toBeDefined();
    const encrypted = await session.withKey(async (key) => {
      const iv = crypto.getRandomValues(new Uint8Array(12));
      const data = new TextEncoder().encode("active-after-persist");
      return crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, data);
    });
    expect(encrypted.byteLength).toBeGreaterThan(0);
  });

  it("does not overwrite an existing envelope or disturb the active session", async () => {
    const { store, session, lifecycle } = await setup();
    await lifecycle.createAndActivate(passphrase, context, kdf);
    const original = await store.readKeyEnvelope(context.envelopeId);

    await expect(lifecycle.createAndActivate(
      new TextEncoder().encode("another-valid-passphrase"), context, kdf
    )).rejects.toThrow();

    expect(await store.readKeyEnvelope(context.envelopeId)).toEqual(original);
    expect(session.state).toBe("unlocked");
  });

  it("does not activate or retain an envelope when lock supersedes persistence", async () => {
    const { store, session, lifecycle } = await setup();
    const originalAdd = store.addKeyEnvelopeIfAbsent.bind(store);
    let release!: () => void;
    let started!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const addStarted = new Promise<void>((resolve) => { started = resolve; });
    store.addKeyEnvelopeIfAbsent = async (id, envelope) => {
      started();
      await gate;
      await originalAdd(id, envelope);
    };

    const pending = lifecycle.createAndActivate(passphrase, context, kdf);
    await addStarted;
    lifecycle.lock();
    release();

    await expect(pending).rejects.toThrow("superseded");
    expect(session.state).toBe("locked");
    expect(await store.readKeyEnvelope(context.envelopeId)).toBeUndefined();
  });

  it("unlocks only from the persisted envelope and locks on a wrong passphrase", async () => {
    const { session, lifecycle } = await setup();
    await lifecycle.createAndActivate(passphrase, context, kdf);
    lifecycle.lock();
    expect(session.state).toBe("locked");

    await lifecycle.unlockFromStore(passphrase, context, kdf);
    expect(session.state).toBe("unlocked");

    lifecycle.lock();
    await expect(lifecycle.unlockFromStore(
      new TextEncoder().encode("wrong-passphrase"), context, kdf
    )).rejects.toThrow("authentication failed");
    expect(session.state).toBe("locked");
  });

  it("rewraps the persisted envelope atomically and preserves the active DEK", async () => {
    const { store, session, lifecycle } = await setup();
    const nextPassphrase = new TextEncoder().encode("new-workspace-lifecycle-passphrase");
    await lifecycle.createAndActivate(passphrase, context, kdf);
    const original = await store.readKeyEnvelope(context.envelopeId);
    if (!original) throw new Error("expected persisted envelope");

    const iv = crypto.getRandomValues(new Uint8Array(12));
    const plaintext = new TextEncoder().encode("existing-record-ciphertext");
    const ciphertext = await session.withKey((key) =>
      crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, plaintext)
    );

    await lifecycle.rewrapFromStore(passphrase, nextPassphrase, context, kdf);
    expect(session.state).toBe("locked");
    const replacement = await store.readKeyEnvelope(context.envelopeId);
    expect(replacement).toBeDefined();
    expect(replacement?.salt).not.toEqual(original.salt);
    expect(replacement?.nonce).not.toEqual(original.nonce);

    await expect(lifecycle.unlockFromStore(passphrase, context, kdf))
      .rejects.toThrow("authentication failed");
    await lifecycle.unlockFromStore(nextPassphrase, context, kdf);
    const recovered = await session.withKey((key) =>
      crypto.subtle.decrypt({ name: "AES-GCM", iv }, key, ciphertext)
    );
    expect(new TextDecoder().decode(recovered)).toBe("existing-record-ciphertext");

    // A stale writer must not overwrite the newly committed envelope.
    expect(await store.replaceKeyEnvelopeIfMatches(context.envelopeId, original, original)).toBe(false);
    expect(await store.readKeyEnvelope(context.envelopeId)).toEqual(replacement);
  });

  it("keeps the stored envelope unchanged when the current passphrase is wrong", async () => {
    const { store, session, lifecycle } = await setup();
    await lifecycle.createAndActivate(passphrase, context, kdf);
    const original = await store.readKeyEnvelope(context.envelopeId);
    const wrongPassphrase = new TextEncoder().encode("incorrect-current-passphrase");

    await expect(lifecycle.rewrapFromStore(
      wrongPassphrase,
      new TextEncoder().encode("replacement-passphrase"),
      context,
      kdf
    )).rejects.toThrow("rewrap authentication failed");

    expect(await store.readKeyEnvelope(context.envelopeId)).toEqual(original);
    expect(session.state).toBe("locked");
  });

  it("rejects unlock when no persisted envelope exists", async () => {
    const { session, lifecycle } = await setup();
    await expect(lifecycle.unlockFromStore(passphrase, context, kdf))
      .rejects.toThrow("not found");
    expect(session.state).toBe("locked");
  });
});
