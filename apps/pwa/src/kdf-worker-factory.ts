import { KdfWorkerClient } from "./kdf-worker-client.js";

export function createKdfWorkerClient(): KdfWorkerClient {
  const worker = new Worker(
    new URL("./kdf-worker.js", import.meta.url),
    { type: "module", name: "billion-rust-kdf" }
  );
  return new KdfWorkerClient(worker);
}
