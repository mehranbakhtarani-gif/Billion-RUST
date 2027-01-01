# Presentation Boundary and UI Contract

## Purpose

The accounting application must allow its visual interface and interaction design to be replaced or redesigned without changing accounting rules, application use-cases, persistence, or integrations.

## Layering rules

- **Domain** owns accounting concepts, invariants, validation and calculations. It must not depend on UI frameworks, browser APIs, styling systems, or presentation-specific labels.
- **Application** exposes use-cases through stable commands, queries and DTOs. It orchestrates domain behavior but does not render screens or depend on a particular UI toolkit.
- **Infrastructure** implements persistence, external services, file handling and transport adapters behind application-owned ports.
- **Presentation** renders pages and components, captures user input, invokes application use-cases and displays results. It must not reimplement accounting calculations or access persistence directly.

A UI redesign may change Presentation components and styling, but must preserve application contracts. If a workflow requirement genuinely changes, update the application contract deliberately and test it; do not smuggle business-rule changes into a visual redesign.

## Canonical UI specification

Create and maintain a versioned, tool-neutral specification under `ui-spec/`. It is the authoritative handoff contract for human designers and UI-generation tools (including Google Stitch). It should describe:

1. Application shell: navigation, page layout, global header, breadcrumbs, responsive behavior and RTL rules.
2. Page catalog: each page's purpose, route, sections, permissions and empty/loading/error states.
3. Component catalog: buttons, text fields, numeric and monetary inputs, date pickers, selectors, tables, dialogs, tabs, cards, filters and feedback components.
4. Field contracts: label, data type, formatting, required/optional status, validation, helper text, read-only rules and keyboard behavior.
5. Action contracts: action identifier, intent, enabled/disabled conditions, confirmation requirements and resulting application command.
6. Design tokens: typography, spacing, color roles, borders, radii, elevation, icon rules and motion preferences.
7. Accessibility: semantic roles, labels, focus order, keyboard operation, contrast and reduced-motion behavior.
8. Accounting-specific presentation rules: Persian labels, Jalali date display, digit conventions, currency display, debit/credit direction and negative-value treatment.

The specification must distinguish display formatting from stored values. For example, localized Persian digits and Jalali date strings are presentation concerns; canonical values and accounting calculations remain in domain/application contracts.

## UI-generation handoff

A generated or redesigned UI is an implementation of the specification, not a source of business logic. It must:
- use the declared page, component, field and action identifiers;
- call documented application commands/queries rather than mutating domain state directly;
- preserve validation and permission rules supplied by application contracts;
- avoid inventing accounting behavior or fields not present in the contract;
- pass component, accessibility and application-contract tests before replacement.

## Change-isolation checks

- Domain and application test suites must run unchanged for a purely visual redesign.
- Presentation tests verify component behavior and mapping to application contracts.
- Contract tests verify that UI actions send valid commands and render query results correctly.
- Visual regression tests cover important accounting workflows and RTL layouts.

The specification is versioned independently from visual implementation. A UI toolkit or design tool may be replaced without changing the domain kernel.
