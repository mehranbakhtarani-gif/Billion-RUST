import type { IndexedDbLocalStore } from "./indexeddb.js";
import type { KeyEnvelopeContext } from "./key-envelope.js";
import { createWorkspaceKey, rewrapWorkspaceKey, type KdfKeyDeriver } from "./key-vault.js";
import type { WorkspaceKeySession } from "./key-session.js";

/** A lock coordinator must lock this session and notify sibling tabs. */
export interface WorkspaceKeyLockCoordinator {
  lock(): void;
}

/**
 * Coordinates local key enrollment and unlock. A new envelope is persisted
 * with insert-only semantics before any DEK is activated in the session.
 */
export class WorkspaceKeyLifecycle {
  private generation = 0;
  private readonly pendingCreations = new Set<string>();

  constructor(
    private readonly store: IndexedDbLocalStore,
    private readonly session: WorkspaceKeySession,
    private readonly lockCoordinator: WorkspaceKeyLockCoordinator
  ) {}

  async createAndActivate(
    passphrase: Uint8Array,
    context: KeyEnvelopeContext,
    kdf: KdfKeyDeriver,
    cryptoProvider: Crypto = globalThis.crypto
  ): Promise<void> {
    if (this.pendingCreations.has(context.envelopeId)) {
      throw new Error("Workspace key creation is already in progress");
    }
    this.pendingCreations.add(context.envelopeId);
    const operation = ++this.generation;
    let persisted = false;
    try {
      const created = await createWorkspaceKey(passphrase, context, kdf, cryptoProvider);
      if (operation !== this.generation) throw new Error("Workspace key creation was superseded");

      await this.store.addKeyEnvelopeIfAbsent(context.envelopeId, created.envelope);
      persisted = true;
      if (operation !== this.generation) throw new Error("Workspace key creation was superseded");

      // This also locks sibling tabs before the new DEK becomes active here.
      this.lockCoordinator.lock();
      this.session.activate(created.key);
    } catch (error) {
      if (persisted) {
        try {
          await this.store.deleteKeyEnvelope(context.envelopeId);
        } catch {
          throw new Error("Workspace key activation failed; persisted envelope cleanup also failed");
        }
      }
      throw error;
    } finally {
      this.pendingCreations.delete(context.envelopeId);
    }
  }

  async unlockFromStore(
    passphrase: Uint8Array,
    context: KeyEnvelopeContext,
    kdf: KdfKeyDeriver,
    cryptoProvider: Crypto = globalThis.crypto
  ): Promise<void> {
    if (this.pendingCreations.has(context.envelopeId)) {
      throw new Error("Workspace key creation is still in progress");
    }
    const operation = ++this.generation;
    const envelope = await this.store.readKeyEnvelope(context.envelopeId);
    if (operation !== this.generation) throw new Error("Workspace key unlock was superseded");
    if (!envelope) throw new Error("Workspace key envelope was not found");
    await this.session.unlock(passphrase, context, envelope, kdf, cryptoProvider);
  }

  /**
   * Changes the passphrase-derived KEK without changing the DEK or record
   * ciphertext. The workspace is locked first and remains locked after the
   * envelope is atomically replaced; callers must unlock with the new phrase.
   */
  async rewrapFromStore(
    currentPassphrase: Uint8Array,
    newPassphrase: Uint8Array,
    context: KeyEnvelopeContext,
    kdf: KdfKeyDeriver,
    cryptoProvider: Crypto = globalThis.crypto
  ): Promise<void> {
    if (this.pendingCreations.has(context.envelopeId)) {
      throw new Error("Workspace key creation is still in progress");
    }
    const operation = ++this.generation;
    this.lockCoordinator.lock();

    const current = await this.store.readKeyEnvelope(context.envelopeId);
    if (operation !== this.generation) throw new Error("Workspace key rewrap was superseded");
    if (!current) throw new Error("Workspace key envelope was not found");

    const replacement = await rewrapWorkspaceKey(
      currentPassphrase, newPassphrase, context, current, kdf, cryptoProvider
    );
    if (operation !== this.generation) throw new Error("Workspace key rewrap was superseded");

    const replaced = await this.store.replaceKeyEnvelopeIfMatches(
      context.envelopeId, current, replacement
    );
    if (!replaced) throw new Error("Workspace key envelope changed concurrently; rewrap was not saved");
  }

  /** Invalidates pending local work after the coordinator has applied a remote lock. */
  invalidatePendingOperations(): void {
    this.generation += 1;
  }

  lock(): void {
    this.invalidatePendingOperations();
    this.lockCoordinator.lock();
  }
}
