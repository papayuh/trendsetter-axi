#!/usr/bin/env node
// `trend` for an npm install: runs the program built for this machine, which
// came in as an optional dependency. No download happens here or at install.
const { spawnSync } = require('node:child_process')

const name = `trendsetter-cli-${process.platform}-${process.arch}`
const exe = process.platform === 'win32' ? 'trend.exe' : 'trend'
let program
try {
  program = require.resolve(`${name}/bin/${exe}`)
} catch {
  console.error(`trend has no program for this machine (${name} is missing); run: npm install -g trendsetter-cli`)
  process.exit(1)
}
const ran = spawnSync(program, process.argv.slice(2), { stdio: 'inherit' })
if (ran.error) {
  console.error(`trend could not start ${program}: ${ran.error.message}`)
  process.exit(1)
}
if (ran.signal) process.kill(process.pid, ran.signal)
process.exit(ran.status ?? 1)
