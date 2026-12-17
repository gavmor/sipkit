import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'vitest';
import {
  choleskyDecompose,
  convertToVirtual,
  gaussianCopulaBatch,
  initSync,
  metalogBatch,
  spearman,
} from '../kernel/sipkit_wasm.js';

initSync({ module: readFileSync(new URL('../kernel/sipkit_wasm_bg.wasm', import.meta.url)) });

const TRIALS = 10_000;
const NAMES = ['need', 'deaths'];

// The stored pair of `crates/sipkit/tests/convert.rs`: two Lower(0) Metalogs
// drawn through a Gaussian copula at rho 0.5 with one seed set.
const storedColumns = () => {
  const l = choleskyDecompose(2, Float64Array.of(1, 0.5, 0.5, 1));
  const u = gaussianCopulaBatch(2, 1, TRIALS, Uint32Array.of(1956, 1, 0, 0, 1956, 2, 0, 0), l);
  return [3.4, 10.8].map((a0, d) =>
    metalogBatch(u.subarray(d * TRIALS, (d + 1) * TRIALS), Float64Array.of(a0, 0.2, 0.05), 0, undefined, 0),
  );
};

// A SIPmath 3.1 library of stored arrays, in the shape the kernel's
// `to_sipmath_json` emits them: `SIP_Array` nodes with inline trials, read
// by position through an `Index` rng.
const storedLibrary = (columns, { coherenceId } = {}) =>
  JSON.stringify({
    name: 'test-bundle',
    objectType: 'sipModel',
    libraryType: 'SIPmath 3.1',
    version: '1',
    dateCreated: '2026-12-16',
    provenance: 'test',
    PM_Trials: TRIALS,
    U01: { rng: [{ name: 'indexRng', function: 'Index', arguments: { counter: 'PM_Index' } }] },
    sips: columns.map((column, i) => ({
      name: NAMES[i],
      ref: { source: 'rng', name: 'indexRng' },
      function: 'SIP_Array',
      arguments: { type: 'array', value: [...column] },
      ...(coherenceId ? { metadata: { coherenceId } } : {}),
    })),
  });

const convert = (json) => convertToVirtual(json, 1956, 10, 0, 0, 3, 0, undefined, 'converted');

// The kernel throws an `Error` whose message is its own.
const throwsError = (fn, pattern) =>
  assert.throws(fn, (e) => {
    assert.ok(e instanceof Error, `threw ${typeof e}, not an Error`);
    assert.match(e.message, pattern);
    return true;
  });

