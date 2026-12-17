import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'vitest';
import { hdrBatch, initSync, spearman, spearmanMatrix } from '../kernel/sipkit_wasm.js';

initSync({ module: readFileSync(new URL('../kernel/sipkit_wasm_bg.wasm', import.meta.url)) });

const uniforms = (varId, count = 200) => hdrBatch(1, count, 1, varId, 0, 0);

// The kernel throws an `Error` whose message is its own.
const throwsError = (fn, pattern) =>
  assert.throws(fn, (e) => {
    assert.ok(e instanceof Error, `threw ${typeof e}, not an Error`);
    assert.match(e.message, pattern);
    return true;
  });

test('spearman is 1 for an increasing transform and -1 for a decreasing one', () => {
  const xs = uniforms(1);
  assert.equal(spearman(xs, xs.map((x) => Math.exp(3 * x))), 1);
  assert.equal(spearman(xs, xs.map((x) => -(x ** 3))), -1);
});

test('spearman gives tied trials the average of their ranks', () => {
  // Ranks: a -> [1, 2.5, 2.5, 4], b -> [1, 3, 2, 4]; both have mean 2.5.
  // Covariance sum 4.5, variance sums 4.5 and 5: 4.5 / sqrt(22.5) = sqrt(0.9).
  // Ordinal ranks (no averaging) would give 0.8.
  const r = spearman(Float64Array.of(1, 2, 2, 3), Float64Array.of(1, 3, 2, 4));
  assert.ok(Math.abs(r - Math.sqrt(0.9)) < 1e-12, `got ${r}`);
});

test('spearman throws where the correlation is undefined', () => {
  const xs = Float64Array.of(1, 2, 3);
  throwsError(() => spearman(xs, Float64Array.of(5, 5, 5)), /constant input/);
  throwsError(() => spearman(Float64Array.of(5, 5, 5), xs), /constant input/);
  throwsError(
    () => spearman(xs, Float64Array.of(1, 2)),
    /^rank correlation needs equal-length SIPs: expected 3, got 2$/,
  );
  throwsError(() => spearman(new Float64Array(0), new Float64Array(0)), /at least one trial/);
  throwsError(() => spearman(xs, Float64Array.of(1, Number.NaN, 3)), /trial 1 must be finite/);
  throwsError(() => spearman(Float64Array.of(1, 2, Infinity), xs), /trial 2 must be finite/);
});

test('spearmanMatrix is symmetric with a unit diagonal and equals pairwise spearman', () => {
  const count = 200;
  const a = uniforms(1, count);
  const b = uniforms(2, count);
  // Dependent on both, so the off-diagonals are not all near zero.
  const c = a.map((x, i) => x + 0.5 * b[i]);
  const columns = [a, b, c, a.map((x) => -x)];
  const dim = columns.length;
  const flat = new Float64Array(dim * count);
  columns.forEach((column, d) => flat.set(column, d * count));

  const matrix = spearmanMatrix(dim, flat);
  assert.ok(matrix instanceof Float64Array);
  assert.equal(matrix.length, dim * dim);
  for (let i = 0; i < dim; i++) {
    assert.equal(matrix[i * dim + i], 1);
    for (let j = 0; j < dim; j++) {
      assert.equal(matrix[i * dim + j], matrix[j * dim + i], `symmetry at (${i}, ${j})`);
      assert.equal(matrix[i * dim + j], spearman(columns[i], columns[j]), `pair (${i}, ${j})`);
    }
  }
  assert.equal(matrix[0 * dim + 3], -1);
  assert.ok(matrix[0 * dim + 2] > 0.5, `a vs a + b/2: ${matrix[2]}`);
});

test('spearmanMatrix rejects malformed input', () => {
  const flat = Float64Array.of(1, 2, 3, 3, 1, 2);
  assert.equal(spearmanMatrix(2, flat).length, 4);
  throwsError(() => spearmanMatrix(4, flat), /positive multiple of 4/);
  throwsError(() => spearmanMatrix(2, new Float64Array(0)), /positive multiple of 2/);
  throwsError(() => spearmanMatrix(0, flat), /dimension/);
  throwsError(() => spearmanMatrix(1.5, flat), /dim/);
  // A constant column is an error even alone: its diagonal is undefined, not 1.
  throwsError(() => spearmanMatrix(1, Float64Array.of(7, 7, 7)), /constant input/);
  throwsError(() => spearmanMatrix(2, Float64Array.of(1, 2, 3, 4, 4, 4)), /constant input/);
  throwsError(() => spearmanMatrix(2, Float64Array.of(1, 2, 3, 1, Number.NaN, 2)), /must be finite/);
});
