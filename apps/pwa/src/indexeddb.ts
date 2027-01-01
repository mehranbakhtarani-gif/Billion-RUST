import { decryptRecord, encryptRecord, type EncryptedRecord, type RecordContext } from "./crypto.js";
import type { WrappedDekEnvelope } from "./key-envelope.js";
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
