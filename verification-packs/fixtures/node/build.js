'use strict';

const fs = require('node:fs');
const { answer } = require('./index');

fs.writeFileSync('dist/output.txt', `${answer()}\n`, 'utf8');
console.log('built dist/output.txt');
