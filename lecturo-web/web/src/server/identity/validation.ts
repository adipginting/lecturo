/**
 * Account rules for email and password validation.
 */

export const MIN_PASSWORD_LENGTH = 12;

export type IdentityErrorCode =
  'invalid_email' | 'weak_password' | 'email_taken' | 'invalid_credentials' | 'no_session';

/** An expected identity failure; handlers map the code to the HTTP envelope. */
export class IdentityError extends Error {
  readonly code: IdentityErrorCode;

  constructor(code: IdentityErrorCode, message: string) {
    super(message);
    this.name = 'IdentityError';
    this.code = code;
  }
}

export function invalidEmail(): IdentityError {
  return new IdentityError('invalid_email', 'identity: invalid email');
}

export function weakPassword(): IdentityError {
  return new IdentityError('weak_password', 'identity: password too short');
}

export function invalidCredentials(): IdentityError {
  return new IdentityError('invalid_credentials', 'identity: wrong email or password');
}

export function emailTaken(): IdentityError {
  return new IdentityError('email_taken', 'identity: email already registered');
}

// RFC 5322 atext, minus quoting/escapes/comments, for the addresses this app
// stores (display names are rejected because the address must equal the raw
// lower-cased input).
const LOCAL_ATOM = /^[A-Za-z0-9!#$%&'*+\-/=?^_`{|}~\p{L}\p{N}\p{M}]+$/u;
const DOMAIN_LABEL = /^[A-Za-z0-9!#$%&'*+\-/=?^_{|}~\p{L}\p{N}\p{M}]+$/u;
const DOMAIN_LITERAL = /^\[[0-9A-Fa-f:.]+\]$/;
const CONTROL = /[\u0000-\u001f\u007f]/;

function isValidLocal(local: string): boolean {
  if (local === '' || local.length > 64) return false;
  return local.split('.').every((atom) => atom !== '' && LOCAL_ATOM.test(atom));
}

function isValidDomain(domain: string): boolean {
  if (domain === '' || domain.length > 255) return false;
  if (DOMAIN_LITERAL.test(domain)) return true;
  return domain.split('.').every((label) => label !== '' && DOMAIN_LABEL.test(label));
}

/**
 * Lower-cases, trims and validates an address. Empty input, surrounding
 * display names, spaces and malformed domains fail.
 */
export function normalizeEmail(raw: string): string {
  const email = raw.trim().toLowerCase();
  if (email === '' || CONTROL.test(email)) throw invalidEmail();
  const at = email.indexOf('@');
  if (at <= 0 || at !== email.lastIndexOf('@') || at === email.length - 1) {
    throw invalidEmail();
  }
  const local = email.slice(0, at);
  const domain = email.slice(at + 1);
  if (!isValidLocal(local) || !isValidDomain(domain)) throw invalidEmail();
  return email;
}

/**
 * The 12-character minimum is counted in UTF-8 bytes (a multi-byte password
 * of 12+ bytes passes).
 */
export function validatePassword(password: string): void {
  if (Buffer.byteLength(password, 'utf8') < MIN_PASSWORD_LENGTH) throw weakPassword();
}
