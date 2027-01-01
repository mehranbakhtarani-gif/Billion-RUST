import {
  createWrappedDek,
  rewrapWrappedDek,
  unwrapDek,
  validateWrappedDekEnvelope,
  type KeyEnvelopeContext,
  type WrappedDekEnvelope
} from "./key-envelope.js";

export interface KdfKeyDeriver {
  deriveKey(passphrase: Uint8Array, salt: Uint8Array): Promise<CryptoKey>;
}

export interface CreatedWorkspaceKey {
  readonly key: CryptoKey;
  readonly envelope: WrappedDekEnvelope;
}

function validatePassphraseBytes(passphrase: Uint8Array): void {
  if (!(passphrase instanceof Uint8Array) || passphrase.byteLength === 0 || passphrase.byteLength > 1024) {
    throw new TypeError("Passphrase must contain 1 to 1024 UTF-8 bytes");
  }
}

export async function createWorkspaceKey(
  passphrase: Uint8Array,
  context: KeyEnvelopeContext,
  kdf: KdfKeyDeriver,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CreatedWorkspaceKey> {
  validatePassphraseBytes(passphrase);
  const salt = cryptoProvider.getRandomValues(new Uint8Array(16));
  const kek = await kdf.deriveKey(passphrase, salt);
  const created = await createWrappedDek(kek, context, salt, cryptoProvider);
  return created;
}

export async function unlockWorkspaceKey(
  passphrase: Uint8Array,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  kdf: KdfKeyDeriver,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<CryptoKey> {
  validatePassphraseBytes(passphrase);
  validateWrappedDekEnvelope(envelope);
  const kek = await kdf.deriveKey(passphrase, envelope.salt);
  return unwrapDek(kek, context, envelope, cryptoProvider);
}


/** Changes the passphrase-derived KEK without changing the underlying DEK. */
export async function rewrapWorkspaceKey(
  currentPassphrase: Uint8Array,
  newPassphrase: Uint8Array,
  context: KeyEnvelopeContext,
  envelope: WrappedDekEnvelope,
  kdf: KdfKeyDeriver,
  cryptoProvider: Crypto = globalThis.crypto
): Promise<WrappedDekEnvelope> {
  validatePassphraseBytes(currentPassphrase);
  validatePassphraseBytes(newPassphrase);
  validateWrappedDekEnvelope(envelope);

  const oldKek = await kdf.deriveKey(currentPassphrase, envelope.salt);
  const newSalt = cryptoProvider.getRandomValues(new Uint8Array(16));
  if (newSalt.every((value, index) => value === envelope.salt[index])) {
    newSalt[0] = newSalt[0]! ^ 1;
  }
  const newKek = await kdf.deriveKey(newPassphrase, newSalt);
  return rewrapWrappedDek(oldKek, newKek, context, envelope, newSalt, cryptoProvider);
}
