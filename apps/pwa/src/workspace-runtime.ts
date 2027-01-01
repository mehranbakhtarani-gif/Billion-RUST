import { IndexedDbLocalStore } from "./indexeddb.js";
import { KdfWorkerClient } from "./kdf-worker-client.js";
import { createKdfWorkerClient as createDefaultKdfWorkerClient } from "./kdf-worker-factory.js";
import {
  createWorkspaceKeyTabCoordinator,
  type WorkspaceLockChannel
} from "./key-tab-coordinator.js";
import { WorkspaceKeyLifecycle } from "./key-lifecycle.js";
import { WorkspaceKeySession, type WorkspaceKeySessionLease, type WorkspaceKeySessionState } from "./key-session.js";
import type { KeyEnvelopeContext } from "./key-envelope.js";
import type { KdfKeyDeriver } from "./key-vault.js";

export interface WorkspacePwaRuntimeOptions {
  /** Browser-local database name; do not encode tenant or user secrets in it. */
  readonly databaseName: string;
  /** Stable opaque identifier shared by tabs for the same workspace lock channel. */
  readonly opaqueWorkspaceChannelId: string;
  readonly cryptoProvider?: Crypto;
  /** Factory, not a long-lived Worker: each derivation gets an isolated Worker lifetime. */
  readonly createKdfWorkerClient?: () => KdfWorkerClient;
  readonly createLockChannel?: (name: string) => WorkspaceLockChannel;
}

export interface WorkspacePwaRuntime {
  readonly localStore: IndexedDbLocalStore;
  /** Read/operation-only view; activation and locking stay inside this runtime. */
  readonly session: WorkspaceKeySessionLease;
  readonly state: WorkspaceKeySessionState;
  createAndActivate(passphrase: Uint8Array, context: KeyEnvelopeContext): Promise<void>;
  unlockFromStore(passphrase: Uint8Array, context: KeyEnvelopeContext): Promise<void>;
  rewrapFromStore(currentPassphrase: Uint8Array, newPassphrase: Uint8Array, context: KeyEnvelopeContext): Promise<void>;
  lock(): void;
  dispose(): void;
}

/**
 * Browser composition root for the encrypted local-store/key subsystem.
 * A fresh KDF Worker is scoped to one derivation and always closed afterward.
 * This avoids reusing a Worker after a terminal protocol/runtime fault.
 */
export async function createWorkspacePwaRuntime(
  options: WorkspacePwaRuntimeOptions
): Promise<WorkspacePwaRuntime> {
  if (!options.databaseName) throw new TypeError("databaseName is required");
  if (!options.opaqueWorkspaceChannelId) throw new TypeError("opaqueWorkspaceChannelId is required");

  const cryptoProvider = options.cryptoProvider ?? globalThis.crypto;
  const store = await IndexedDbLocalStore.open(options.databaseName, cryptoProvider);
  let coordinator: ReturnType<typeof createWorkspaceKeyTabCoordinator> | undefined;
  const session = new WorkspaceKeySession();
  const createWorker = options.createKdfWorkerClient ?? createDefaultKdfWorkerClient;
  const kdf: KdfKeyDeriver = {
    async deriveKey(passphrase, salt) {
      const client = createWorker();
      try {
        return await client.deriveKey(passphrase, salt);
      } finally {
        client.close();
      }
    }
  };

  try {
    let lifecycle: WorkspaceKeyLifecycle | undefined;
    const invalidateLifecycle = () => lifecycle?.invalidatePendingOperations();
    coordinator = options.createLockChannel
      ? createWorkspaceKeyTabCoordinator(session, options.opaqueWorkspaceChannelId, options.createLockChannel, invalidateLifecycle)
      : createWorkspaceKeyTabCoordinator(session, options.opaqueWorkspaceChannelId, undefined, invalidateLifecycle);
    lifecycle = new WorkspaceKeyLifecycle(store, session, coordinator);
    let disposed = false;

    const assertActive = (): void => {
      if (disposed) throw new Error("Workspace PWA runtime is disposed");
    };

    return {
      localStore: store,
      session,
      get state() { return session.state; },
      async createAndActivate(passphrase, context) {
        assertActive();
        await lifecycle!.createAndActivate(passphrase, context, kdf, cryptoProvider);
      },
      async unlockFromStore(passphrase, context) {
        assertActive();
        await lifecycle!.unlockFromStore(passphrase, context, kdf, cryptoProvider);
      },
      async rewrapFromStore(currentPassphrase, newPassphrase, context) {
        assertActive();
        await lifecycle!.rewrapFromStore(currentPassphrase, newPassphrase, context, kdf, cryptoProvider);
      },
      lock() {
        assertActive();
        lifecycle!.lock();
      },
      dispose() {
        if (disposed) return;
        disposed = true;
        try {
          lifecycle!.lock();
        } finally {
          coordinator!.dispose();
          store.close();
        }
      }
    };
  } catch (error) {
    coordinator?.dispose();
    store.close();
    throw error;
  }
}
