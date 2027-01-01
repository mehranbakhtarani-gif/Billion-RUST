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
  messageError(): void { this.dispatchEvent(new Event("messageerror")); }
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

  it("permanently closes after a worker runtime failure", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const failed = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.fail();
    await expect(failed).rejects.toThrow("KDF worker failed");
    expect(worker.terminated).toBe(true);
    await expect(client.deriveKey(new Uint8Array([1]), new Uint8Array(16)))
      .rejects.toThrow("KDF worker client is closed");
    expect(worker.sent).toHaveLength(1);
  });

  it("permanently closes after a message deserialization failure", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const failed = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.messageError();
    await expect(failed).rejects.toThrow("KDF worker message could not be deserialized");
    expect(worker.terminated).toBe(true);
    await expect(client.deriveKey(new Uint8Array([1]), new Uint8Array(16)))
      .rejects.toThrow("KDF worker client is closed");
    expect(worker.sent).toHaveLength(1);
  });

  it("permanently closes after malformed or invalid key responses", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const pending = client.deriveKey(new Uint8Array([1]), new Uint8Array(16));
    worker.respond({ id: 1, ok: true, key: new ArrayBuffer(32) });
    await expect(pending).rejects.toThrow("Malformed KDF worker response");
    expect(worker.terminated).toBe(true);
    await expect(client.deriveKey(new Uint8Array([1]), new Uint8Array(16)))
      .rejects.toThrow("KDF worker client is closed");
  });
});
