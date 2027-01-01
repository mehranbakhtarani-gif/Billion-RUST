const ENVELOPE_VERSION = 1 as const;
const KDF_ID = "argon2id-rust-prototype-v1" as const;
const KDF_MEMORY_KIB = 19 * 1024;
const KDF_ITERATIONS = 2;
const KDF_PARALLELISM = 1;
const SALT_BYTES = 16;
const NONCE_BYTES = 12;
const TAG_BITS = 128;
const encoder = new TextEncoder();

export interface KeyEnvelopeContext {
  readonly tenantId: string;
  readonly deviceId: string;
  readonly envelopeId: string;
}

export interface WrappedDekEnvelope {
  readonly version: typeof ENVELOPE_VERSION;
  readonly kdf: typeof KDF_ID;
  readonly memoryKiB: typeof KDF_MEMORY_KIB;
  readonly iterations: typeof KDF_ITERATIONS;
  readonly parallelism: typeof KDF_PARALLELISM;
  readonly salt: Uint8Array;
  readonly nonce: Uint8Array;
  readonly ciphertext: ArrayBuffer;
}

export interface CreatedDekEnvelope {
  readonly key: CryptoKey;
  readonly envelope: WrappedDekEnvelope;
}

function validateContext(context: KeyEnvelopeContext): void {
  for (const field of ["tenantId", "deviceId", "envelopeId"] as const) {
    if (typeof context[field] !== "string" || context[field].length === 0 || context[field].length > 256) {
      throw new TypeError("Invalid key-envelope context");
    }
  }
}

function aad(context: KeyEnvelopeContext): Uint8Array {
  validateContext(context);
  return encoder.encode(JSON.stringify([
    "billion-rust-dek-envelope",
    ENVELOPE_VERSION,
    KDF_ID,
    KDF_MEMORY_KIB,
    KDF_ITERATIONS,
    KDF_PARALLELISM,
    context.tenantId,
    context.deviceId,
    context.envelopeId,
    "dek-wrap"
  ]));
}

function assertKek(kek: CryptoKey): void {
  if (kek.type !== "secret" || kek.algorithm.name !== "AES-GCM" ||
      kek.extractable || !kek.usages.includes("encrypt") || !kek.usages.includes("decrypt")) {
    throw new TypeError("A non-extractable AES-GCM KEK is required");
  }
}

export function validateWrappedDekEnvelope(envelope: WrappedDekEnvelope): void {
  if (!envelope || envelope.version !== ENVELOPE_VERSION || envelope.kdf !== KDF_ID ||
      envelope.memoryKiB !== KDF_MEMORY_KIB || envelope.iterations !== KDF_ITERATIONS ||
      envelope.parallelism !== KDF_PARALLELISM ||
      !(envelope.salt instanceof Uint8Array) || envelope.salt.byteLength !== SALT_BYTES ||
      !(envelope.nonce instanceof Uint8Array) || envelope.nonce.byteLength !== NONCE_BYTES ||
      !(envelope.ciphertext instanceof ArrayBuffer) || envelope.ciphertext.byteLength !== 32 + TAG_BITS / 8) {
    throw new Error("Unsupported or malformed DEK envelope");
  }
}

export async function createWrappedDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  salt: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CreatedDekEnvelope> {
  assertKek(kek);
  if (!(salt instanceof Uint8Array) || salt.byteLength !== SALT_BYTES) {
    throw new TypeError("A 16-byte KDF salt is required");
  }
  const generatedDek = await cryptoProvider.subtle.generateKey(
    { name: "AES-GCM", length: 256 }, true, ["encrypt", "decrypt"]
  );
  const exported = new Uint8Array(await cryptoProvider.subtle.exportKey("raw", generatedDek));
  try {
    const nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    const ciphertext = await cryptoProvider.subtle.encrypt(
      { name: "AES-GCM", iv: nonce, additionalData: aad(context), tagLength: TAG_BITS },
      kek,
      exported
    );
    const key = await cryptoProvider.subtle.importKey(
      "raw", exported, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
    );
    return {
      key,
      envelope: {
        version: ENVELOPE_VERSION,
        kdf: KDF_ID,
        memoryKiB: KDF_MEMORY_KIB,
        iterations: KDF_ITERATIONS,
        parallelism: KDF_PARALLELISM,
        salt: Uint8Array.from(salt),
        nonce,
        ciphertext
      }
    };
  } finally {
    exported.fill(0);
  }
}

export async function unwrapDek(
  kek: CryptoKey,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CryptoKey> {
  assertKek(kek);
  validateWrappedDekEnvelope(envelope);
  let rawDek: Uint8Array | undefined;
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: envelope.nonce,
        additionalData: aad(context),
        tagLength: TAG_BITS
      },
      kek,
      envelope.ciphertext
    );
    rawDek = new Uint8Array(plaintext);
    if (rawDek.byteLength !== 32) throw new Error("Invalid DEK length");
    return await cryptoProvider.subtle.importKey(
      "raw", rawDek, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]
    );
  } catch {
    throw new Error("DEK envelope authentication failed");
  } finally {
    rawDek?.fill(0);
  }
}


/**
 * Rewraps the existing DEK under a new KEK. The DEK is only transiently
 * present as plaintext inside this function and is never returned to callers.
 */
export async function rewrapWrappedDek(
  oldKek: CryptoKey,
  newKek: CryptoKey,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  newSalt: Uint8Array,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<WrappedDekEnvelope> {
  assertKek(oldKek);
  assertKek(newKek);
  validateWrappedDekEnvelope(envelope);
  if (!(newSalt instanceof Uint8Array) || newSalt.byteLength !== SALT_BYTES ||
      newSalt.every((value, index) => value === envelope.salt[index])) {
    throw new TypeError("A fresh 16-byte KDF salt is required");
  }

  let rawDek: Uint8Array | undefined;
  try {
    const plaintext = await cryptoProvider.subtle.decrypt(
      {
        name: "AES-GCM",
        iv: envelope.nonce,
        additionalData: aad(context),
        tagLength: TAG_BITS
      },
      oldKek,
      envelope.ciphertext
    );
    rawDek = new Uint8Array(plaintext);
    if (rawDek.byteLength !== 32) throw new Error("Invalid DEK length");

    let nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    while (nonce.every((value, index) => value === envelope.nonce[index])) {
      nonce = cryptoProvider.getRandomValues(new Uint8Array(NONCE_BYTES));
    }
    const ciphertext = await cryptoProvider.subtle.encrypt(
      { name: "AES-GCM", iv: nonce, additionalData: aad(context), tagLength: TAG_BITS },
      newKek,
      rawDek
    );
    return {
      version: envelope.version,
      kdf: envelope.kdf,
      memoryKiB: envelope.memoryKiB,
      iterations: envelope.iterations,
      parallelism: envelope.parallelism,
      salt: Uint8Array.from(newSalt),
      nonce,
      ciphertext
    };
  } catch {
    throw new Error("DEK rewrap authentication failed");
  } finally {
    rawDek?.fill(0);
  }
}
