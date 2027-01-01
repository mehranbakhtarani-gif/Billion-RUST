import "fake-indexeddb/auto";
import { webcrypto } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { createWorkspacePwaRuntime } from "../src/workspace-runtime.js";
import type { KdfWorkerClient } from "../src/kdf-worker-client.js";
import type { WorkspaceLockChannel } from "../src/key-tab-coordinator.js";

const testCryptoProvider = webcrypto as unknown as Crypto;
Object.defineProperty(globalThis, "crypto", { value: testCryptoProvider, configurable: true });

const context = { tenantId: "tenant-runtime", deviceId: "device-runtime", envelopeId: "runtime-workspace" };
const passphrase = new TextEncoder().encode("runtime-composition-test-passphrase");

class FakeChannel implements WorkspaceLockChannel {
  onmessage: ((event: MessageEvent) => void) | null = null;
  closed = false;
  peer: FakeChannel | undefined;
  postMessage(message: unknown): void {
    if (this.closed) throw new Error("channel closed");
    this.peer?.onmessage?.({ data: structuredClone(message) } as MessageEvent);
  }
  close(): void { this.closed = true; }
}

function createTestKdf() {
  let closed = false;
  const client = {
    async deriveKey(password: Uint8Array, salt: Uint8Array): Promise<CryptoKey> {
      if (closed) throw new Error("worker closed");
      const input = new Uint8Array(password.byteLength + salt.byteLength);
      input.set(password);
      input.set(salt, password.byteLength);
      const digest = await crypto.subtle.digest("SHA-256", input);
      input.fill(0);
      return crypto.subtle.importKey("raw", digest, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
    },
    close() { closed = true; }
  };
  return { client: client as unknown as KdfWorkerClient, isClosed: () => closed };
}

const runtimes: Array<Awaited<ReturnType<typeof createWorkspacePwaRuntime>>> = [];
afterEach(() => {
  for (const runtime of runtimes.splice(0)) runtime.dispose();
});

describe("workspace PWA runtime composition", () => {
  it("uses a fresh, closed KDF worker for each derivation", async () => {
    const workers: ReturnType<typeof createTestKdf>[] = [];
    const channel = new FakeChannel();
    const runtime = await createWorkspacePwaRuntime({
      databaseName: "workspace-runtime-" + crypto.randomUUID(),
      opaqueWorkspaceChannelId: "opaque-workspace-001",
      cryptoProvider: testCryptoProvider,
      createKdfWorkerClient: () => {
        const worker = createTestKdf();
        workers.push(worker);
        return worker.client;
      },
      createLockChannel: (name) => {
        expect(name).toBe("billion-rust:workspace-key:v1:opaque-workspace-001");
        return channel;
      }
    });
    runtimes.push(runtime);

    await runtime.createAndActivate(passphrase, context);
    expect(runtime.state).toBe("unlocked");
    expect(await runtime.localStore.readKeyEnvelope(context.envelopeId)).toBeDefined();
    expect(workers).toHaveLength(1);
    expect(workers[0]!.isClosed()).toBe(true);

    runtime.lock();
    expect(runtime.state).toBe("locked");

    await runtime.unlockFromStore(passphrase, context);
    expect(runtime.state).toBe("unlocked");
    expect(workers).toHaveLength(2);
    expect(workers.every((worker) => worker.isClosed())).toBe(true);

    runtime.dispose();
    expect(runtime.state).toBe("locked");
    expect(channel.closed).toBe(true);
    expect(() => runtime.lock()).toThrow("disposed");
    await expect(runtime.unlockFromStore(passphrase, context)).rejects.toThrow("disposed");
  });

  it("creates a fresh worker after a failed derivation and does not retry implicitly", async () => {
    const workers: ReturnType<typeof createTestKdf>[] = [];
    let failFirst = true;
    const runtime = await createWorkspacePwaRuntime({
      databaseName: "workspace-runtime-retry-" + crypto.randomUUID(),
      opaqueWorkspaceChannelId: "opaque-workspace-retry",
      cryptoProvider: testCryptoProvider,
      createKdfWorkerClient: () => {
        const worker = createTestKdf();
        if (failFirst) {
          failFirst = false;
          worker.client.deriveKey = async () => { throw new Error("simulated worker failure"); };
        }
        workers.push(worker);
        return worker.client;
      }
    });
    runtimes.push(runtime);

    await expect(runtime.createAndActivate(passphrase, context)).rejects.toThrow("simulated worker failure");
    expect(workers).toHaveLength(1);
    expect(workers[0]!.isClosed()).toBe(true);
    expect(runtime.state).toBe("locked");

    await runtime.createAndActivate(passphrase, context);
    expect(workers).toHaveLength(2);
    expect(workers.every((worker) => worker.isClosed())).toBe(true);
    expect(runtime.state).toBe("unlocked");
  });

  it("remote tab lock supersedes an in-flight key enrollment", async () => {
    const firstChannel = new FakeChannel();
    const secondChannel = new FakeChannel();
    firstChannel.peer = secondChannel;
    secondChannel.peer = firstChannel;

    const first = await createWorkspacePwaRuntime({
      databaseName: "workspace-runtime-race-a-" + crypto.randomUUID(),
      opaqueWorkspaceChannelId: "shared-opaque-workspace",
      cryptoProvider: testCryptoProvider,
      createKdfWorkerClient: () => createTestKdf().client,
      createLockChannel: () => firstChannel
    });
    const second = await createWorkspacePwaRuntime({
      databaseName: "workspace-runtime-race-b-" + crypto.randomUUID(),
      opaqueWorkspaceChannelId: "shared-opaque-workspace",
      cryptoProvider: testCryptoProvider,
      createKdfWorkerClient: () => createTestKdf().client,
      createLockChannel: () => secondChannel
    });
    runtimes.push(first, second);

    const originalAdd = first.localStore.addKeyEnvelopeIfAbsent.bind(first.localStore);
    let release!: () => void;
    let started!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const addStarted = new Promise<void>((resolve) => { started = resolve; });
    first.localStore.addKeyEnvelopeIfAbsent = async (id, envelope) => {
      started();
      await gate;
      await originalAdd(id, envelope);
    };

    const pending = first.createAndActivate(passphrase, context);
    await addStarted;
    second.lock();
    expect(first.state).toBe("locked");
    release();

    await expect(pending).rejects.toThrow("superseded");
    expect(first.state).toBe("locked");
    expect(await first.localStore.readKeyEnvelope(context.envelopeId)).toBeUndefined();
  });

  it("cleans up resources when channel construction fails", async () => {
    await expect(createWorkspacePwaRuntime({
      databaseName: "workspace-runtime-failure-" + crypto.randomUUID(),
      opaqueWorkspaceChannelId: "opaque-workspace-failure",
      cryptoProvider: testCryptoProvider,
      createKdfWorkerClient: () => createTestKdf().client,
      createLockChannel: () => { throw new Error("channel unavailable"); }
    })).rejects.toThrow("channel unavailable");
  });
});
