#!/usr/bin/env node
// Multi-run overhead benchmark for opt-in `wallTime` instrumentation.
//
// Each workload runs in a fresh child process per variant so one variant
// cannot warm the JIT for another:
//
//   plain          uninstrumented source
//   coverage       coverage counters only (baseline)
//   wall-time-off  coverage with `wallTime: false` (verifies zero regression)
//   rate-0.01      coverage + wallTime at default 1/100 sample rate
//   rate-1         coverage + wallTime at 100% sample rate (worst case)
//
// Usage:
//   node scripts/prepare-real-world-corpus.mjs
//   npm --prefix crates/oxc_coverage_instrument_napi run build:debug
//   node scripts/wall-time-overhead.mjs [--runtime node|bun] [--runs 9]

import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { loadVerifiedCorpus } from './prepare-real-world-corpus.mjs';

const scriptDir = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDir, '..');
const outDir = join(root, '.bench-tmp', 'wall-time');

const args = process.argv.slice(2);
const flag = (name, fallback) => {
  const index = args.indexOf(name);
  return index === -1 ? fallback : args[index + 1];
};

if (args[0] === '--child') {
  await runChild(args[1], args[2]);
} else {
  runParent();
}

function runParent() {
  const runtime = flag('--runtime', 'node');
  const runs = Number(flag('--runs', '9'));
  const require = createRequire(import.meta.url);
  const { instrument } = require(join(root, 'crates/oxc_coverage_instrument_napi/index.js'));
  mkdirSync(outDir, { recursive: true });

  const variants = [
    { name: 'plain', options: null },
    { name: 'coverage', options: {} },
    { name: 'wall-time-off', options: { wallTime: false } },
    { name: 'rate-0.01', options: { wallTime: true } },
    { name: 'rate-1', options: { wallTime: { sampleRate: 1 } } },
  ];
  const corpusByFilename = new Map(loadVerifiedCorpus().map((entry) => [entry.filename, entry.path]));
  const libraries = ['lodash.js', 'd3.js', 'three.js'];
  const coverageOutputs = new Map();
  for (const variant of variants) {
    const dir = join(outDir, variant.name);
    mkdirSync(dir, { recursive: true });
    for (const file of [...libraries, 'async-service.js']) {
      const sourcePath =
        file === 'async-service.js'
          ? join(scriptDir, 'wall-time-fixtures', file)
          : corpusByFilename.get(file);
      if (!sourcePath) {
        throw new Error(`verified corpus is missing ${file}`);
      }
      const source = readFileSync(sourcePath, 'utf8');
      const code =
        variant.options === null ? source : instrument(source, file, variant.options).code;
      if (variant.name === 'coverage') coverageOutputs.set(file, code);
      if (variant.name === 'wall-time-off' && coverageOutputs.get(file) !== code) {
        throw new Error(`wallTime: false diverged from coverage baseline on ${file}`);
      }
      writeFileSync(join(dir, file.replace(/\.js$/, '.cjs')), code);
    }
  }

  const workloads = ['lodash', 'd3', 'three', 'async-service'];
  const rows = [];
  for (const workload of workloads) {
    const cpuByVariant = Object.fromEntries(variants.map((v) => [v.name, []]));
    const wallByVariant = Object.fromEntries(variants.map((v) => [v.name, []]));
    const sampled = {};
    let baselineChecksum = null;
    // Interleave variants across each run so background load or CPU frequency
    // changes affect all variants equally instead of skewing one block.
    for (let run = 0; run < runs; run++) {
      for (const variant of variants) {
        const child = spawnSync(
          runtime,
          [fileURLToPath(import.meta.url), '--child', variant.name, workload],
          { encoding: 'utf8' },
        );
        if (child.status !== 0) {
          throw new Error(`${runtime} ${variant.name} ${workload} failed:\n${child.stderr}`);
        }
        const result = JSON.parse(child.stdout.trim().split('\n').at(-1));
        if (baselineChecksum === null) baselineChecksum = result.checksum;
        else if (Math.abs(result.checksum - baselineChecksum) > 1e-6) {
          throw new Error(
            `${workload} checksum mismatch for ${variant.name}: ${result.checksum} vs ${baselineChecksum}`,
          );
        }
        cpuByVariant[variant.name].push(result.cpuMs);
        wallByVariant[variant.name].push(result.wallMs);
        sampled[variant.name] = result.sampledCalls;
      }
    }
    const stats = {};
    for (const variant of variants) {
      const cpuTimes = cpuByVariant[variant.name].sort((a, b) => a - b);
      const wallTimes = wallByVariant[variant.name].sort((a, b) => a - b);
      const mid = Math.floor(cpuTimes.length / 2);
      stats[variant.name] = {
        cpuMedian: cpuTimes[mid],
        cpuMin: cpuTimes[0],
        cpuMax: cpuTimes[cpuTimes.length - 1],
        wallMedian: wallTimes[mid],
        wallMin: wallTimes[0],
        wallMax: wallTimes[wallTimes.length - 1],
      };
    }
    rows.push({ workload, stats, sampled });
  }

  const pct = (value, base) => `${(((value - base) / base) * 100).toFixed(1)}%`;
  const fmt = (s) => `${s.cpuMedian.toFixed(1)} (${s.cpuMin.toFixed(1)}..${s.cpuMax.toFixed(1)})`;
  const version = spawnSync(runtime, ['--version'], { encoding: 'utf8' }).stdout.trim();
  console.log(`\n${runtime} ${version}, ${runs} runs, CPU ms median (min..max)\n`);
  console.log(
    '| workload | plain | coverage | wall-time-off | rate-0.01 | rate-1 | off vs cov | rate-0.01 vs cov | rate-1 vs cov | sampled (0.01 / 1) |',
  );
  console.log('|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|');
  for (const { workload, stats, sampled } of rows) {
    const cov = stats.coverage.cpuMedian;
    console.log(
      `| ${workload} | ${fmt(stats.plain)} | ${fmt(stats.coverage)} | ${fmt(stats['wall-time-off'])} | ${fmt(stats['rate-0.01'])} | ${fmt(stats['rate-1'])} | ${pct(stats['wall-time-off'].cpuMedian, cov)} | ${pct(stats['rate-0.01'].cpuMedian, cov)} | ${pct(stats['rate-1'].cpuMedian, cov)} | ${sampled['rate-0.01']} / ${sampled['rate-1']} |`,
    );
  }
}

