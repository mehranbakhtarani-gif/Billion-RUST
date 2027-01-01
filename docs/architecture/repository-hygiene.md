# Repository Hygiene and Clean-Rewrite Rules

## Scope

This repository is the new Billion-RUST implementation. The legacy Hesab2 repository is read-only reference material unless the owner explicitly authorizes a change there.

## Current inventory review

The current feature branch contains only:
- the pure accounting-domain crate and its unit tests;
- Rust workspace and CI configuration;
- architecture, decision and migration documentation.

There is currently no runtime binary, database, seed loader, sample company, demo account chart, UI bundle, generated frontend, or production data file in this repository. No existing file was identified as unrelated to the accounting rewrite, so no files were deleted during this audit.

## Data policy

- Never add sample companies, parties, accounts, journals, invoices, balances or transactions to runtime startup paths.
- Never add automatic database seeding for demonstration purposes.
- Test fixtures are permitted only inside isolated test modules or dedicated test fixtures and must not be referenced by production code.
- Migrations define schema evolution; they must not insert fabricated business records.
- Any future bootstrap process may create only the minimum technical state required to initialize the application, not accounting business data.

## File-removal policy

Remove a file only after confirming that it is obsolete, duplicated, generated accidentally, unrelated to the product, or violates an agreed layer boundary. Do not remove:
- domain tests or test-only fixtures merely because they contain synthetic values;
- architecture/ADR/migration records that explain important decisions;
- CI and formatting configuration;
- source behavior that has not yet been mapped to a replacement.

For each deletion, record the path, reason, replacement (if any), and impact. Keep the source Hesab2 repository unchanged.

## Layer placement rules

- Accounting rules and invariants belong in `crates/accounting-domain`.
- Use-case orchestration, ports and stable DTOs belong in `crates/accounting-application`.
- Database, file, network and external-service adapters belong in `crates/accounting-infrastructure`.
- HTTP/IPC serialization belongs in a transport adapter.
- UI pages, components, styles and interaction state belong in Presentation and must conform to `ui-spec/`.
- Do not create placeholder modules or dependencies without an implemented use case.

## Review checklist for every incoming legacy capability

1. Is this behavior actually part of the accounting product?
2. Is it a business invariant, use case, integration, transport concern or presentation concern?
3. Is Rust appropriate for this responsibility? If not, what technology is better and why?
4. Which legacy behaviors are intentional, accidental, unsafe or unused?
5. What stable identifiers and canonical value formats are required?
6. Which files and dependencies are necessary in the new design?
7. What tests prove parity without importing demo data into runtime?
8. Can the UI be replaced without changing the domain or application contract?
