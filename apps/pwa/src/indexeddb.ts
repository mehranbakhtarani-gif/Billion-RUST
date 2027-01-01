import { decryptRecord, encryptRecord, type EncryptedRecord, type RecordContext } from "./crypto.js";
import { validateWrappedDekEnvelope, type WrappedDekEnvelope } from "./key-envelope.js";
import type { WorkspaceKeySessionLease } from "./key-session.js";

const DATABASE_VERSION = 2;
const RECORDS_STORE = "encrypted_records";
const KEY_ENVELOPES_STORE = "key_envelopes";

interface StoredRecord {
  readonly recordId: string;
  readonly envelope: EncryptedRecord;
}

interface StoredKeyEnvelope {
  readonly envelopeId: string;
  readonly envelope: WrappedDekEnvelope;
}

export interface CommitContext {
  readonly tenantId: string;
  readonly deviceId: string;
  readonly schemaVersion: number;
}

export interface CommitResult {
  readonly revisionRecordId: string;
  readonly outboxRecordId: string;
}

function opaqueId(cryptoProvider: Crypto): string {
  return Array.from(cryptoProvider.getRandomValues(new Uint8Array(16)))
    .map((part) => part.toString(16).padStart(2, "0"))
    .join("");
}

function requestResult<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB request failed"));
  });
}

function transactionDone(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error ?? new Error("IndexedDB transaction aborted"));
    transaction.onerror = () => reject(transaction.error ?? new Error("IndexedDB transaction failed"));
  });
}


function equalBytes(left: Uint8Array | ArrayBuffer, right: Uint8Array | ArrayBuffer): boolean {
  const a = left instanceof Uint8Array ? left : new Uint8Array(left);
  const b = right instanceof Uint8Array ? right : new Uint8Array(right);
  return a.byteLength === b.byteLength && a.every((value, index) => value === b[index]);
}

function equalKeyEnvelopes(left: WrappedDekEnvelope, right: WrappedDekEnvelope): boolean {
  return left.version === right.version && left.kdf === right.kdf &&
    left.memoryKiB === right.memoryKiB && left.iterations === right.iterations &&
    left.parallelism === right.parallelism &&
    equalBytes(left.salt, right.salt) && equalBytes(left.nonce, right.nonce) &&
    equalBytes(left.ciphertext, right.ciphertext);
}

function validateEnvelopeId(envelopeId: string): void {
  if (typeof envelopeId !== "string" || envelopeId.length === 0 || envelopeId.length > 256) {
    throw new TypeError("envelopeId is required");
  }
}

export class IndexedDbLocalStore {
  private constructor(
    private readonly database: IDBDatabase,
    private readonly cryptoProvider: Crypto
  ) {}