async function runChild(variant, workload) {
  const require = createRequire(import.meta.url);
  const dir = join(outDir, variant);
  const load = (file) => require(join(dir, file.replace(/\.js$/, '.cjs')));
  const job = await workloadFor(workload, load);
  await job(); // warm-up batch 1
  await job(); // warm-up batch 2 (let TurboFan / FTL finish tiering)
  const wallStart = performance.now();
  const cpuStart = process.cpuUsage();
  const checksum = await job();
  const cpu = process.cpuUsage(cpuStart);
  const wallMs = performance.now() - wallStart;
  const cpuMs = (cpu.user + cpu.system) / 1000;
  const store = globalThis.__fallow_wall_time__ ?? {};
  let sampledCalls = 0;
  for (const entry of Object.values(store)) {
    for (const fn of Object.values(entry.f)) sampledCalls += fn.samples;
  }
  console.log(JSON.stringify({ wallMs, cpuMs, sampledCalls, checksum }));
}

async function workloadFor(workload, load) {
  switch (workload) {
    case 'lodash': {
      const _ = load('lodash.js');
      const records = Array.from({ length: 4000 }, (_unused, i) => ({
        id: i,
        name: `user ${i} of group ${i % 37}`,
        group: `g${i % 37}`,
        score: (i * 7919) % 1000,
        tags: [`t${i % 5}`, `t${i % 11}`],
        nested: { a: { b: { c: i } } },
      }));
      const template = _.template('<li><%- name %> (<%= score %>)</li>');
      return () => {
        let checksum = 0;
        for (let round = 0; round < 6; round++) {
          const groups = _.groupBy(records, 'group');
          const sorted = _.sortBy(records, ['score', 'id']);
          const top = _.take(_.orderBy(records, ['score'], ['desc']), 50);
          const tags = _.uniq(_.flatMap(records, 'tags'));
          const merged = _.merge({}, ..._.take(records, 200).map((r) => r.nested));
          const cloned = _.cloneDeep(_.take(records, 500));
          const names = _.map(records, (r) => _.camelCase(r.name));
          const html = top.map((r) => template(r)).join('');
          const chunks = _.chunk(sorted, 64).map((c) => _.sumBy(c, 'score'));
          checksum +=
            Object.keys(groups).length +
            tags.length +
            merged.a.b.c +
            cloned.length +
            names.length +
            html.length +
            _.sum(chunks);
        }
        return checksum;
      };
    }
    case 'd3': {
      const d3 = load('d3.js');
      const values = Array.from(
        { length: 20000 },
        (_unused, i) => Math.sin(i / 50) * 100 + (i % 97),
      );
      return () => {
        let checksum = 0;
        for (let round = 0; round < 6; round++) {
          const x = d3.scaleLinear().domain(d3.extent(values)).range([0, 960]).nice();
          const y = d3.scaleLog().domain([1, 1000]).range([500, 0]);
          const bins = d3.bin().domain(x.domain()).thresholds(x.ticks(40))(values);
          const line = d3
            .line()
            .x((_d, i) => i / 20)
            .y((d) => x(d))
            .curve(d3.curveMonotoneX);
          const path = line(values.slice(0, 5000));
          const format = d3.format(',.2f');
          const labels = bins.map((b) => format(b.length) + format(y(b.length + 1)));
          const stats = [
            d3.mean(values),
            d3.median(values),
            d3.deviation(values),
            d3.quantile(values, 0.95),
          ];
          const grouped = d3.rollup(
            values,
            (v) => v.length,
            (d) => Math.round(d / 10),
          );
          checksum +=
            path.length +
            labels.join('').length +
            stats.reduce((a, b) => a + b, 0) +
            grouped.size;
        }
        return checksum;
      };
    }
    case 'three': {
      const THREE = load('three.js');
      return () => {
        let checksum = 0;
        const m = new THREE.Matrix4();
        const q = new THREE.Quaternion();
        const v = new THREE.Vector3();
        const box = new THREE.Box3();
        for (let i = 0; i < 300000; i++) {
          q.setFromAxisAngle(new THREE.Vector3(0, 1, 0), i / 1000);
          m.compose(new THREE.Vector3(i % 10, 1, 2), q, new THREE.Vector3(1, 1, 1));
          v.set(i % 7, i % 11, i % 13).applyMatrix4(m).normalize();
          box.expandByPoint(v);
          checksum += v.x + v.y + v.z;
        }
        return checksum + box.max.x;
      };
    }
    case 'async-service': {
      const service = load('async-service.js');
      return () => service.runBatch(3000);
    }
    default:
      throw new Error(`unknown workload ${workload}`);
  }
}
