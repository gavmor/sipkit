import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'vitest';
import * as kernel from '../kernel/sipkit_wasm.js';
import { convertToVirtual, initSync as initConvert } from '../kernel/sipkit_convert.js';

const {
  choleskyDecompose,
  gaussianCopulaBatch,
  hdrMetalogBatch,
  initSync,
  metalogBatch,
  spearman,
  spearmanMatrix,
} = kernel;

initSync({ module: readFileSync(new URL('../kernel/sipkit_wasm_bg.wasm', import.meta.url)) });
initConvert({ module: readFileSync(new URL('../kernel/sipkit_convert_bg.wasm', import.meta.url)) });

// The conversion is its own binary, fetched on first use; the page-load kernel must not carry it.
test('convertToVirtual is not exported by the page-load kernel', () => {
  assert.equal('convertToVirtual' in kernel, false);
  assert.equal('WasmConversion' in kernel, false);
});

const TRIALS = 10_000;
const NAMES = ['need', 'deaths'];
const TERMS = 3;
const SEEDS = [1956, 10, 0, 0];

// The stored pair of `crates/sipkit/tests/convert.rs`: two Lower(0) Metalogs
// drawn through a Gaussian copula at rho 0.5 with one seed set.
const storedColumns = () => {
  const l = choleskyDecompose(2, Float64Array.of(1, 0.5, 0.5, 1));
  const u = gaussianCopulaBatch(2, 1, TRIALS, Uint32Array.of(1956, 1, 0, 0, 1956, 2, 0, 0), l);
  return [3.4, 10.8].map((a0, d) =>
    metalogBatch(u.subarray(d * TRIALS, (d + 1) * TRIALS), Float64Array.of(a0, 0.2, 0.05), 0, undefined, 0),
  );
};

const columnMajor = (columns) => {
  const flat = new Float64Array(columns.reduce((n, column) => n + column.length, 0));
  let offset = 0;
  for (const column of columns) {
    flat.set(column, offset);
    offset += column.length;
  }
  return flat;
};

// Lower(0) fits, as for the counts the stored pair models.
const convert = (names, columns) =>
  convertToVirtual(names, columnMajor(columns), ...SEEDS, TERMS, 0, undefined);

// The kernel's percentile: nearest rank.
const percentiles = (column) => {
  const sorted = Float64Array.from(column).sort();
  return [0.1, 0.5, 0.9].map((p) => sorted[Math.ceil(p * sorted.length) - 1]);
};

const assertClose = (got, want, tolerance, label) => {
  assert.equal(got.length, want.length, label);
  want.forEach((w, i) => {
    assert.ok(Math.abs(got[i] - w) <= tolerance * Math.abs(w), `${label}[${i}]: got ${got[i]}, want ${w}`);
  });
};

// The kernel throws an `Error` whose message is its own.
const throwsError = (fn, pattern) =>
  assert.throws(fn, (e) => {
    assert.ok(e instanceof Error, `threw ${typeof e}, not an Error`);
    assert.match(e.message, pattern);
    return true;
  });

