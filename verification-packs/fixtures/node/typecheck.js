'use strict';

const assert = require('node:assert/strict');
const { answer } = require('./index');

assert.equal(typeof answer, 'function');
assert.equal(answer.length, 0);
console.log('public interface typecheck passed');
