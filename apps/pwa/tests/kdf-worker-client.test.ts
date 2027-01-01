import { describe, expect, it, vi } from "vitest";
import { KdfWorkerClient } from "../src/kdf-worker-client.js";

class FakeWorker extends EventTarget {
  readonly sent: Array<{ message: unknown; transfer: Transferable[] }> = [];
  terminated = false;
  postMessage(message: unknown, transfer: Transferable[] = []): void { this.sent.push({ message, transfer }); }
  terminate(): void { this.terminated = true; }
  respond(data: unknown): void { this.dispatchEvent(new MessageEvent("message", { data })); }
  fail(): void {
    const event = new Event("error");
    Object.defineProperty(event, "preventDefault", { value: vi.fn() });
    this.dispatchEvent(event);
  }
}

function fakeCryptoKey(): CryptoKey {
  return {
    type: "secret",
    extractable: false,
    algorithm: { name: "AES-GCM", length: 256 },
    usages: ["encrypt", "decrypt"]
  } as CryptoKey;
}

describe("KdfWorkerClient", () => {
  it("transfers private input copies and resolves a non-extractable CryptoKey", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const password = new Uint8Array([1, 2, 3]);
    const salt = new Uint8Array(16).fill(7);
    const result = client.deriveKey(password, salt);
    const sent = worker.sent[0]!.message as { id: number; type: string };
    expect(sent.type).toBe("derive");
    expect(worker.sent[0]!.transfer).toHaveLength(2);
    expect(password).toEqual(new Uint8Array([1, 2, 3]));
    expect(salt).toEqual(new Uint8Array(16).fill(7));
    const key = fakeCryptoKey();
    worker.respond({ id: sent.id, ok: true, key });
    expect(await result).toBe(key);
    client.close();
    expect(worker.terminated).toBe(true);
  });

  it("rejects invalid inputs before dispatch", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    await expect(client.deriveKey(new Uint8Array(), new Uint8Array(16))).rejects.toThrow();
    await expect(client.deriveKey(new Uint8Array([1]), new Uint8Array(15))).rejects.toThrow();
    await expect(client.deriveKey(new Uint8Array(1025), new Uint8Array(16))).rejects.toThrow();
    expect(worker.sent).toHaveLength(0);
    client.close();
  });

  it("rejects pending requests when the worker fails or closes", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const failed = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.fail();
    await expect(failed).rejects.toThrow("KDF worker failed");
    const closing = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    client.close();
    await expect(closing).rejects.toThrow("KDF worker client closed");
  });

  it("rejects key objects with missing or malformed usages", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const pending = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.respond({ id: 1, ok: true, key: {
      type: "secret", extractable: false,
      algorithm: { name: "AES-GCM", length: 256 }, usages: undefined
    } });
    await expect(pending).rejects.toThrow("Malformed KDF worker response");
    client.close();
  });

  it("rejects malformed or extractable key responses", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const pending = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.respond({ id: 1, ok: true, key: new ArrayBuffer(32) });
    await expect(pending).rejects.toThrow("Malformed KDF worker response");
    client.close();
  });
});
