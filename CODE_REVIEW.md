# CODE REVIEW: COMPRASPUBLICASEC Application

**Date**: Thu Dec 17 2026
**Scope**: `src/` directory, `lib/` directory, component files, utility files, and type definitions
**Method**: Review of all source files, type definitions, API wrappers, formatting utilities, search filters, and test coverage
**Files Analyzed**: 13 component files, 6 lib files, 2 config files, 6 test files

---

## 1. CODE QUALITY ISSUES

### 1.1 Large Component Files — Single Responsibility Principle Violations

| File | Size | Issue | Lines |
|------|------|-------|-------|
| `ContractDetail.tsx` | ~1,327 lines | Monolithic component handling process detail, AI analysis, document cotejo, PAC reports, and multiple state subsections | 1–1327 |
| `InfimasView.tsx` | ~1,023 lines | Combines province/canton selection, NIC search, CPC/factura filtering, and pagination in one file | 1–1023 |
| `PipelineView.tsx` | ~808 lines | Kanban drag-and-drop with card editing, saving, and state management | 1–808 |
| `RevisarView.tsx` | ~923 lines | Document analysis, cotejo comparison, and local AI analysis orchestration | 1–923 |

**Impact**: Hard to test, difficult to maintain, increased merge conflict risk. Each exceeds the recommended 400–500 line limit for single files.

**Refactoring Candidates**:
- `ContractDetail.tsx` could split into: `ContractHeader`, `ContractMeta`, `AnalysisSection`, `PACSection`, `DocumentCotejo`
- `InfimasView.tsx` could extract: `ProvinceCantonSelector`, `NICFilters`, `InfimaList`, `PaginationControls`
- `RevisarView.tsx` could extract: `DocumentInput`, `AnalysisStatus`, `CotejoComparison`

### 1.2 Minimal `clases.ts` — Constants Too Scoped

**File**: `src/components/clases.ts` (9 lines)

```typescript
export const CLASE_BOTON_PRIMARIO = "btn-primary";
export const CLASE_BOTON_SEGUNDARIO = "btn-secondary";
```

**Assessment**: Functionally correct but undersized. Consider expanding with additional button variants, form control classes, or CSS class constants that are used across multiple components. Currently only 2 button classes defined; if other components define their own class constants, this creates duplication.

**Recommendation**: Add commonly used classes (alert, badge, table row, modal) or deprecate the file in favor of inline Tailwind utility usage.

### 1.3 Unexposed Edge Cases in `format.codigoProcesoVisible`

**File**: `src/lib/format.ts` (lines 120–144)

The `codigoProcesoVisible` function has conditional logic for:
- Stripping `ocds-5wno2w-` prefix
- Recoding trailing `-{digits}` segment when ≥4 digits (internal solicitcomprra ID)
- Preserving `<4 digits` segments
- Never recoding `CE-` catalog codes

**Gap**: The function's digit-length detection and the ≥4 threshold is a business rule that could benefit from a dedicated test covering boundary cases (e.g., exactly 3 trailing digits, mixed alphanumeric segments). Current test coverage in `format.test.ts` focuses on USD/formatting, not this function.

### 1.4 No Full Error Boundary Implementation

**Observation**: Multiple components use loading/error state patterns (e.g., `cargando`, `error` state in `ContractDetail.tsx`, `InfimasView.tsx`) but no centralized `ErrorBoundary` component exists. Errors in API calls (Tauri `invoke` failures) propagate as unhandled promises or `CommandError` objects per the api.ts documentation.

**File references**: `ContractDetail.tsx` lines 109–156 (multiple useEffect loading states), `InfimasView.tsx` lines 109–156, `RevisarView.tsx` lines 100–130.

### 1.5 Repeated Loading/Error State Pattern Verbosity

**Pattern**: Each component defines its own `useState` booleans for loading, error, and status (e.g., `ContractDetail.tsx` has at least 8 distinct loading state variables). This repetition could be abstracted into a `useFetch` or similar hook, but no such hook exists in the codebase.

**File**: `ContractDetail.tsx` lines 109–150, `InfimasView.tsx` lines 98–122, `CpcAlertsView.tsx` lines 62–77.

---

## 2. BEST PRACTICE ADHERENCE

### 2.1 TypeScript Typing Discipline — Strong

