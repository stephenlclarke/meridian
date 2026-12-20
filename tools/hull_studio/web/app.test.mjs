import assert from 'node:assert/strict';
import test from 'node:test';

class Element {
  constructor() {
    this.value = '';
    this.children = [];
    this.listeners = new Map();
    this.attributes = new Map();
  }

  addEventListener(name, callback) { this.listeners.set(name, callback); }
  setAttribute(name, value) { this.attributes.set(name, value); }
  replaceChildren(...children) { this.children = children; }
  append(...children) { this.children.push(...children); }
  querySelector(selector) { return this.options?.get(selector); }
  get selectedOptions() { return [this.options?.get(`[value="${this.value}"]`)]; }
  getContext() { return this.context; }
  getBoundingClientRect() { return { width: 540, height: 360 }; }
  focus() { this.focused = true; }
  fire(name, event = {}) { return this.listeners.get(name)({ target: this, ...event }); }
}

test('the Studio keeps build status, source groups, inspection and clearance results in sync', async t => {
  const elements = new Map();
  const frames = [];
  const strokes = [];
  const get = id => {
    if (!elements.has(id)) elements.set(id, new Element());
    return elements.get(id);
  };
  const node = () => new Element();
  const inspector = get('inspect-select');
  inspector.value = 'definition';
  inspector.options = new Map(['definition', 'report', 'package'].map(value => [`[value="${value}"]`, node()]));
  const drawing = { stroke() { strokes.push(this.strokeStyle); } };
  for (const method of ['setTransform', 'fillRect', 'beginPath', 'moveTo', 'lineTo', 'closePath', 'fill', 'arc', 'fillText', 'setLineDash']) {
    drawing[method] = () => {};
  }
  get('hull-canvas').context = drawing;

  const mesh = { vertices: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], triangles: [[0, 1, 2]] };
  const definition = {
    schema: 1, id: 'hull-one', name: 'Example Hull', metresPerUnit: 1, detail: mesh, native: mesh,
    clearances: ['Docking corridor', 'Service corridor'].map(name => ({ name, start: [0, 0, 0], end: [0, 0, 1], radiusMetres: 0.1 })),
  };
  const report = {
    valid: true, sourceGroups: 1, envelope: mesh, supportPoints: [],
    clearances: definition.clearances.map(({ name }) => ({ name, passed: true })),
    fit: { maxMetres: 0.1, method: 'Measured', upperBoundMetres: 0.2, samples: 8 },
    diagnostics: [{ message: 'Check clearance', severity: 'warn' }, { message: 'Source accepted', severity: 'success' }],
  };
  const packaged = { ...definition, detail: { ...mesh, groups: [0, 1, 2] }, native: { ...mesh, groups: [0, 1, 2] } };
  let build = { payload: { package: packaged, report }, status: 200 };

  t.mock.method(globalThis, 'fetch', async endpoint => {
    if (endpoint === '/api/capabilities') return Response.json({ showroom: true });
    if (endpoint === '/api/example') return Response.json(definition);
    if (endpoint === '/api/build') return Response.json(build.payload, { status: build.status });
    throw new Error(`Unexpected Studio request ${endpoint}`);
  });
  globalThis.document = { getElementById: get, createElement: node, createTextNode: text => text };
  globalThis.window = { devicePixelRatio: 1 };
  globalThis.Option = class {
    constructor(label, value) { this.label = label; this.value = value; }
  };
  globalThis.ResizeObserver = class {
    observe() { /* The test fixes the viewport dimensions. */ }
  };
  globalThis.requestAnimationFrame = callback => frames.push(callback);
  const paint = () => { while (frames.length) frames.shift()(); };
  await import('./app.js');

  assert.equal(get('document-title').textContent, 'Example Hull');
  assert.equal(get('report-status-text').textContent, 'Not built / Not validated');
  assert.equal(get('group-summary').textContent, 'Auto / unset · build to assign components');
  assert.equal(get('clearance-result-list').children[0].children[1].textContent, 'Unchecked');
  assert.deepEqual(get('diagnostics-list').children.map(li => li.children[1]), [
    'Build has not been run yet.',
    'Validation has not been run yet.',
    '2 clearance paths defined; run Build & validate to check clearance.',
  ]);
  assert.equal(get('export-button').disabled, true);

  await get('build-button').fire('click');
  paint();
  assert.equal(get('report-status-text').textContent, 'Built / Validated');
  assert.equal(get('group-summary').textContent, '3 resolved groups across both meshes · merge to adopt');
  assert.equal(get('maximum-gap').textContent, '0.100 m');
  assert.match(get('gap-note').textContent, /Verified upper bound 0.2 m/);
  assert.equal(get('clearance-checks').textContent, '2 / 2');
  assert.deepEqual(get('clearance-result-list').children.map(li => li.children[1].textContent), ['Pass', 'Pass']);
  assert.deepEqual(get('diagnostics-list').children.map(li => li.children[0].textContent), ['!', '✓']);
  assert.equal(get('export-button').disabled, false);
  assert.ok(strokes.includes('#6bda91'));

  for (const choice of ['report', 'package', 'definition']) {
    inspector.value = choice;
    inspector.fire('change');
    assert.deepEqual(JSON.parse(get('json-preview').textContent), { report, package: packaged, definition }[choice]);
  }

  const refused = {
    valid: false,
    clearances: [report.clearances[0], { name: 'Service corridor', passed: false }],
  };
  build = { payload: { error: 'Service corridor is blocked', report: refused }, status: 422 };
  strokes.length = 0;
  await get('build-button').fire('click');
  paint();
  assert.equal(get('report-status-text').textContent, 'Validation failed');
  assert.equal(get('clearance-checks').textContent, '1 / 2');
  assert.deepEqual(get('clearance-result-list').children.map(li => li.children[1].textContent), ['Pass', 'Fail']);
  assert.equal(get('diagnostics-list').children[0].children[1], 'Service corridor is blocked');
  assert.equal(get('export-button').disabled, true);
  assert.ok(strokes.includes('#ff8881'));

  build = { payload: {}, status: 200 };
  await get('build-button').fire('click');
  assert.equal(get('status-text').textContent, 'Build response incomplete');
  inspector.value = 'report';
  inspector.fire('change');
  assert.equal(inspector.value, 'definition');

  get('inspect-tab').fire('keydown', { key: 'End', preventDefault() {} });
  assert.equal(get('help-tab').focused, true);
  get('help-tab').fire('keydown', { key: 'Home', preventDefault() {} });
  assert.equal(get('inspect-tab').focused, true);
});