test('convertToVirtual replaces stored arrays with a fitted copula group', () => {
  const columns = storedColumns();
  const conversion = convert(storedLibrary(columns, { coherenceId: 'ab'.repeat(32) }));
  try {
    assert.deepEqual(conversion.names, NAMES);
    // Every stored SIP carried its id, so the lenient import had nothing to report.
    assert.deepEqual(conversion.notes, []);

    // The new version: no stored arrays left, one Gaussian copula over both SIPs.
    const library = JSON.parse(conversion.sipmathJson);
    assert.equal(library.name, 'test-bundle');
    assert.equal(library.version, '2');
    assert.equal(library.PM_Trials, TRIALS);
    assert.deepEqual(library.sips.map((s) => s.name), NAMES);
    for (const sip of library.sips) {
      assert.equal(sip.function, 'Metalog_1_0');
      assert.equal(sip.arguments.aCoefficients.length, 3);
      assert.equal(sip.arguments.lowerBound, 0);
      assert.deepEqual([sip.ref.source, sip.ref.name], ['copula', 'converted']);
    }
    assert.equal(library.U01.copula.length, 1);
    assert.equal(library.U01.copula[0].function, 'GaussianCopula');
    assert.equal(library.sipkit, undefined);
    assert.ok(!conversion.sipmathJson.includes('SIP_Array'));

    // The bundle is the same version plus the sipkit block.
    const bundle = JSON.parse(conversion.bundleJson);
    assert.equal(bundle.sipkit.format, 'sipkit-slurp/1');
    assert.deepEqual(bundle.sipkit.groups, [{ name: 'converted', marginals: NAMES }]);
    assert.deepEqual(bundle.sips, library.sips);

    // Percentiles, one [P10, P50, P90] row per name. The Metalog fit smooths
    // the empirical quantiles: 5% relative is the kernel acceptance tolerance.
    const stored = conversion.storedPercentiles;
    const virtual = conversion.virtualPercentiles;
    assert.equal(stored.length, NAMES.length * 3);
    assert.equal(virtual.length, NAMES.length * 3);
    columns.forEach((column, i) => {
      const sorted = Float64Array.from(column).sort();
      // Nearest-rank percentiles of the stored trials themselves.
      assert.deepEqual(
        [...stored.subarray(i * 3, i * 3 + 3)],
        [0.1, 0.5, 0.9].map((p) => sorted[Math.ceil(p * TRIALS) - 1]),
      );
      const [p10, p50, p90] = virtual.subarray(i * 3, i * 3 + 3);
      assert.ok(p10 < p50 && p50 < p90, `${NAMES[i]}: virtual quantiles out of order`);
      const storedP50 = stored[i * 3 + 1];
      assert.ok(
        Math.abs(p50 - storedP50) <= 0.05 * Math.abs(storedP50),
        `${NAMES[i]}: stored P50 ${storedP50} vs virtual ${p50}`,
      );
    });

    // Rank correlation, row-major 2x2. Before is the stored arrays' own
    // Spearman; after stays within 0.05 of it (about 5 standard errors at
    // 10,000 trials), both near the 0.4826 that rho 0.5 implies.
    const before = conversion.spearmanBefore;
    const after = conversion.spearmanAfter;
    assert.equal(before.length, 4);
    assert.equal(after.length, 4);
    assert.equal(before[1], spearman(columns[0], columns[1]));
    assert.deepEqual([before[0], before[3], after[0], after[3]], [1, 1, 1, 1]);
    assert.equal(before[1], before[2]);
    assert.equal(after[1], after[2]);
    assert.ok(Math.abs(before[1] - 0.4826) <= 0.05, `Spearman before ${before[1]}`);
    for (let k = 0; k < 4; k++) {
      assert.ok(Math.abs(after[k] - before[k]) <= 0.05, `Spearman moved ${before[k]} -> ${after[k]}`);
    }

    assert.match(conversion.lossiness, /^Lossy: /);

    // The result has nothing left to convert.
    throwsError(
      () => convert(conversion.sipmathJson),
      /^conversion needs stored SIPs: the source bundle has none$/,
    );
  } finally {
    conversion.free();
  }
});

test('convertToVirtual notes the ids it mints for a plain SIPmath library', () => {
  const conversion = convert(storedLibrary(storedColumns()));
  try {
    assert.deepEqual(
      conversion.notes,
      NAMES.map((name) => `minted a fresh stored id for "${name}" (file carries none)`),
    );
    assert.deepEqual(conversion.names, NAMES);
  } finally {
    conversion.free();
  }
});

test('convertToVirtual throws the kernel error for input it cannot convert', () => {
  const columns = storedColumns();
  const json = storedLibrary(columns);
  throwsError(() => convert('{'), /invalid JSON/);
  throwsError(() => convert(JSON.stringify({ name: 'm' })), /objectType/);
  throwsError(
    () => convert(storedLibrary([columns[0], columns[1].subarray(0, 100)])),
    /stored SIPs must share one trial count: expected 10000, got 100/,
  );
  throwsError(
    () => convert(storedLibrary([columns[0], new Float64Array(TRIALS).fill(2)])),
    /constant input/,
  );
  // A stored trial at or below the lower bound is a fit error, never clipped.
  throwsError(
    () => convertToVirtual(json, 1956, 10, 0, 0, 3, 1e6, undefined, 'converted'),
    /outside the fitted bounds/,
  );
  throwsError(() => convertToVirtual(json, 1956, 10, 0, 0, 1, 0, undefined, 'converted'), /term/);
  throwsError(() => convertToVirtual(json, 1956, 10, 0, 0, 2.5, 0, undefined, 'converted'), /terms/);
  throwsError(() => convertToVirtual(json, 1956, -1, 0, 0, 3, 0, undefined, 'converted'), /varId/);
  throwsError(() => convertToVirtual(json, 1956, 10, 0, 0, 3, 0, undefined, ''), /group name/);
});
