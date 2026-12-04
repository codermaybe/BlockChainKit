# Testing

## Ownership and commands

Use the Node/npm versions in `package.json` and install with `npm ci`.

| Owner | Scope | Command |
| --- | --- | --- |
| Vitest `node` | `src/**/*.{test,spec}.{js,ts}`: pure logic, configuration, mocked Native IPC | `npm test -- --project node` |
| Vitest `ui` | `src/**/*.{test,spec}.{jsx,tsx}`: React components and hooks in JSDOM | `npm test -- --project ui` |
| Node's test runner | The three explicit `scripts/release-*.test.mjs` CLI suites | `npm run test:release` |
| Cargo | Rust engine behavior | `cargo test --locked --manifest-path crates/engine/Cargo.toml <test-filter>` |

`npm test` runs both source projects; `npm run test:coverage` measures the same ownership with V8 coverage. Both retain file filters and `--project`/`--maxWorkers` overrides. The default worker cap is two; per-file isolation remains enabled. `npx vitest list --filesOnly` lists source ownership without running tests. Neither release suites nor any `target/` output belongs to Vitest; its standard exclusions remain intact.

`verify:prepare` runs release metadata checks → all three release suites once → lint. `verify:ci` installs dependencies → runs that preparation → source Vitest → frontend build. The frontend job in `.github/workflows/verify.yml` uses the same preparation → source tests → build order. Do not separately add release suites to the source test step. Cargo engine tests and the desktop `cargo check` are separate CI jobs.

## Configuration and loading order

`vite.config.mjs` is the single ESM configuration for Vite dev/build and Vitest, using `defineConfig` from `vitest/config`. Do not add a competing `vitest.config.*` or change the package's CommonJS mode: existing ESLint/PostCSS tooling keeps its own format. Vite supports both its default bundled loader and `--configLoader native` with this `.mjs` file.

Vitest loads the root configuration and React transform, then each inline project's inherited configuration, then that project's environment and setup files, then its test modules/hooks. Vitest 5 inline projects inherit by default. Only `ui` loads `src/test/setup.js` (jest-dom matchers and a minimal ResizeObserver substitute); `node` does not install DOM globals or UI setup. Existing `@vitest-environment node` headers remain valid overrides. Keep non-JSX tests independent of the DOM; name React/DOM tests `.test.jsx`/`.test.tsx` so they belong to `ui`.

Native credentials are runtime-only: keep `envDir: false` and `envPrefix: []`; never turn on `.env` loading to make tests pass. Keep the desktop's port 9754 and browser scan entry `index.html`; Cargo output is not frontend input.

## Writing reliable tests

Use Meszaros's **Four-Phase Test**: setup, exercise, verify, teardown (Arrange/Act/Assert plus automated teardown). Assert observable results and meaningful boundary requests, not private implementation details. Use deterministic synthetic inputs and small local fixtures. Unit tests must not execute production tools, broadcast transactions, contact live chains or other networks, or load real credentials/secrets. Mock the Native/RPC boundary; a mocked `invoke` assertion proves the JavaScript request contract, not execution in Rust.

- Give each test fresh mock state and explicitly configure the responses it needs. `vi.clearAllMocks()` clears calls, not implementations; use reset APIs when implementations must be discarded. Restore spies, stubbed globals/environment variables, timers, subscriptions and storage in teardown even if assertions fail. Avoid shared mutable fixtures and cross-file mock state.
- React Testing Library automatically cleans up rendered trees because Vitest globals expose `afterEach`. Explicitly unmount when unmount behavior is the subject; stop non-React subscriptions yourself. Unmount before clearing test-owned timers and restoring real timers; do not drain an unbounded polling loop.
- Await `act(async () => ...)` when resolving a deferred mock or advancing timers that can produce React state updates. Testing Library's render/events already provide act integration; use `findBy*` or `waitFor` for asynchronous observable results. Do not use arbitrary sleeps, empty act calls, or repeated microtask flushing as a substitute for waiting for a specific condition.
- For disappearance, use `queryBy*` with `waitFor`, or start `waitForElementToBeRemoved` while the element is still present. A hidden-but-mounted tool is not an unmounted tool: check both paths where relevant.
- Keep real antd components when testing keyboard navigation, scrolling, focus, selection or accessibility behavior. Lightweight mocks should consume UI-only props rather than spread them onto DOM elements. Share helpers only when genuinely reused.
- Cover meaningful failures: rejected Native requests, invalid drafts, missing capabilities, cancellation, stale replies and listener cleanup. Assert error content and forbidden side effects (for example, no dispatch after cancellation), not merely that something throws. Never change production behavior just to satisfy a test.

### Hide, unmount and late replies

These examples follow `src/hooks/toolLifecycle.test.jsx` and `src/hooks/useAbiDescription.test.jsx`. Hiding must discard a late ABI description; reactivation must refresh the current draft. Unmounting before debounce must prevent a new Native request. Timer advancement is part of the exercise, not a sleep:

