// files.test.js: what the package carries (`npm test`): every file of this folder the app loads is in package.json's
// build.files, so it ships, and the house check (check-no-house.js) reads it before a build.
'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');

const read = (name) => fs.readFileSync(path.join(__dirname, name), 'utf8');
const { files } = JSON.parse(read('package.json')).build;

test('every module the app loads is in its package, each one it loads in turn too', () => {
  const seen = new Set();
  const visit = (name) => {
    if (seen.has(name)) return;
    seen.add(name);
    assert.ok(files.includes(name), `${name}: not in build.files, so not in the package`);
    for (const [, local] of read(name).matchAll(/require\('\.\/([\w.-]+)'\)/g)) visit(local.endsWith('.js') ? local : `${local}.js`);
  };
  visit('main.js');
  // What main.js loads by its path, not by require: the page's preload and the setup page.
  for (const name of ['preload.js', 'setup.html']) assert.ok(files.includes(name), name);
  assert.ok(seen.size > 1, 'main.js loads modules of its own');
});

test('the house check reads what the package carries, from build.files itself', () => {
  assert.match(read('check-no-house.js'), /JSON\.parse\(fs\.readFileSync\(path\.join\(__dirname, 'package\.json'\), 'utf8'\)\)\.build\.files/);
});
