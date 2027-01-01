import { unlockWorkspaceKey, type KdfKeyDeriver } from "./key-vault.js";
import type { KeyEnvelopeContext, WrappedDekEnvelope } from "./key-envelope.js";

export type WorkspaceKeySessionState = "locked" | "unlocking" | "unlocked";

/** Least-privilege surface for components that only need session-bound operations. */
export interface WorkspaceKeySessionLease {
  withKey<T>(operation: (key: CryptoKey, signal: AbortSignal) => T | Promise<T>): Promise<T>;
}

function assertActiveDek(key: CryptoKey): void {
  if (key.type !== "secret" || key.algorithm.name !== "AES-GCM" ||
      key.extractable || !key.usages.includes("encrypt") || !key.usages.includes("decrypt")) {
    throw new TypeError("A non-extractable AES-GCM workspace DEK is required");
  }
}

/** Holds only the active non-extractable DEK handle in memory. */
export class WorkspaceKeySession implements WorkspaceKeySessionLease {
  private generation = 0;
  private activeKey: CryptoKey | undefined;
  private currentState: WorkspaceKeySessionState = "locked";

  get state(): WorkspaceKeySessionState {
    return this.currentState;
  }

  private requireKey(): CryptoKey {
    if (this.currentState !== "unlocked" || !this.activeKey) {
      throw new Error("Workspace key session is locked");
    }
    return this.activeKey;
  }

  activate(key: CryptoKey): void {
    assertActiveDek(key);
    this.invalidateActiveOperations();
    this.generation += 1;
    this.activeKey = key;
    this.currentState = "unlocked";
  }

  async unlock(
    passphrase: Uint8Array,
    context: KeyEnvelopeContext,
    envelope: WrappedDekEnvelope,
    kdf: KdfKeyDeriver,
    cryptoProvider: Crypto = globalThis.crypto
  ): Promise<void> {
    this.invalidateActiveOperations();
    const operation = ++this.generation;
    this.activeKey = undefined;
    this.currentState = "unlocking";
    try {
      const key = await unlockWorkspaceKey(passphrase, context, envelope, kdf, cryptoProvider);
      if (operation !== this.generation) {
        throw new Error("Workspace key unlock was superseded");
      }
      this.activeKey = key;
      this.currentState = "unlocked";
    } catch (error) {
      if (operation === this.generation) {
        this.activeKey = undefined;
        this.currentState = "locked";
      }
      throw error;
    }
  }

  private readonly activeOperations = new Set<AbortController>();

  /**
   * Runs protected work under a revocable session lease.
   * Lock aborts the supplied signal and invalidates the result. Operations
   * must observe the signal and avoid committing side effects after abort.
   */
  async withKey<T>(
    operation: (key: CryptoKey, signal: AbortSignal) => T | Promise<T>
  ): Promise<T> {
    const key = this.requireKey();
    const generation = this.generation;
    const controller = new AbortController();
    this.activeOperations.add(controller);
    try {
      const result = await operation(key, controller.signal);
      if (controller.signal.aborted || generation !== this.generation ||
          this.currentState !== "unlocked" || this.activeKey !== key) {
        throw new Error("Workspace key operation was invalidated");
      }
      return result;
    } finally {
      this.activeOperations.delete(controller);
    }
  }

  private invalidateActiveOperations(): void {
    for (const controller of this.activeOperations) controller.abort();
    this.activeOperations.clear();
  }

  lock(): void {
    this.generation += 1;
    this.currentState = "locked";
    this.activeKey = undefined;
    this.invalidateActiveOperations();
  }
}