```jsx
import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useAbiDescription } from "./src/hooks/useAbiDescription.js";
import { describeEvmAbi } from "./src/native/client.js";

vi.mock("./src/native/client.js", () => ({ describeEvmAbi: vi.fn() }));
beforeEach(() => { vi.useFakeTimers(); vi.resetAllMocks(); });
afterEach(() => {
  cleanup(); // unmount while fake timers are still installed
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
});
const debounce = () => act(async () => {
  await vi.advanceTimersByTimeAsync(200);
});

it("discards a hidden tool's late reply and refreshes on return", async () => {
  let finish;
  const pending = new Promise(resolve => { finish = resolve; });
  describeEvmAbi.mockReturnValueOnce(pending);
  const { result, rerender } = renderHook(
    ({ active }) => useAbiDescription("draft", active),
    { initialProps: { active: true } },
  );
  await debounce();
  expect(describeEvmAbi).toHaveBeenCalledTimes(1);
  rerender({ active: false }); // still mounted, no longer active
  await act(async () => {
    finish({ functions: [{ signature: "late()" }], events: [] });
    await pending;
  });
  expect(result.current.description.functions).toEqual([]);
  await act(async () => { await vi.advanceTimersByTimeAsync(500); });
  expect(describeEvmAbi).toHaveBeenCalledTimes(1);
  describeEvmAbi.mockResolvedValueOnce({
    functions: [{ signature: "current()" }], events: [],
  });
  rerender({ active: true });
  await debounce();
  expect(result.current.description.functions[0].signature).toBe("current()");
});

it("does not start a debounced request after unmount", async () => {
  const { unmount } = renderHook(() => useAbiDescription("draft"));
  unmount();
  await debounce();
  expect(describeEvmAbi).not.toHaveBeenCalled();
});
```

Also distinguish disposal from Native operation cancellation. `src/native/client.test.js` and `src/native/operation-history.test.js` cover listeners whose asynchronous registration completes after close: close/abort first, resolve the registration with an unsubscribe spy, then await observable cleanup and assert unsubscribe runs once with no late hydration. Releasing a UI wait must not implicitly authorize or cancel durable Native work. A late reply test must actually settle its deferred promise before finishing.

### Errors and warnings

An intentionally rejected request should have an awaited `.rejects` assertion or a visible UI error assertion. If a test deliberately exercises a framework warning/error, spy on that console method locally, assert its exact expected diagnostic/count, and restore it in `finally` or teardown. Do not install global console filters, blanket no-op spies or warning suppression. Unexpected React `act` warnings, unknown DOM prop warnings, and Vite ESM-as-CommonJS/native-loader warnings are defects to fix at their cause, not expected noise.

## Choosing checks and understanding boundaries

Start with the changed test file and directly affected callers, for example:

```sh
npm test -- --project node src/native/rpc-client.test.js
npm test -- --project ui src/hooks/useAbiDescription.test.jsx
npm run test:release
```

Run release tests for release-script changes, narrow Cargo tests for engine changes, and project smoke tests plus discovery for config changes. Reserve aggregate verification/builds for integration after concurrent edits finish; do not repeatedly run the entire suite to investigate one failure. Coverage is supporting evidence, not proof of correct assertions.

Rust owns actual engine validation, codecs, persistence, RPC execution and signing; use Cargo for those behaviors. Desktop integration checks are needed for Tauri IPC permissions/capabilities, native dialogs, window lifecycle, OS credential handling and packaging. JSDOM can check React state and DOM interactions, but cannot prove actual browser layout/scroll geometry, painting, native focus behavior, a real WebView/Native bridge, or chain execution. The ResizeObserver substitute does not test real resize delivery. Use an appropriate real browser/desktop check for those claims; unit tests remain offline and secret-free.

## Sources

- [Vite configuration and native loading](https://vite.dev/config/) and [Vitest projects/inheritance](https://vitest.dev/guide/projects).
- [React async `act`](https://react.dev/reference/react/act), [Testing Library cleanup](https://testing-library.com/docs/react-testing-library/api/#cleanup), and [appearance/disappearance](https://testing-library.com/docs/guide-disappearance/).
- Gerard Meszaros, *xUnit Test Patterns*: [Four-Phase Test](https://xunitpatterns.com/Four%20Phase%20Test.html), [Automated Teardown](https://xunitpatterns.com/Automated%20Teardown.html), and [Test Double](https://xunitpatterns.com/Test%20Double.html). [Fowler's Given/When/Then explanation](https://martinfowler.com/bliki/GivenWhenThen.html) relates these phases to Arrange/Act/Assert. These are design principles, not a requirement for a new test framework or mandatory comment format.
- [Node's test runner](https://nodejs.org/api/test.html) and [Cargo test](https://doc.rust-lang.org/cargo/commands/cargo-test.html).
