import initKdf, { derive_kek_bytes } from "./generated/accounting_kdf.js";
import { isKdfDeriveRequest, type KdfWorkerResponse } from "./kdf-worker-protocol.js";

const workerScope = self as unknown as {
  addEventListener(type: "message", listener: (event: MessageEvent<unknown>) => void): void;
  postMessage(message: unknown, transfer?: Transferable[]): void;
};

let initialization: Promise<unknown> | undefined;

workerScope.addEventListener("message", async (event) => {
  const request = event.data;
  if (!isKdfDeriveRequest(request)) return;

  const password = new Uint8Array(request.password);
  const salt = new Uint8Array(request.salt);
  let derived: Uint8Array | undefined;

  try {
    initialization ??= initKdf();
    await initialization;
    derived = derive_kek_bytes(password, salt);
    const key = await crypto.subtle.importKey(
      "raw",
      derived,
      { name: "AES-GCM" },
      false,
      ["encrypt", "decrypt"]
    );
    const response: KdfWorkerResponse = { id: request.id, ok: true, key };
    workerScope.postMessage(response);
  } catch {
    const response: KdfWorkerResponse = {
      id: request.id,
      ok: false,
      error: "key_derivation_failed"
    };
    workerScope.postMessage(response);
  } finally {
    password.fill(0);
    salt.fill(0);
    derived?.fill(0);
  }
});
