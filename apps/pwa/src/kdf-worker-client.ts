import { isKdfWorkerResponse, type KdfDeriveRequest } from "./kdf-worker-protocol.js";

interface PendingRequest {
  readonly resolve: (key: Uint8Array) => void;
  readonly reject: (error: Error) => void;
}

export class KdfWorkerClient {
  private nextId = 1;
  private readonly pending = new Map<number, PendingRequest>();
  private closed = false;

  constructor(private readonly worker: Worker) {
    worker.addEventListener("message", this.onMessage);
    worker.addEventListener("error", this.onError);
    worker.addEventListener("messageerror", this.onMessageError);
  }

  derive(passphrase: Uint8Array, salt: Uint8Array): Promise<Uint8Array> {
    if (this.closed) return Promise.reject(new Error("KDF worker client is closed"));
    if (!(passphrase instanceof Uint8Array) || passphrase.byteLength === 0) {
      return Promise.reject(new TypeError("passphrase must be a non-empty Uint8Array"));
    }
    if (!(salt instanceof Uint8Array) || salt.byteLength !== 16) {
      return Promise.reject(new TypeError("salt must contain exactly 16 bytes"));
    }

    const id = this.nextId++;
    if (!Number.isSafeInteger(id)) return Promise.reject(new Error("KDF request identifier exhausted"));

    // Transfer private copies so the caller's buffers are never detached.
    const passwordCopy = Uint8Array.from(passphrase);
    const saltCopy = Uint8Array.from(salt);
    const request: KdfDeriveRequest = {
      id,
      type: "derive",
      password: passwordCopy.buffer,
      salt: saltCopy.buffer
    };

    return new Promise<Uint8Array>((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        this.worker.postMessage(request, [request.password, request.salt]);
      } catch (error) {
        this.pending.delete(id);
        passwordCopy.fill(0);
        saltCopy.fill(0);
        reject(error instanceof Error ? error : new Error("Unable to dispatch KDF request"));
      }
    });
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.worker.removeEventListener("message", this.onMessage);
    this.worker.removeEventListener("error", this.onError);
    this.worker.removeEventListener("messageerror", this.onMessageError);
    this.worker.terminate();
    this.rejectPending(new Error("KDF worker client closed"));
  }

  private readonly onMessage = (event: MessageEvent<unknown>): void => {
    if (!isKdfWorkerResponse(event.data)) {
      this.rejectPending(new Error("Malformed KDF worker response"));
      return;
    }
    const pending = this.pending.get(event.data.id);
    if (!pending) return;
    this.pending.delete(event.data.id);
    if (event.data.ok) pending.resolve(new Uint8Array(event.data.key));
    else pending.reject(new Error(event.data.error || "KDF derivation failed"));
  };

  private readonly onError = (event: ErrorEvent): void => {
    event.preventDefault();
    this.rejectPending(new Error("KDF worker failed"));
  };

  private readonly onMessageError = (): void => {
    this.rejectPending(new Error("KDF worker message could not be deserialized"));
  };

  private rejectPending(error: Error): void {
    for (const pending of this.pending.values()) pending.reject(error);
    this.pending.clear();
  }
}
