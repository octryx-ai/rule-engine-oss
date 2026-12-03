# Release trust status

This repository currently produces a reproducible, integrity-checkable runner
package. It does not yet produce an independently trusted release.

## Evidence already produced

- Cargo dependencies are locked and the CI toolchain is pinned.
- The native runner is executed during packaging and its engine, contract,
  schema, protocol and core-release identity are copied from its handshake.
- The manifest carries SHA-256 values for the runner and conformance corpus.
- The ZIP has a detached SHA-256 sidecar, fixed entry order, fixed timestamps
  and host metadata removed.
- A host can therefore pin exact bytes and fail closed on any checksum or
  handshake mismatch without a Cargo installation or source checkout.

These controls prove byte integrity relative to a checksum obtained through a
trusted channel. A checksum shipped beside the archive does not authenticate
who built or approved it.

## Not implemented and not claimed

- no release signature or certificate;
- no authenticated builder/source provenance attestation;
- no transparency-log inclusion or equivalent audit witness;
- no revocation, expiry, compromise response or key-rotation channel.

The package manifest is self-asserted. It must not be described as signed,
trusted provenance, or revocable.

## External authority required

Closing this boundary safely requires decisions and credentials that this
repository cannot invent:

1. the release signer and trust root: managed key/certificate or an approved
   keyless OIDC issuer and identity policy;
2. the authoritative source and builder identities that provenance verifiers
   accept, including tag/branch policy;
3. where consumers obtain and pin trust policy independently of the artifact;
4. the revocation source, expiry and offline behavior, plus key-compromise and
   rotation procedures;
5. whether transparency and provenance use Sigstore/SLSA, TUF, or another
   organization-approved mechanism.

Until those choices are made, adding a repository-generated key or an
untrusted signature would only decorate the checksum and create false
assurance. Trusted signing, provenance and revocation therefore remain an
external release-governance blocker; reproducibility, checksum pinning and the
runtime handshake remain usable but are not substitutes.