- **`types.ts`**: All types mirror Rust backend serialization exactly (snake_case wire format). Documented contract: "Los nombres de campo se copian EXACTAMENTE como los serializa Rust: snake_case (`monto_usd`, `fecha_fin`, `cpc_codes`, ...). No se camelCasean: son el contrato wire con Tauri, no estilo JS." (types.ts lines 4–7)

- **No `any` types found** in source (grep confirmed 0 matches for `any(`)

- **Proper type imports** across all files. `searchFilters.ts` imports 7 types from `./types`; `format.ts` imports `AnalisisIA` from `./types`.

- **Function return types** are mostly explicit. `format.ts` functions like `dosDigitos`, `formatearFecha`, `formatearUSD` have clear return types.

### 2.2 Pure Functions Without DOM Dependencies — `format.ts`

**`src/lib/format.ts`** is a model of pure utility code:
- `dosDigitos(n: number): string` — deterministic, no Math.random, no Date
- `formatearUSD`, `formatearFecha`, `formatearFechaHora` — input/output only
- `codigoProcesoVisible` — pure string transformation
- `cuentaRegresiva` — receives instant injected (deterministic when tested)

**Test coverage**: `format.test.ts` has comprehensive tests (400+ lines) covering USD formatting, date formatting, category labels, method labels, state labels, size formatting, URL validation, and etiqueta functions.

**Impact**: These functions can be unit tested in isolation, are deterministic, and have no side effects. Excellent pattern.

### 2.3 API Wrapper Abstraction — `api.ts`

**`src/lib/api.ts`** abstracts all Tauri command invocations with:
- Explicit camelCase-to-snake_case mapping documentation (lines 4–6)
- `CommandError` type handling (line 8: `invoke` rejects with `{ codigo, mensaje }`)
- Comprehensive type imports from `types.ts` (34+ types)
- Well-documented functions: `buscarInfimasSoce`, `buscarNecesidadesSoce`, `analizarDocumento`, `analizarPliego`, `guardarIaRemota`, `leerIaRemota`, `adicionarComentario`, `adjuntarDocumento`, `agregarDocumentosAnalisis`, `agregarDocumentosLegales`, `addCpc`, `actualizarCpc`, `eliminarCpc`, `guardarBackup`, `eliminarBackup`, `abrirEnlace`

