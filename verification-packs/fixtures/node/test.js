'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { answer } = require('./index');

test('answer is correct', () => {
  assert.equal(answer(), 42);
});
