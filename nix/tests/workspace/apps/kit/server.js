const { readFileSync } = require('node:fs')
const words = require('words')

const page = `${words} ${readFileSync('built')}`
require('node:http').createServer((_, answer) => answer.end(page)).listen(process.env.PORT, '127.0.0.1')
