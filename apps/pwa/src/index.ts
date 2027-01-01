export {
  createAesGcmKey, decryptRecord, encryptRecord,
  type EncryptedRecord, type RecordContext
} from "./crypto.js";

export {
  IndexedDbLocalStore, type CommitContext, type CommitResult
} from "./indexeddb.js";

export { KdfWorkerClient } from "./kdf-worker-client.js";
export { createKdfWorkerClient } from "./kdf-worker-factory.js";
export {
  isKdfDeriveRequest,
  isKdfWorkerResponse,
  type KdfDeriveRequest,
  type KdfWorkerResponse
} from "./kdf-worker-protocol.js";

export {
  createWrappedDek,
  unwrapDek,
  rewrapWrappedDek,
  validateWrappedDekEnvelope,
  type CreatedDekEnvelope,
  type KeyEnvelopeContext,
  type WrappedDekEnvelope
} from "./key-envelope.js";

export {
  createWorkspaceKey,
  unlockWorkspaceKey,
  rewrapWorkspaceKey,
  type CreatedWorkspaceKey,
  type KdfKeyDeriver
} from "./key-vault.js";
export {
  WorkspaceKeySession,
  type WorkspaceKeySessionState
} from "./key-session.js";
export {
  WorkspaceKeyTabCoordinator,
  createWorkspaceKeyTabCoordinator,
  type WorkspaceLockChannel
} from "./key-tab-coordinator.js";
export {
  WorkspaceKeyLifecycle,
  type WorkspaceKeyLockCoordinator
} from "./key-lifecycle.js";

export {
  createWorkspacePwaRuntime,
  type WorkspacePwaRuntime,
  type WorkspacePwaRuntimeOptions
} from "./workspace-runtime.js";
export type { WorkspaceKeySessionLease } from "./key-session.js";