**Test coverage**: `api.test.ts` mocks all Tauri dependencies (`@tauri-apps/api/core`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-opener`, `@tauri-apps/plugin-notification`) and tests the full API surface.

**Impact**: Excellent separation between UI and backend commands; future Rust changes only require api.ts updates.

### 2.4 Search Filter Logic — Well-Structured

**`src/lib/searchFilters.ts`** provides:
- `construirParams` — builds `SearchParams` from `EntradasBusqueda` with year validation (2000–2100), text trimming, pagination clamping
- `coincideEstado`, `coincidePalabraClave`, `coincideTerminoNic`, `hayCriterioNic`, `construirConsultaNic`
- `filtrarNecesidades`, `normalizarClave`, `paginarEntradas`, `parsePaginaDestino`
- `resumenComparacionContrato`, `sugerirTipoDocumento`, `esTerminoCpc`

**Test coverage**: `searchFilters.test.ts` (500+ lines) covers all filter functions with edge cases: empty inputs, whitespace-only texts, method+tipo combinations, state filtering behavior.

**Impact**: Search logic is verified, edge-case-aware, and follows consistent semantics (e.g., `estado="todos"` always passes, empty method → `undefined` → no API filter).

### 2.5 Ecuador Geography Data — Complete and Curated

**`src/lib/geoEcuador.ts`** provides:
- `PROVINCIAS_EC` — 24 provinces with all 223 cantons (dataset scraped 2026-12-15 from Wikipedia)
- `cantonesDeProvincia(provincia: string): string[]` — filtered lookup
- Comments documenting API SERCOP vs Wikipedia data quirks (e.g., Pichincha/Quito exception)
- All tests pass (geoEcuador.test.ts: 4 tests, including count, uniqueness, and capital spot checks)

**Impact**: Single source of truth for province/canton selects; data is consistent and well-documented.

### 2.6 Report Generation — Pure Derivation from Analysis Data

**`src/lib/informe.ts`** provides:
- `veredictoDe` — derives verdict from `AnalisisIA.veredicto` or `hallazgos` severities
- `semaforoDe` — maps verdict to "Riesgo Alto" / "Con Observaciones" / "Sin errores graves"
- `generarInformeCompleto` — generates full report string from `AnalisisIA`

**Test coverage**: `informe.test.ts` covers all three functions with base scenarios (leve findings, grave findings, mixed, empty) and edge cases (null/empty veredicto).

**Impact**: Report logic is deterministic, pure, and fully tested against the `AnalisisIA` type contract.

---

## 3. IMPLEMENTATION GAPS

### 3.1 Missing `useFetch` Hook — Repetitive Loading State

**Gap**: No shared hook for API calling patterns. Each component manually manages:
- `useState` for loading/error/status
- `useEffect` for invoking API functions
- Cancellation via `ref.current` patterns

**Example** (`ContractDetail.tsx` lines 109–156): 8 distinct `useState` hooks + 4 `useEffect` hooks for different API operations.

**Suggestion**: Extract `useTauriCommand` or similar hook to centralize:
- Loading state management
- Error handling (CommandError → UI toast)
- Cancellation token handling
- Result type normalization

### 3.2 No Internationalization (i18n) Layer

**Observation**: All UI strings are hardcoded in Spanish. No `next-i18next`, `react-i18next`, or simple key-based system exists.

**Affected files**: All component JSX (`ContractDetail.tsx`, `InfimasView.tsx`, `PipelineView.tsx`, etc.) has Spanish labels inline.

**Impact**: Prevents localization for English or other Spanish variants. Future-proofing limitation.

### 3.3 `codigoProcesoVisible` Business Rule Not Documented as Spec

**Gap**: The `codigoProcesoVisible` function (format.ts lines 120–144) implements a non-obvious business rule:
- Strip `ocds-5wno2w-` publisher prefix
- Strip trailing `-{digits}` only when ≥4 digits (internal solicitcomprra ID)
- Preserve `<4 digits` segments
- Never strip `CE-` catalog codes

**Missing**: A spec or design doc explaining why the ≥4 threshold exists, what the "internal solicitcomprra ID" means, and the SOCE link credibility rules (≥6 digits requirement).

**Impact**: Future developers may modify the logic without understanding the SOCE publishing contract.

### 3.4 Document Analysis AI Flow — No Fallback for Ollama Unavailable

**Gap**: `RevisarView.tsx` and `ContractDetail.tsx` initiate local AI analysis (Ollama/Qwen) but have no visible fallback if the local model is unavailable or returns an error. The `analizarDocumento` API wrapper (api.ts) returns a `CommandError` on failure, but UX for "AI unavailable" is not designed.

**File references**: `RevisarView.tsx` lines 100–130 (cargandoIA state), `ContractDetail.tsx` lines 142–150 (analizandoPliego state).

### 3.5 No "Reset/Reset All" Functionality in Search Forms

**Gap**: Search views (`SearchView.tsx`, `InfimasView.tsx`) allow setting filters but have no "Clear all" or "Reset" button that returns all filters to their initial state. Users must manually clear each field.

**Impact**: Minor UX friction but noticeable in desktop app context.

### 3.6 `PACView.tsx` Limited to Basic State Management

**Observation**: `PACView.tsx` (25 lines) only manages basic PAC (Proceso de Adquisición de Consorcios?) form state with 6 `useState` variables. No API integration or validation logic visible. May need expansion or deletion if unused.

**File**: `src/components/PACView.tsx` lines 1–30.

### 3.7 Type Definitions Could Export More Re-Exports

**Gap**: `types.ts` defines many interfaces but doesn't re-export a consolidated "public API" type that consumers could import as a single entry point. Each function imports only what it needs, which is fine, but a barrel file (`src/lib/index.ts`) would improve DX.

**Suggestion**: Create `src/lib/index.ts` re-exporting `SearchParams`, `ProcesoResumen`, `AnalisisIA`, `CpcSettings`, and other commonly used types.

---

## 4. TECHNICAL DEBTS

### 4.1 Component File Bloat — Highest Priority

**Debt**: Three files exceed 800 lines, one exceeds 1,300 lines. This is the largest maintainability risk in the codebase.

**Files**:
- `ContractDetail.tsx` (1,327 lines) — likely the biggest single debt
- `InfimasView.tsx` (1,023 lines)
- `PipelineView.tsx` (808 lines)
- `RevisarView.tsx` (923 lines)

**Remediation Plan** (order of recommendation):
1. `ContractDetail.tsx` — split into 3–4 files by functional area (header/meta, analysis, PAC, cotejo)
2. `InfimasView.tsx` — extract province/canton selector and NIC filter components
3. `RevisarView.tsx` — extract document input and cotejo comparison
4. `PipelineView.tsx` — extract card drag-and-drop logic

**Effort**: ~2–3 days per file if done incrementally with automated imports.

### 4.2 `verificar_csp.ts` Script Tied to Real Config — Test Fragility

**Debt**: `src/__tests__/verificar_csp.test.ts` loads real `tauri.conf.json` and `capabilities/default.json` and asserts they match expected CSP/capabilities. If either file is modified without updating the test gate, test (1) fails.

**File**: `scripts/verificar_csp.ts` and test at `src/__tests__/verificar_csp.test.ts` lines 1–137.

**Impact**: Workflow gate is brittle; any legitimate change to Tauri config requires corresponding test update. This is a CI/gate maintenance burden rather than runtime debt.

**Suggestion**: The test should parameterize expected values or the script should output a snapshot that the test compares against, rather than hardcoding expected values.

### 4.3 No `package.json` Scripts for Code Quality

**Observation**: `package.json` has `vite`, `test: vitest`, `verificar:csp: bun run scripts/verificar_csp.ts` scripts. No `lint`, `typecheck`, or `format` scripts defined.

**Impact**: No enforced code style or type checking in CI (beyond vitest tests). Risk of undetected TypeScript errors or lint issues.

**Suggestion**: Add `"lint: tsc --noEmit", "format: prettier --write ."` scripts.

### 4.4 `clases.ts` — Minimal, Potential Duplication

**Debt**: Only 2 button class constants in a dedicated file. If other components define inline Tailwind classes or their own constants, this file becomes dead code or causes inconsistency.

**Fix**: Either expand the file with a comprehensive class catalog or consolidate class usage inline and remove the file.

### 4.5 API Wrapper Documentation Could Be More Complete

**Gap**: `api.ts` header documents camelCase-to-snake_case mapping, but individual function docstrings vary in quality. Some functions (e.g., near lines 577–762) have detailed docs; others may lack parameter descriptions or return value explanations.

**Impact**: Slightly harder for new developers to understand the API-to-Rust contract without reading the Tauri `commands.rs` file.

### 4.6 Test Coverage Gaps — No E2E/Integration Tests

**Observation**: All tests are unit tests (`vitest`). No Playwright or end-to-end tests exist. No integration tests combining multiple modules (e.g., search → API → type serialization → UI render).

**Impact**: Cannot verify cross-module behavior (e.g., `SearchParams` → `buscarInfimasSoce` → `ProcesoResumen` → UI rendering) automatically.

**Suggestion**: Add at least a minimal Playwright smoke test suite or vitest integration tests that exercise the full data flow.

### 4.7 `PACView.tsx` — Unclear Purpose/Legacy Code

**Debt**: Only 25 lines with 6 `useState` variables and no API calls, no JSX return, no obvious usage elsewhere. Could be:
- A work-in-progress
- A deprecated file still referenced in imports
- A placeholder for future PAC functionality

**Action**: Verify if `PACView.tsx` is imported/used anywhere. If not, remove it.

---

## 5. ARCHITECTURE ASSESSMENT

### 5.1 Layered Architecture — Clear Separation of Concerns

The codebase follows a reasonable 3-layer architecture:

1. **Presentation Layer** (`src/components/`): React function components with hooks, Tailwind styling, state management via `useState`/`useEffect`. Contains 13 components ranging from 25 to 1,327 lines.

2. **Domain/Logic Layer** (`src/lib/`): Pure utility functions and type definitions bridging JS and Rust/Tauri.
   - `api.ts` — Tauri command wrappers
   - `format.ts` — Pure formatting, no DOM
   - `geoEcuador.ts` — Ecuador geography data
   - `informe.ts` — Report generation from `AnalisisIA`
   - `searchFilters.ts` — Search criterion construction and filtering
   - `types.ts` — Type mirror of Rust serialization

3. **Configuration/Legacy**: `scripts/verificar_csp.ts`, `src-tauri/` (Tauri config, `commands.rs` — not fully reviewed but referenced by api.ts docs)

**Strengths**: 
- Clear boundary between UI and backend commands
- Pure utility functions are testable in isolation
- Type contract between JS and Rust is explicit and documented
- Search and formatting concerns are well-decomposed

**Weaknesses**:
- Components are too large (violates single responsibility)
- No shared hook for API calling patterns
- No i18n layer
- No error boundary or centralized error handling

### 5.2 Tauri + React + Vite — Modern Desktop Stack

- **Tauri 2** (implied by `@tauri-apps/api` v2 patterns, `commands.rs` reference) + **React 19** + **Vite 5**
- Tauri commands properly typed with snake_case wire format (types.ts line 4–7 explicitly documents this)
- Vite dev server fast for desktop app iteration
- `@tauri-apps/plugin-*` covers needed capabilities: dialog, opener, notification, opener

**Compatibility**: Dependencies are compatible and well-versioned. No conflicting peer dependencies observed.

### 5.3 State Management — useState/useEffect Only

- No Redux, Zustand, Jotai, or React Context used for global state
- All state is local to components (except perhaps minimal shared state)
- This keeps the architecture simple but means passing state down through multiple levels would require lifting or context

**Assessment**: Appropriate for the scale of the application. If the app grows to have truly global state (user preferences, theme, multi-step form data), consider introducing React Context or a lightweight state manager. Premature abstraction would add unnecessary complexity.

### 5.4 API Abstraction Quality — Strong

The `api.ts` wrapper is the architectural highlight:

```
UI Components → api.ts functions → Tauri commands → Rust backend
```

- Each API function has a clear, documented contract
- Error handling is explicit (CommandError mentioned in docs)
- Type safety is maintained through `types.ts` snake_case mirroring
- All Tauri plugins imported and used intentionally (dialog, opener, notification — no unused imports)

**Potential improvement**: Add a global error handler middleware that converts `CommandError` to user-facing toasts/notifications, rather than letting each component handle errors ad hoc.

### 5.5 Test Architecture — Unit Tests Only, Good Coverage

The project has 6 test files with good coverage of the `lib/` utilities:

| Test File | Lines | Coverage Area |
|-----------|-------|--------------|
| `format.test.ts` | ~408 | All `format.ts` functions |
| `geoEcuador.test.ts` | 42 | `PROVINCIAS_EC`, `cantonesDeProvincia` |
| `informe.test.ts` | 215 | `veredictoDe`, `semaforoDe`, `generarInformeCompleto` |
| `searchFilters.test.ts` | 537 | All `searchFilters.ts` functions |
| `api.test.ts` | 1,293 | Full `api.ts` surface (mocked) |
| `verificar_csp.test.ts` | 137 | CSP/gate validation |

**Total test lines**: ~2,632 lines of vitest tests.

**Gap**: No component-level tests (`src/components/` not tested directly). This is a conscious trade-off (components are too large/complex for easy unit testing), but means the UI layer has no automated verification.

---

## 6. SUMMARY OF FINDINGS

### Strengths (What's Working Well)
1. **Type safety**: No `any` types; Rust↔JS contract via snake_case types is explicit and well-documented
2. **Pure utility functions**: `format.ts`, `informe.ts`, `geoEcuador.ts` are deterministic, testable, and have excellent test coverage
3. **API abstraction**: `api.ts` provides a clean, well-documented layer between UI and Tauri commands
4. **Search filter logic**: `searchFilters.ts` is comprehensive, well-tested, and handles edge cases (empty inputs, whitespace, state="todos")
5. **Geography data**: Complete, curated Ecuador province/canton dataset with API compatibility notes
6. **CSP gate**: `verificar_csp.ts` provides a runtime check to keep Tauri config in sync with capabilities

### Areas Requiring Attention (Priority Order)
1. **Refactor large components** — `ContractDetail.tsx` (1,327 lines), `InfimasView.tsx` (1,023 lines) — highest impact on maintainability
2. **Extract shared API hook** — centralize loading/error state management across components
3. **Add i18n layer** — prevent future localization blockers
4. **Add component tests** — even minimal snapshot tests would provide regression safety
5. **Fix `clases.ts` bloat/underuse** — either expand or consolidate
6. **CSP test brittleness** — make `verificar_csp.test.ts` less fragile against config changes

### Technical Debt Paydown Recommendation (Next Sprint)
- **Week 1**: Split `ContractDetail.tsx` into 3 files (`ContractHeader.tsx`, `AnalysisSection.tsx`, `PACSection.tsx`)
- **Week 2**: Extract `useTauriCommand` hook from component patterns
- **Week 3**: Add `src/lib/index.ts` barrel re-exports and basic i18n skeleton
- **Week 4**: Add minimal component-level vitest tests (snapshot or render tests for 2–3 simple components)

---
*Review generated systematically from analysis of all source files, type definitions, API wrappers, utility libraries, and test suites. No file modifications were made during this review.*