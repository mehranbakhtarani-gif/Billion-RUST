import { describe, expect, it, vi } from "vitest";
import { KdfWorkerClient } from "../src/kdf-worker-client.js";

class FakeWorker extends EventTarget {
  readonly sent: Array<{ message: unknown; transfer: Transferable[] }> = [];
  terminated = false;

  postMessage(message: unknown, transfer: Transferable[] = []): void {
    this.sent.push({ message, transfer });
  }

  terminate(): void {
    this.terminated = true;
  }

  respond(data: unknown): void {
    this.dispatchEvent(new MessageEvent("message", { data }));
  }

  fail(): void {
    const event = new Event("error");
    Object.defineProperty(event, "preventDefault", { value: vi.fn() });
    this.dispatchEvent(event);
  }
}

describe("KdfWorkerClient", () => {
  it("transfers private copies and resolves a 32-byte derived key", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const password = new Uint8Array([1, 2, 3]);
    const salt = new Uint8Array(16).fill(7);

    const result = client.derive(password, salt);
    const sent = worker.sent[0]!.message as {
      id: number; type: string; password: ArrayBuffer; salt: ArrayBuffer;
    };
    expect(sent.type).toBe("derive");
    expect(worker.sent[0]!.transfer).toHaveLength(2);
    expect(password).toEqual(new Uint8Array([1, 2, 3]));
    expect(salt).toEqual(new Uint8Array(16).fill(7));

    worker.respond({ id: sent.id, ok: true, key: new Uint8Array(32).fill(9).buffer });
    expect(await result).toEqual(new Uint8Array(32).fill(9));
    client.close();
    expect(worker.terminated).toBe(true);
  });

  it("rejects invalid inputs before dispatch", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    await expect(client.derive(new Uint8Array(), new Uint8Array(16))).rejects.toThrow();
    await expect(client.derive(new Uint8Array([1]), new Uint8Array(15))).rejects.toThrow();
    expect(worker.sent).toHaveLength(0);
    client.close();
  });

  it("rejects pending requests when the worker fails or closes", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const failed = client.derive(new Uint8Array([1]), new Uint8Array(16));
    worker.fail();
    await expect(failed).rejects.toThrow("KDF worker failed");

    const closing = client.derive(new Uint8Array([1]), new Uint8Array(16));
    client.close();
    await expect(closing).rejects.toThrow("KDF worker client closed");
  });

  it("rejects malformed successful responses", async () => {
    const worker = new FakeWorker();
    const client = new KdfWorkerClient(worker as unknown as Worker);
    const pending = client.derive(new Uint8Array([1]), new Uint8Array(16));
    worker.respond({ id: 1, ok: true, key: new ArrayBuffer(12) });
    await expect(pending).rejects.toThrow("Malformed KDF worker response");
    client.close();
  });
});