  static async open(
    databaseName: string,
    cryptoProvider: Crypto = globalThis.crypto
  ): Promise<IndexedDbLocalStore> {
    if (!databaseName) throw new TypeError("databaseName is required");
    if (!globalThis.indexedDB) throw new Error("IndexedDB is unavailable");
    if (!cryptoProvider?.subtle) throw new Error("WebCrypto is unavailable");

    const request = indexedDB.open(databaseName, DATABASE_VERSION);
    const database = await new Promise<IDBDatabase>((resolve, reject) => {
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(RECORDS_STORE)) {
          db.createObjectStore(RECORDS_STORE, { keyPath: "recordId" });
        }
        if (!db.objectStoreNames.contains(KEY_ENVELOPES_STORE)) {
          db.createObjectStore(KEY_ENVELOPES_STORE, { keyPath: "envelopeId" });
        }
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error ?? new Error("Unable to open IndexedDB"));
      request.onblocked = () => reject(new Error("IndexedDB upgrade is blocked by another open tab"));
    });

    database.onversionchange = () => database.close();
    return new IndexedDbLocalStore(database, cryptoProvider);
  }

  private async commitRevisionAndOutbox(
    key: CryptoKey,
    context: CommitContext,
    revisionBytes: Uint8Array,
    outboxBytes: Uint8Array,
    signal?: AbortSignal
  ): Promise<CommitResult> {
    if (signal?.aborted) throw new DOMException("Operation aborted", "AbortError");
    const revisionRecordId = opaqueId(this.cryptoProvider);
    const outboxRecordId = opaqueId(this.cryptoProvider);
    const [revisionEnvelope, outboxEnvelope] = await Promise.all([
      encryptRecord(key, { ...context, recordId: revisionRecordId, purpose: "aggregate-revision" }, revisionBytes, this.cryptoProvider),
      encryptRecord(key, { ...context, recordId: outboxRecordId, purpose: "sync-outbox" }, outboxBytes, this.cryptoProvider)
    ]);
    if (signal?.aborted) throw new DOMException("Operation aborted", "AbortError");
    const transaction = this.database.transaction(RECORDS_STORE, "readwrite");
    const abortTransaction = () => {
      try { transaction.abort(); } catch { /* transaction already completed */ }
    };
    signal?.addEventListener("abort", abortTransaction, { once: true });
    const completed = transactionDone(transaction);
    try {
      if (signal?.aborted) abortTransaction();
      else {
        const records = transaction.objectStore(RECORDS_STORE);
        records.put({ recordId: revisionRecordId, envelope: revisionEnvelope } satisfies StoredRecord);
        records.put({ recordId: outboxRecordId, envelope: outboxEnvelope } satisfies StoredRecord);
      }
      await completed;
      if (signal?.aborted) throw new DOMException("Operation aborted", "AbortError");
      return { revisionRecordId, outboxRecordId };
    } catch (error) {
      abortTransaction();
      throw error;
    } finally {
      signal?.removeEventListener("abort", abortTransaction);
    }
  }

  async commitRevisionAndOutboxWithSession(
    session: WorkspaceKeySessionLease,
    context: CommitContext,
    revisionBytes: Uint8Array,
    outboxBytes: Uint8Array
  ): Promise<CommitResult> {
    return session.withKey((key, signal) =>
      this.commitRevisionAndOutbox(key, context, revisionBytes, outboxBytes, signal)
    );
  }

  async read(recordId: string): Promise<EncryptedRecord | undefined> {
    const transaction = this.database.transaction(RECORDS_STORE, "readonly");
    const completed = transactionDone(transaction);
    const stored = await requestResult<StoredRecord | undefined>(transaction.objectStore(RECORDS_STORE).get(recordId));
    await completed;
    return stored?.envelope;
  }

  async readDecryptedWithSession(session: WorkspaceKeySessionLease, context: RecordContext): Promise<Uint8Array | undefined> {
    return session.withKey(async (key, signal) => {
      const envelope = await this.read(context.recordId);
      if (signal.aborted) throw new DOMException("Operation aborted", "AbortError");
      if (!envelope) return undefined;
      return decryptRecord(key, context, envelope, this.cryptoProvider);
    });
  }

  async readAll(): Promise<readonly StoredRecord[]> {
    const transaction = this.database.transaction(RECORDS_STORE, "readonly");
    const completed = transactionDone(transaction);
    const records = await requestResult<StoredRecord[]>(transaction.objectStore(RECORDS_STORE).getAll());
    await completed;
    return records;
  }

  async putKeyEnvelope(envelopeId: string, envelope: WrappedDekEnvelope): Promise<void> {
    validateEnvelopeId(envelopeId);
    const transaction = this.database.transaction(KEY_ENVELOPES_STORE, "readwrite");
    const completed = transactionDone(transaction);
    try {
      transaction.objectStore(KEY_ENVELOPES_STORE).put({ envelopeId, envelope } satisfies StoredKeyEnvelope);
    } catch (error) {
      transaction.abort();
      throw error;
    }
    await completed;
  }

  /** Inserts a new envelope without replacing an existing workspace key. */
  async addKeyEnvelopeIfAbsent(envelopeId: string, envelope: WrappedDekEnvelope): Promise<void> {
    validateEnvelopeId(envelopeId);
    const transaction = this.database.transaction(KEY_ENVELOPES_STORE, "readwrite");
    const completed = transactionDone(transaction);
    try {
      transaction.objectStore(KEY_ENVELOPES_STORE).add({ envelopeId, envelope } satisfies StoredKeyEnvelope);
    } catch (error) {
      transaction.abort();
      throw error;
    }
    await completed;
  }

  async readKeyEnvelope(envelopeId: string): Promise<WrappedDekEnvelope | undefined> {
    validateEnvelopeId(envelopeId);
    const transaction = this.database.transaction(KEY_ENVELOPES_STORE, "readonly");
    const completed = transactionDone(transaction);
    const stored = await requestResult<StoredKeyEnvelope | undefined>(transaction.objectStore(KEY_ENVELOPES_STORE).get(envelopeId));
    await completed;
    return stored?.envelope;
  }

  /**
   * Atomically replaces a stored envelope only if it still matches the
   * caller's previously-read value. Concurrent rewrap attempts cannot
   * silently overwrite one another.
   */
  async replaceKeyEnvelopeIfMatches(
    envelopeId: string,
    expected: WrappedDekEnvelope,
    replacement: WrappedDekEnvelope
  ): Promise<boolean> {
    validateEnvelopeId(envelopeId);
    validateWrappedDekEnvelope(expected);
    validateWrappedDekEnvelope(replacement);

    return new Promise<boolean>((resolve, reject) => {
      const transaction = this.database.transaction(KEY_ENVELOPES_STORE, "readwrite");
      const store = transaction.objectStore(KEY_ENVELOPES_STORE);
      let replaced = false;
      const request = store.get(envelopeId) as IDBRequest<StoredKeyEnvelope | undefined>;

      request.onsuccess = () => {
        const current = request.result?.envelope;
        if (!current) return;
        try {
          validateWrappedDekEnvelope(current);
        } catch {
          return;
        }
        if (!equalKeyEnvelopes(current, expected)) return;
        try {
          store.put({ envelopeId, envelope: replacement } satisfies StoredKeyEnvelope);
          replaced = true;
        } catch (error) {
          try { transaction.abort(); } catch { /* transaction already completed */ }
          reject(error);
        }
      };
      request.onerror = () => {
        try { transaction.abort(); } catch { /* transaction already completed */ }
      };
      transaction.oncomplete = () => resolve(replaced);
      transaction.onabort = () => reject(transaction.error ?? new Error("Key-envelope compare-and-swap aborted"));
      transaction.onerror = () => reject(transaction.error ?? new Error("Key-envelope compare-and-swap failed"));
    });
  }

  async deleteKeyEnvelope(envelopeId: string): Promise<void> {
    validateEnvelopeId(envelopeId);
    const transaction = this.database.transaction(KEY_ENVELOPES_STORE, "readwrite");
    const completed = transactionDone(transaction);
    transaction.objectStore(KEY_ENVELOPES_STORE).delete(envelopeId);
    await completed;
  }

  close(): void {
    this.database.close();
  }
}
