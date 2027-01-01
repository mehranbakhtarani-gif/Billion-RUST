import { encryptRecord, type EncryptedRecord } from "./crypto.js";

const DATABASE_VERSION = 1;
const RECORDS_STORE = "encrypted_records";

interface StoredRecord {
  readonly recordId: string;
  readonly envelope: EncryptedRecord;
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
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error ?? new Error("Unable to open IndexedDB"));
      request.onblocked = () => reject(new Error("IndexedDB upgrade is blocked by another open tab"));
    });

    database.onversionchange = () => database.close();
    return new IndexedDbLocalStore(database, cryptoProvider);
  }

  async commitRevisionAndOutbox(
    key: CryptoKey,
    context: CommitContext,
    revisionBytes: Uint8Array,
    outboxBytes: Uint8Array
  ): Promise<CommitResult> {
    // WebCrypto runs before the transaction; awaiting it inside IDB can auto-commit.
    const revisionRecordId = opaqueId(this.cryptoProvider);
    const outboxRecordId = opaqueId(this.cryptoProvider);

    const [revisionEnvelope, outboxEnvelope] = await Promise.all([
      encryptRecord(key, {
        ...context, recordId: revisionRecordId, purpose: "aggregate-revision"
      }, revisionBytes, this.cryptoProvider),
      encryptRecord(key, {
        ...context, recordId: outboxRecordId, purpose: "sync-outbox"
      }, outboxBytes, this.cryptoProvider)
    ]);

    const transaction = this.database.transaction(RECORDS_STORE, "readwrite");
    const completed = transactionDone(transaction);
    try {
      const store = transaction.objectStore(RECORDS_STORE);
      store.put({ recordId: revisionRecordId, envelope: revisionEnvelope } satisfies StoredRecord);
      store.put({ recordId: outboxRecordId, envelope: outboxEnvelope } satisfies StoredRecord);
    } catch (error) {
      transaction.abort();
      throw error;
    }
    await completed;
    return { revisionRecordId, outboxRecordId };
  }

  async read(recordId: string): Promise<EncryptedRecord | undefined> {
    const transaction = this.database.transaction(RECORDS_STORE, "readonly");
    const completed = transactionDone(transaction);
    const stored = await requestResult<StoredRecord | undefined>(
      transaction.objectStore(RECORDS_STORE).get(recordId)
    );
    await completed;
    return stored?.envelope;
  }

  async readAll(): Promise<readonly StoredRecord[]> {
    const transaction = this.database.transaction(RECORDS_STORE, "readonly");
    const completed = transactionDone(transaction);
    const records = await requestResult<StoredRecord[]>(
      transaction.objectStore(RECORDS_STORE).getAll()
    );
    await completed;
    return records;
  }

  close(): void {
    this.database.close();
  }
}
