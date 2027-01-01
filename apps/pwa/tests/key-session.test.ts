import { webcrypto } from "node:crypto";
import { describe, expect, it } from "vitest";
import { createWorkspaceKey, type KdfKeyDeriver } from "../src/key-vault.js";
import { WorkspaceKeySession } from "../src/key-session.js";

Object.defineProperty(globalThis, "crypto", { value: webcrypto, configurable: true });

const context = { tenantId: "tenant-a", deviceId: "device-a", envelopeId: "vault-session" };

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

describe("workspace key session", () => {
  it("activates a non-extractable DEK and drops access when locked", async () => {
    const passphrase = new TextEncoder().encode("session-test-passphrase");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    const session = new WorkspaceKeySession();

    expect(session.state).toBe("locked");
    await expect(session.withKey(() => undefined)).rejects.toThrow("locked");
    session.activate(created.key);
    expect(session.state).toBe("unlocked");
    expect(await session.withKey((key) => key)).toBe(created.key);
    session.lock();
    expect(session.state).toBe("locked");
    await expect(session.withKey(() => undefined)).rejects.toThrow("locked");
  });

  it("does not allow an unlock that finishes after lock to reactivate the session", async () => {
    const passphrase = new TextEncoder().encode("session-race-passphrase");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    let resolveKdf!: (key: CryptoKey) => void;
    const delayedKdf: KdfKeyDeriver = {
      deriveKey: () => new Promise<CryptoKey>((resolve) => { resolveKdf = resolve; })
    };
    const session = new WorkspaceKeySession();

    const pending = session.unlock(passphrase, context, created.envelope, delayedKdf);
    expect(session.state).toBe("unlocking");
    session.lock();
    resolveKdf(await testKdf.deriveKey(passphrase, created.envelope.salt));

    await expect(pending).rejects.toThrow("superseded");
    expect(session.state).toBe("locked");
    await expect(session.withKey(() => undefined)).rejects.toThrow("locked");
  });

  it("aborts active key leases as soon as a new unlock begins", async () => {
    const passphrase = new TextEncoder().encode("unlock-invalidates-lease");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    const session = new WorkspaceKeySession();
    session.activate(created.key);

    let signal!: AbortSignal;
    let finish!: (value: string) => void;
    const lease = session.withKey((_key, operationSignal) => {
      signal = operationSignal;
      return new Promise<string>((resolve) => { finish = resolve; });
    });
    let resolveKdf!: (key: CryptoKey) => void;
    const delayedKdf: KdfKeyDeriver = {
      deriveKey: () => new Promise<CryptoKey>((resolve) => { resolveKdf = resolve; })
    };

    const unlocking = session.unlock(passphrase, context, created.envelope, delayedKdf);
    expect(session.state).toBe("unlocking");
    expect(signal.aborted).toBe(true);
    finish("must-not-be-accepted");
    await expect(lease).rejects.toThrow("invalidated");

    resolveKdf(await testKdf.deriveKey(passphrase, created.envelope.salt));
    await unlocking;
    expect(session.state).toBe("unlocked");
  });

  it("makes the latest unlock authoritative when unlock requests overlap", async () => {
    const passphrase = new TextEncoder().encode("session-overlap-passphrase");
    const created = await createWorkspaceKey(passphrase, context, testKdf);
    const session = new WorkspaceKeySession();
    let resolveFirst!: (key: CryptoKey) => void;
    let calls = 0;
    const overlappingKdf: KdfKeyDeriver = {
      deriveKey: async (_password, salt) => {
        calls += 1;
        if (calls === 1) return new Promise<CryptoKey>((resolve) => { resolveFirst = resolve; });
        return testKdf.deriveKey(passphrase, salt);
      }
    };

    const first = session.unlock(passphrase, context, created.envelope, overlappingKdf);
    await session.unlock(passphrase, context, created.envelope, overlappingKdf);
    resolveFirst(await testKdf.deriveKey(passphrase, created.envelope.salt));

    await expect(first).rejects.toThrow("superseded");
    expect(session.state).toBe("unlocked");
    expect(await session.withKey((key) => key.extractable)).toBe(false);
  });
  it("aborts an active key lease and rejects its result when locked", async () => {
    const key = (await createWorkspaceKey(
      new TextEncoder().encode("lease-test-passphrase"), context, testKdf
    )).key;
    const session = new WorkspaceKeySession();
    session.activate(key);

    let signal!: AbortSignal;
    let finish!: (value: string) => void;
    const pending = session.withKey((_activeKey, operationSignal) => {
      signal = operationSignal;
      return new Promise<string>((resolve) => { finish = resolve; });
    });

    session.lock();
    expect(signal.aborted).toBe(true);
    finish("must-not-be-accepted");
    await expect(pending).rejects.toThrow("invalidated");
    await expect(session.withKey(() => undefined)).rejects.toThrow("locked");
  });

  it("rejects new key leases while locked", async () => {
    const session = new WorkspaceKeySession();
    await expect(session.withKey(async () => "not-allowed")).rejects.toThrow("locked");
  });

});