test('convertToVirtual fits a Metalog per column and a copula from their rank correlation', () => {
  const columns = storedColumns();
  const conversion = convert(NAMES, columns);
  try {
    assert.deepEqual(conversion.names, NAMES);
    assert.equal(conversion.terms, TERMS);
    assert.ok(conversion.coefficients instanceof Float64Array);
    assert.equal(conversion.coefficients.length, NAMES.length * TERMS);
    assert.ok(conversion.seedsFlat instanceof Uint32Array);
    // One HDR stream per marginal: `varId + i`.
    assert.deepEqual([...conversion.seedsFlat], [1956, 10, 0, 0, 1956, 11, 0, 0]);

    // Percentiles, one [P10, P50, P90] row per name. The Metalog fit smooths
    // the empirical quantiles: 5% relative is the kernel acceptance tolerance.
    const stored = conversion.storedPercentiles;
    const virtual = conversion.virtualPercentiles;
    assert.deepEqual([...stored], columns.flatMap(percentiles));
    assert.equal(virtual.length, NAMES.length * 3);
    NAMES.forEach((name, i) => {
      const [p10, p50, p90] = virtual.subarray(i * 3, i * 3 + 3);
      assert.ok(p10 < p50 && p50 < p90, `${name}: virtual quantiles out of order`);
      const storedP50 = stored[i * 3 + 1];
      assert.ok(
        Math.abs(p50 - storedP50) <= 0.05 * Math.abs(storedP50),
        `${name}: stored P50 ${storedP50} vs virtual ${p50}`,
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

    // The copula's correlation is the stored Spearman calibrated to a
    // Gaussian rho, 2 sin(pi s / 6): close to the 0.5 the pair was drawn at.
    const rho = conversion.correlation[1];
    assert.deepEqual([...conversion.correlation], [1, rho, rho, 1]);
    assert.ok(Math.abs(rho - 2 * Math.sin((Math.PI * before[1]) / 6)) < 1e-12, `rho ${rho}`);
    assert.ok(Math.abs(rho - 0.5) <= 0.05, `rho ${rho}`);

    assert.match(conversion.lossiness, /^Lossy: /);
  } finally {
    conversion.free();
  }
});

test('the returned group reproduces the virtual trials through the batch endpoints', () => {
  const conversion = convert(NAMES, storedColumns());
  try {
    const n = NAMES.length;
    const { terms, coefficients } = conversion;
    const l = choleskyDecompose(n, conversion.correlation);
    const u = gaussianCopulaBatch(n, 1, TRIALS, conversion.seedsFlat, l);
    const drawn = NAMES.map((_, d) =>
      metalogBatch(
        u.subarray(d * TRIALS, (d + 1) * TRIALS),
        coefficients.subarray(d * terms, (d + 1) * terms),
        0,
        undefined,
        0,
      ),
    );
    assertClose(drawn.flatMap(percentiles), [...conversion.virtualPercentiles], 1e-12, 'percentiles');
    assertClose(spearmanMatrix(n, columnMajor(drawn)), [...conversion.spearmanAfter], 1e-12, 'Spearman');
  } finally {
    conversion.free();
  }
});

test('convertToVirtual turns a single column into a direct draw', () => {
  const [column] = storedColumns();
  const conversion = convert(['solo'], [column]);
  try {
    assert.deepEqual(conversion.names, ['solo']);
    assert.deepEqual([...conversion.correlation], [1]);
    assert.deepEqual([...conversion.seedsFlat], SEEDS);
    assert.deepEqual([...conversion.spearmanBefore], [1]);
    assert.deepEqual([...conversion.spearmanAfter], [1]);
    assert.deepEqual([...conversion.storedPercentiles], percentiles(column));
    // No copula: the trials are the Metalog over the one HDR stream.
    const drawn = hdrMetalogBatch(1, TRIALS, ...SEEDS, conversion.coefficients, 0, undefined, 0);
    assertClose(percentiles(drawn), [...conversion.virtualPercentiles], 1e-12, 'percentiles');
  } finally {
    conversion.free();
  }
});

test('convertToVirtual throws for input it cannot convert', () => {
  const columns = storedColumns();
  const flat = columnMajor(columns);
  const withBad = (value) => {
    const bad = Float64Array.from(flat);
    bad[TRIALS + 7] = value;
    return bad;
  };
  const run = (names, data, { seeds = SEEDS, terms = TERMS, lower = 0 } = {}) =>
    () => convertToVirtual(names, data, ...seeds, terms, lower, undefined);

  throwsError(run([], flat), /^names must not be empty$/);
  throwsError(run(['a', 'b', 'c'], flat), /positive multiple of 3 elements .* got 20000$/);
  throwsError(run(NAMES, new Float64Array(0)), /positive multiple of 2/);
  throwsError(run(['need', 'need'], flat), /duplicate SIP name "need"/);
  throwsError(run(['need', ''], flat), /name must be non-empty/);
  throwsError(run(NAMES, withBad(Number.NaN)), /^trial 7 must be finite, got NaN$/);
  throwsError(run(NAMES, withBad(Infinity)), /trial 7 must be finite/);
  throwsError(
    run(NAMES, columnMajor([columns[0], new Float64Array(TRIALS).fill(2)])),
    /^rank correlation is undefined for a constant input/,
  );
  // A stored trial at or below the lower bound is a fit error, never clipped.
  throwsError(run(NAMES, flat, { lower: 1e6 }), /outside the fitted bounds/);
  throwsError(run(NAMES, flat, { terms: 1 }), /term/);
  throwsError(run(NAMES, flat, { terms: 2.5 }), /^terms must be an integer/);
  throwsError(run(NAMES, flat, { seeds: [1956, -1, 0, 0] }), /^varId must be an integer/);
  // The second marginal would draw from varId + 1, past the seed range.
  throwsError(run(NAMES, flat, { seeds: [1956, 99_999_999, 0, 0] }), /exceeds MAX_SEED/);
});
